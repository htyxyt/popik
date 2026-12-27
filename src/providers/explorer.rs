use super::FileManagerProvider;
use std::path::PathBuf;
use windows::{
    Win32::{
        System::{Com::*, Variant::VARIANT},
        UI::Shell::*,
    },
    core::Interface,
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub(super) struct Explorer;

impl FileManagerProvider for Explorer {
    fn active_folder(&self, h: HWND) -> Option<PathBuf> {
        unsafe {
            let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
            let mut candidates = Vec::new();
            for i in 0..shell.Count().ok()? {
                let Ok(item) = shell.Item(&VARIANT::from(i)) else {
                    continue;
                };
                let Ok(browser) = item.cast::<IWebBrowser2>() else {
                    continue;
                };
                if browser.HWND().is_ok_and(|w| w.0 as HWND == h) {
                    if let Some(folder) = visible_folder(&browser, h) {
                        return Some(folder);
                    }
                    candidates.push(browser);
                }
            }
            // Some builds don't expose IFolderView. A URL is safe to use only
            // when the window has exactly one candidate, never a guessed tab.
            if let [one] = candidates.as_slice() {
                return file_url(&one.LocationURL().ok()?.to_string());
            }
        }
        None
    }
}

fn file_url(url: &str) -> Option<PathBuf> {
    let raw = url.strip_prefix("file://")?;
    let decoded = percent_encoding::percent_decode_str(raw)
        .decode_utf8()
        .ok()?;
    if decoded.contains('\0') {
        return None;
    }
    let path = match decoded.strip_prefix('/') {
        Some(local) => PathBuf::from(local.replace('/', "\\")),
        None => PathBuf::from(format!(r"\\{}", decoded.replace('/', "\\"))),
    };
    path.is_absolute().then_some(path)
}

#[cfg(test)]
#[test]
fn folder_urls() {
    assert_eq!(
        file_url("file:///D:/%E8%AE%BA%E6%96%87/one%20two"),
        Some(PathBuf::from(r"D:\论文\one two"))
    );
    assert!(file_url("shell:Downloads").is_none());
    assert_eq!(
        file_url("file://server/share/100%25"),
        Some(PathBuf::from(r"\\server\share\100%"))
    );
}

fn visible_folder(browser: &IWebBrowser2, window: HWND) -> Option<PathBuf> {
    unsafe {
        let service = browser.cast::<IServiceProvider>().ok()?;
        let shell: IShellBrowser = service.QueryService(&SID_STopLevelBrowser).ok()?;
        let view = shell.QueryActiveShellView().ok()?;
        let hwnd = view.GetWindow().ok()?.0;
        if IsWindowVisible(hwnd) == 0 || GetAncestor(hwnd, GA_ROOT) != window {
            return None;
        }
        let folder: IPersistFolder2 = view.cast::<IFolderView>().ok()?.GetFolder().ok()?;
        let pidl = folder.GetCurFolder().ok()?;
        if pidl.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 32768];
        let valid = SHGetPathFromIDListEx(pidl, &mut buf, GPFIDL_DEFAULT).as_bool();
        CoTaskMemFree(Some(pidl.cast()));
        if !valid {
            return None;
        }
        let path =
            PathBuf::from(String::from_utf16(&buf[..buf.iter().position(|c| *c == 0)?]).ok()?);
        path.is_absolute().then_some(path)
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires an existing Explorer window with a filesystem folder"]
fn live_explorer() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    let h = unsafe { FindWindowW(windows_sys::core::w!("CabinetWClass"), std::ptr::null()) };
    assert!(!h.is_null());
    assert!(Explorer.active_folder(h).is_some_and(|p| p.is_absolute()));
    unsafe {
        CoUninitialize();
    }
}
