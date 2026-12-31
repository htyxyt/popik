//! Read the active folder and open folder rows from Pulse's v1 live mappings.
use std::{path::PathBuf, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LocalFree},
    Security::{
        Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    },
    System::{
        Memory::*, RemoteDesktop::ProcessIdToSessionId, SystemInformation::GetTickCount64,
        Threading::*,
    },
};

fn name() -> Option<String> {
    // Own all buffers until the SID string has been copied. No other process token is opened.
    unsafe {
        let mut session = 0;
        let mut token = null_mut();
        if ProcessIdToSessionId(GetCurrentProcessId(), &mut session) == 0
            || OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0
        {
            return None;
        }
        let mut buf = [0usize; 64];
        let mut len = 0;
        let ok = GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as u32,
            &mut len,
        );
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let mut sid = null_mut();
        if ConvertSidToStringSidW((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut sid) == 0 {
            return None;
        }
        let mut n = 0;
        while *sid.add(n) != 0 {
            n += 1;
        }
        let text = String::from_utf16(std::slice::from_raw_parts(sid, n));
        LocalFree(sid.cast());
        Some(format!(
            r"Local\Pulse.PickerPlaces.1.{session}.{}",
            text.ok()?
        ))
    }
}

fn prefix(key: &str, size: usize) -> Option<Vec<u8>> {
    let key: Vec<_> = key.encode_utf16().chain([0]).collect();
    // The writer brackets updates with an odd sequence. Discard torn copies.
    unsafe {
        let file = OpenFileMappingW(FILE_MAP_READ, 0, key.as_ptr());
        if file.is_null() {
            return None;
        }
        let view = MapViewOfFile(file, FILE_MAP_READ, 0, 0, size);
        CloseHandle(file);
        let ptr = view.Value.cast::<u32>();
        if ptr.is_null() {
            return None;
        }
        let seq = ptr.read_volatile();
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        let mut bytes = vec![0u8; size];
        std::ptr::copy_nonoverlapping(ptr.cast::<u8>(), bytes.as_mut_ptr(), size);
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        let stable = seq & 1 == 0 && seq == ptr.read_volatile();
        UnmapViewOfFile(view);
        stable.then_some(bytes)
    }
}
fn decode(data: &[u8; 2088], source: &[u8; 48], pid: u32, id: u64, now: u64) -> Option<PathBuf> {
    let time = |v: &[u8]| u64::from_le_bytes(v[32..40].try_into().unwrap());
    for v in [data.as_slice(), source.as_slice()] {
        if v[8..12] != 0x31535050u32.to_le_bytes()
            || v[12..16] != 1u32.to_le_bytes()
            || v[16..20] != pid.to_le_bytes()
            || now.checked_sub(time(v))? > 10_000
        {
            return None;
        }
    }
    if source[40..48] != id.to_le_bytes()
        || time(data).abs_diff(time(source)) > 200
        || u32::from_le_bytes(data[20..24].try_into().ok()?) > 96
        || u32::from_le_bytes(source[24..28].try_into().ok()?) > 1
    {
        return None;
    }
    let len = u32::from_le_bytes(data[24..28].try_into().ok()?) as usize;
    let words: Vec<_> = data
        .get(40..40 + len * 2)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    let s = String::from_utf16(&words).ok()?;
    super::local_path(s.strip_prefix(r"\\?\").unwrap_or(&s))
}
pub(super) fn read(h: HWND) -> Option<PathBuf> {
    let key = name()?;
    let source_key = format!("{key}.selection.1");
    let source = prefix(&source_key, 48)?;
    let data = prefix(&key, 2088)?;
    if source != prefix(&source_key, 48)? {
        return None;
    }
    decode(
        data.as_slice().try_into().ok()?,
        source.as_slice().try_into().ok()?,
        super::owner(h)?,
        h as u64,
        unsafe { GetTickCount64() },
    )
}

const ROW: usize = 12 + 2 * (1024 + 128);
const HEADER: usize = 2088;

// The published open rows belong to the process, not necessarily to the
// foreground window. Never substitute them for a missing active selection.
pub(super) fn choices(h: HWND) -> Vec<PathBuf> {
    let Some(pid) = super::owner(h) else {
        return vec![];
    };
    let Some(data) = name().and_then(|k| prefix(&k, HEADER + ROW * 96)) else {
        return vec![];
    };
    open_rows(&data, pid, unsafe { GetTickCount64() })
}

fn open_rows(data: &[u8], pid: u32, now: u64) -> Vec<PathBuf> {
    if data.len() != HEADER + 96 * ROW
        || data[8..12] != 0x31535050u32.to_le_bytes()
        || data[12..16] != 1u32.to_le_bytes()
        || data[16..20] != pid.to_le_bytes()
    {
        return vec![];
    }
    let time = u64::from_le_bytes(data[32..40].try_into().unwrap());
    let count = u32::from_le_bytes(data[20..24].try_into().unwrap()) as usize;
    if count > 96 || now < time || now - time > 10_000 {
        return vec![];
    }
    data[HEADER..]
        .as_chunks::<ROW>()
        .0
        .iter()
        .take(count)
        .filter_map(|r| {
            let flags = u32::from_le_bytes(r[8..12].try_into().ok()?);
            let len = u32::from_le_bytes(r[..4].try_into().ok()?) as usize;
            if !matches!(flags, 1 | 3) || !(1..=1024).contains(&len) {
                return None;
            }
            let words = r[12..12 + 2 * len]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|v| u16::from_le_bytes([v[0], v[1]]))
                .collect::<Vec<_>>();
            let text = String::from_utf16(&words).ok()?;
            super::local_path(text.strip_prefix(r"\\?\").unwrap_or(&text))
        })
        .collect()
}

#[test]
fn opened_excludes_pins_and_stale_publishers() {
    let mut d = vec![0; HEADER + 96 * ROW];
    d[8..12].copy_from_slice(&0x31535050u32.to_le_bytes());
    d[12] = 1;
    d[16] = 2;
    d[20] = 3;
    d[32] = 10;
    for (i, path) in [r"D:\one", r"E:\pin", r"C:\two"].iter().enumerate() {
        let base = HEADER + i * ROW;
        d[base + 8] = i as u8 + 1;
        for (j, u) in path.encode_utf16().enumerate() {
            d[base] += 1;
            d[base + 12 + 2 * j..base + 14 + 2 * j].copy_from_slice(&u.to_le_bytes());
        }
    }
    assert_eq!(
        open_rows(&d, 2, 15),
        [PathBuf::from(r"D:\one"), PathBuf::from(r"C:\two")]
    );
    assert!(open_rows(&d, 3, 15).is_empty());
    assert!(open_rows(&d, 2, 10011).is_empty());
    d[20] = 97;
    assert!(open_rows(&d, 2, 15).is_empty());
}

#[test]
fn live_and_same_window_only() {
    let mut d = [0u8; 2088];
    d[8..12].copy_from_slice(&0x31535050u32.to_le_bytes());
    d[12] = 1;
    d[16] = 2;
    d[32] = 10;
    let mut s: [u8; 48] = d[..48].try_into().unwrap();
    s[40] = 7;
    let path = r"D:\目录";
    for (i, c) in path.encode_utf16().enumerate() {
        d[40 + i * 2..42 + i * 2].copy_from_slice(&c.to_le_bytes());
        d[24] += 1;
    }
    assert_eq!(decode(&d, &s, 2, 7, 11), Some(path.into()));
    assert!(decode(&d, &s, 2, 8, 11).is_none());
    assert!(decode(&d, &s, 2, 7, 11000).is_none());
    s[32..40].copy_from_slice(&250_u64.to_le_bytes());
    assert!(decode(&d, &s, 2, 7, 260).is_none());
    s[32..40].copy_from_slice(&10_u64.to_le_bytes());
    d[26] = 1;
    assert!(decode(&d, &s, 2, 7, 11).is_none());
}
