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
        let tabs = tabs(h, false)?;
        active(&tabs).cloned()
    }
}

struct Tab {
    visible: bool,
    folder: Option<PathBuf>,
}

fn active(tabs: &[Tab]) -> Option<&PathBuf> {
    if let [one] = tabs {
        return one.folder.as_ref();
    }
    let mut visible = tabs.iter().filter(|tab| tab.visible);
    let tab = visible.next()?;
    if visible.next().is_some() {
        return None;
    }
    tab.folder.as_ref()
}

// Shell can expose several browser objects sharing one top-level window.
// Visibility of the view, never COM enumeration order, identifies the active tab.
fn tabs(h: HWND, manual: bool) -> Option<Vec<Tab>> {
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
                candidates.push(browser);
            }
        }
        let single = candidates.len() == 1;
        Some(
            candidates
                .into_iter()
                .map(|browser| {
                    let view = shell_view(&browser, h);
                    let visible = view.as_ref().is_some_and(|(_, v)| *v);
                    let folder = if visible || manual || single {
                        view.and_then(|(v, _)| folder_path(v))
                            .or_else(|| file_url(&browser.LocationURL().ok()?.to_string()))
                    } else {
                        None
                    };
                    Tab { visible, folder }
                })
                .collect(),
        )
    }
}

pub(super) fn choices(h: HWND) -> Vec<PathBuf> {
    let mut tabs = tabs(h, true).unwrap_or_default();
    tabs.sort_by_key(|tab| !tab.visible);
    tabs.into_iter().filter_map(|tab| tab.folder).collect()
}

#[test]
fn active_tab_requires_unambiguous_visibility() {
    let tab = |visible, name: &str| Tab {
        visible,
        folder: Some(PathBuf::from(name)),
    };
    let mut pair = [tab(false, "first"), tab(true, "second")];
    assert_eq!(active(&pair), pair[1].folder.as_ref());
    pair[0].visible = true;
    assert!(active(&pair).is_none());
    pair[1].visible = false;
    assert_eq!(active(&pair), pair[0].folder.as_ref());
    pair[0].folder = None;
    assert!(active(&pair).is_none());
    pair[0].visible = false;
    assert!(active(&pair).is_none());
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

fn shell_view(browser: &IWebBrowser2, window: HWND) -> Option<(IShellView, bool)> {
    unsafe {
        let service = browser.cast::<IServiceProvider>().ok()?;
        let shell: IShellBrowser = service.QueryService(&SID_STopLevelBrowser).ok()?;
        let view = shell.QueryActiveShellView().ok()?;
        let hwnd = view.GetWindow().ok()?.0;
        if hwnd.is_null() || GetAncestor(hwnd, GA_ROOT) != window {
            return None;
        }
        Some((view, IsWindowVisible(hwnd) != 0))
    }
}

fn folder_path(view: IShellView) -> Option<PathBuf> {
    unsafe {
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
