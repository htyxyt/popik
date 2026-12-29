use super::transport;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::HWND;

fn decode(bytes: &[u8]) -> Option<PathBuf> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let words: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    let s = String::from_utf16(&words).ok()?;
    let s = s.trim_end_matches('\0');
    if s.chars().any(char::is_control) || !s.as_bytes().get(1..3).is_some_and(|b| b == b":\\") {
        return None;
    }
    Some(s.into())
}
pub(super) fn active_folder(window: HWND) -> Option<PathBuf> {
    let bytes = transport::query(window, 0x5747, 0x5752, b"SP\0", 65536)?;
    decode(&bytes)
}

pub(super) fn other_panel(window: HWND) -> Option<PathBuf> {
    decode(&transport::query(window, 0x5747, 0x5752, b"TP\0", 65536)?)
}

#[test]
fn source_path_only() {
    let parse = |s: &str| {
        decode(
            &s.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(parse("D:\\实验\\\0"), Some(r"D:\实验".into()));
    assert!(decode(&[1, 2, 3]).is_none());
    for s in [
        "",
        "ftp://example",
        "D:\\A\0D:\\B",
        "\\\\server\\share",
        "::{guid}",
    ] {
        assert!(parse(s).is_none());
    }
}

#[test]
fn source_panel_exchange() {
    use std::ptr::null_mut;
    use windows_sys::{
        Win32::{
            System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
            UI::WindowsAndMessaging::*,
        },
        core::w,
    };
    unsafe extern "system" fn peer(h: HWND, m: u32, w: usize, l: isize) -> isize {
        if m != WM_COPYDATA || l == 0 {
            return DefWindowProcW(h, m, w, l);
        }
        // Both messages are synchronous and both buffers live until return.
        let q = &*(l as *const COPYDATASTRUCT);
        if q.dwData != 0x5747 || q.cbData != 3 || q.lpData.is_null() {
            return 0;
        }
        let mut data: Vec<_> = match std::slice::from_raw_parts(q.lpData.cast::<u8>(), 3) {
            b"SP\0" => "C:\\示例\0",
            b"TP\0" => "D:\\other\0",
            _ => return 0,
        }
        .encode_utf16()
        .collect();
        let reply = COPYDATASTRUCT {
            dwData: 0x5752,
            cbData: (data.len() * 2) as u32,
            lpData: data.as_mut_ptr().cast(),
        };
        SendMessageW(
            w as HWND,
            WM_COPYDATA,
            h as usize,
            (&raw const reply) as isize,
        )
    }
    // The mock owns a message-only window for this test and no visible UI.
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let name = w!("Popik.MockPanel");
        RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpszClassName: name,
            lpfnWndProc: Some(peer),
            ..Default::default()
        });
        let h = CreateWindowExW(
            0,
            name,
            null_mut(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            null_mut(),
        );
        assert!(!h.is_null());
        let result = active_folder(h);
        let target = other_panel(h);
        DestroyWindow(h);
        UnregisterClassW(name, instance);
        assert_eq!(target, Some(r"D:\other".into()));
        assert_eq!(result, Some(r"C:\示例".into()));
    }
}
