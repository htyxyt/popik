//! Read only the current path and the window identity from Pulse's v1 live mappings.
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

fn prefix<const N: usize>(key: &str) -> Option<[u8; N]> {
    let key: Vec<_> = key.encode_utf16().chain([0]).collect();
    // The writer brackets updates with an odd sequence. Discard torn copies.
    unsafe {
        let file = OpenFileMappingW(FILE_MAP_READ, 0, key.as_ptr());
        if file.is_null() {
            return None;
        }
        let view = MapViewOfFile(file, FILE_MAP_READ, 0, 0, N);
        CloseHandle(file);
        let ptr = view.Value.cast::<u32>();
        if ptr.is_null() {
            return None;
        }
        let seq = ptr.read_volatile();
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        let bytes = ptr.cast::<[u8; N]>().read_volatile();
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
    if source[40..48] != id.to_le_bytes() || time(data).abs_diff(time(source)) > 200 {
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
    let source = prefix::<48>(&source_key)?;
    let data = prefix::<2088>(&key)?;
    if source != prefix::<48>(&source_key)? {
        return None;
    }
    decode(&data, &source, super::owner(h)?, h as u64, unsafe {
        GetTickCount64()
    })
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
    d[26] = 1;
    assert!(decode(&d, &s, 2, 7, 11).is_none());
}
