//! Optional tab metadata for manual navigation only. Never select a tab or
//! derive a directory by appending its caption to another path.
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::Win32::{
    System::{Com::*, Ole::*, Variant::VT_I4},
    UI::Accessibility::*,
};
use windows_sys::Win32::Foundation::HWND;

#[derive(Default)]
struct Tab {
    id: Vec<i32>,
    name: String,
    selected: Option<bool>,
    path: Option<PathBuf>,
}
struct Known {
    window: (usize, u32),
    id: Vec<i32>,
    name: String,
    path: PathBuf,
    at: Instant,
}
static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());

fn reconcile(
    known: &mut Vec<Known>,
    window: (usize, u32),
    tabs: &[Tab],
    active: &[PathBuf],
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let now = Instant::now();
    let matches_leaf = |t: &Tab, p: &std::path::Path| {
        p.file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(&t.name))
    };
    let unique = |t: &Tab| {
        !t.id.is_empty()
            && !t.name.is_empty()
            && !tabs.iter().any(|x| {
                !std::ptr::eq(t, x) && (x.id == t.id || x.name.eq_ignore_ascii_case(&t.name))
            })
    };
    known.retain(|old| {
        if now.duration_since(old.at) > Duration::from_secs(1800) {
            return false;
        }
        if old.window != window {
            return true;
        }
        let Some(t) = tabs.iter().find(|t| t.id == old.id && t.name == old.name) else {
            return false;
        };
        if active.is_empty() && t.selected == Some(true) && unique(t) && t.path.is_none() {
            return true;
        }
        // Double Commander publishes only the focused panel in its title.
        // A tab in the opposite panel may still be selected. Require a
        // distinct selected tab matching the live address in this snapshot.
        if t.selected == Some(true)
            && unique(t)
            && t.path.is_none()
            && let [path] = active
            && !matches_leaf(t, path)
            && tabs.iter().any(|other| {
                other.selected == Some(true) && unique(other) && matches_leaf(other, path)
            })
        {
            paths.push(old.path.clone());
            return true;
        }
        if !unique(t) || t.selected != Some(false) || t.path.is_some() {
            return false;
        }
        paths.push(old.path.clone());
        true
    });
    for t in tabs {
        if let Some(path) = &t.path {
            paths.push(path.clone());
            continue;
        }
        // Multi-pane managers may have several selected tabs. Only associate a
        // short caption if it uniquely matches one current panel path.
        let mut matches = active.iter().filter(|path| matches_leaf(t, path));
        if t.selected == Some(true)
            && unique(t)
            && let Some(path) = matches.next()
            && matches.next().is_none()
        {
            if known.len() >= 128 {
                known.remove(0);
            }
            known.push(Known {
                window,
                id: t.id.clone(),
                name: t.name.clone(),
                path: path.to_owned(),
                at: now,
            });
        }
    }
    paths
}

// UI Automation runtime IDs are only meaningful inside the live UI tree.
unsafe fn runtime_id(t: &IUIAutomationElement) -> Option<Vec<i32>> {
    let a = t.GetRuntimeId().ok()?;
    if a.is_null() {
        return None;
    }
    let id = (|| {
        if SafeArrayGetDim(a) != 1 || SafeArrayGetVartype(a).ok()? != VT_I4 {
            return None;
        }
        let lo = SafeArrayGetLBound(a, 1).ok()?;
        let hi = SafeArrayGetUBound(a, 1).ok()?;
        if !(0..32).contains(&hi.checked_sub(lo)?) {
            return None;
        }
        (lo..=hi)
            .map(|i| {
                let mut x = 0i32;
                SafeArrayGetElement(a, &i, (&raw mut x).cast()).ok()?;
                Some(x)
            })
            .collect()
    })();
    let _ = SafeArrayDestroy(a);
    id
}

fn folder(value: windows::core::Result<windows::core::BSTR>) -> Option<PathBuf> {
    super::local_path(&String::from_utf16(&value.ok()?).ok()?)
}

pub(super) fn native_strips(h: HWND) -> impl Iterator<Item = HWND> {
    let pid = super::owner(h);
    crate::jump::dialog::children(h)
        .into_iter()
        .filter(move |&child| {
            super::class(child) == "SysTabControl32"
                && pid.is_some()
                && super::owner(child) == pid
                && unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(child) != 0
                }
        })
}

unsafe fn inspect(h: HWND, pid: u32) -> Option<Vec<Tab>> {
    let client: IUIAutomation2 =
        CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
    client.SetConnectionTimeout(120).ok()?;
    client.SetTransactionTimeout(140).ok()?;
    let root = client
        .ElementFromHandle(windows::Win32::Foundation::HWND(h))
        .ok()?;
    if root.CurrentProcessId().ok()? as u32 != pid {
        return None;
    }
    let condition = client
        .CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &UIA_TabItemControlTypeId.0.into(),
        )
        .ok()?;
    // A native tab strip is much cheaper to enumerate than a whole tree and
    // file list, particularly with thousands of visible rows.
    let controls = native_strips(h).collect::<Vec<_>>();
    let roots = if super::class(h) == "WinUIDesktopWin32WindowClass" {
        // Files exposes a WinUI TabView. Limit regular observations to
        // this subtree, without enumerating files and navigation items.
        let bar = client
            .CreatePropertyCondition(UIA_AutomationIdPropertyId, &"HorizontalTabView".into())
            .ok()?;
        vec![root.FindFirst(TreeScope_Descendants, &bar).ok()?]
    } else if controls.is_empty() || super::class(h).starts_with("HwndWrapper[") {
        vec![root]
    } else {
        controls
            .into_iter()
            .filter_map(|strip| {
                client
                    .ElementFromHandle(windows::Win32::Foundation::HWND(strip))
                    .ok()
            })
            .collect()
    };
    let cache = client.CreateCacheRequest().ok()?;
    for id in [
        UIA_ProcessIdPropertyId,
        UIA_NamePropertyId,
        UIA_HelpTextPropertyId,
        UIA_SelectionItemIsSelectedPropertyId,
        UIA_LegacyIAccessibleDescriptionPropertyId,
        UIA_LegacyIAccessibleValuePropertyId,
    ] {
        cache.AddProperty(id).ok()?;
    }
    cache.AddPattern(UIA_SelectionItemPatternId).ok()?;
    cache.AddPattern(UIA_LegacyIAccessiblePatternId).ok()?;
    let start = Instant::now();
    let mut tabs = Vec::new();
    for root in roots {
        let items = root
            .FindAllBuildCache(TreeScope_Descendants, &condition, &cache)
            .ok()?;
        for i in 0..items.Length().ok()? {
            if start.elapsed() > Duration::from_millis(480) {
                return None;
            }
            let item = items.GetElement(i).ok()?;
            if item.CachedProcessId().ok()? as u32 != pid {
                continue;
            }
            let name = String::from_utf16(&item.CachedName().ok()?).ok()?;
            let path = super::local_path(&name)
                .or_else(|| folder(item.CachedHelpText()))
                .or_else(|| {
                    let legacy = item
                        .GetCachedPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                            UIA_LegacyIAccessiblePatternId,
                        )
                        .ok()?;
                    folder(legacy.CachedDescription()).or_else(|| folder(legacy.CachedValue()))
                });
            let selected = item
                .GetCachedPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                .and_then(|s| s.CachedIsSelected())
                .ok()
                .map(|b| b.as_bool());
            let id = runtime_id(&item).unwrap_or_default();
            tabs.push(Tab {
                id,
                name,
                selected,
                path,
            });
        }
    }
    Some(tabs)
}
pub(super) fn read(h: HWND, pid: u32, active: &[PathBuf]) -> Vec<PathBuf> {
    let start = Instant::now();
    let Some(tabs) = (unsafe { inspect(h, pid) }) else {
        return vec![];
    };
    if start.elapsed() > Duration::from_millis(600) || super::owner(h) != Some(pid) {
        return vec![];
    }
    reconcile(&mut KNOWN.lock().unwrap(), (h as usize, pid), &tabs, active)
}

#[test]
fn remember_both_panes_only_with_a_unique_match() {
    let mut known = vec![];
    let window = (1, 2);
    let tab = |i, name: &str, selected| Tab {
        id: vec![i],
        name: name.into(),
        selected: Some(selected),
        path: None,
    };
    let left = PathBuf::from(r"C:\left");
    let right = PathBuf::from(r"D:\right");
    let next = PathBuf::from(r"C:\next");
    let panels = [tab(1, "left", true), tab(2, "right", true)];
    reconcile(&mut known, window, &panels, &[left.clone(), right.clone()]);
    assert_eq!(known.len(), 2);
    let switched = [
        tab(1, "left", false),
        tab(2, "right", true),
        tab(3, "next", true),
    ];
    assert_eq!(
        reconcile(&mut known, window, &switched, std::slice::from_ref(&next)),
        [left, right]
    );
    let closed = [tab(3, "next", true)];
    assert!(reconcile(&mut known, window, &closed, &[next, r"D:\next".into()]).is_empty());
    assert!(known.is_empty());
}

#[test]
fn match_only_live_unique_background_tabs() {
    use std::path::Path;
    let p = Path::new(r"D:\one\same");
    let tab = |id, selected| Tab {
        id: vec![id],
        name: "same".into(),
        selected: Some(selected),
        path: None,
    };
    let w = (1, 2);
    let mut known = vec![];
    reconcile(&mut known, w, &[tab(11, true)], &[p.to_owned()]);
    assert!(reconcile(&mut known, (1, 3), &[tab(11, false)], &[]).is_empty());
    assert_eq!(reconcile(&mut known, w, &[tab(11, false)], &[]), [p]);
    assert!(
        reconcile(
            &mut known,
            w,
            &[tab(11, false), tab(12, true)],
            &[p.to_owned()]
        )
        .is_empty()
    );
    assert!(known.is_empty());
    reconcile(&mut known, w, &[tab(11, true)], &[p.to_owned()]);
    assert!(reconcile(&mut known, w, &[tab(12, false)], &[]).is_empty());
    assert!(known.is_empty());
    let mut direct = tab(12, false);
    direct.path = Some(r"E:\two\same".into());
    assert_eq!(
        reconcile(&mut known, w, &[direct], &[]),
        [Path::new(r"E:\two\same")]
    );
}
