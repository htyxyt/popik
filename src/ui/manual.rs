//! The folder menu shortcut exists only while a shell picker is active. It never submits files.
use super::*;
use crate::jump::picker::{self, Picker};
use std::{path::PathBuf, sync::mpsc};

pub const HOTKEY: usize = 52;
pub const READY: u32 = WM_APP + 14;
type Items = Vec<(String, PathBuf)>;
#[derive(Default)]
pub struct State {
    bound: Option<(Picker, keys::Chord)>,
    loading: Option<Pending>,
}

#[cfg(test)]
impl State {
    pub(super) fn loading(&self) -> bool {
        self.loading.is_some()
    }
}

struct Pending {
    picker: Picker,
    settings: Arc<settings::Settings>,
    rx: mpsc::Receiver<(Items, bool)>,
}

// Our foreground hook skips Popik's own windows. Returning to the companion
// from Settings can therefore leave the same picker active without a notice.
fn eligible(h: HWND, p: Picker) -> bool {
    let active = picker::active();
    p.hwnd() != h
        && p.valid()
        && ui(|u| {
            u.preferences.is_none()
                && (active == p.hwnd()
                    || active == h && u.dock.as_ref().is_some_and(|d| d.picker == p && !d.pending))
        })
}

pub unsafe fn bind(h: HWND, target: Option<Picker>) {
    let next = target
        .filter(|&p| eligible(h, p))
        .map(|p| (p, binding(keys::JUMP)));
    let old = ui(|u| u.manual.bound);
    if old == next {
        return;
    }
    if old.is_some() {
        UnregisterHotKey(h, HOTKEY as i32);
    }
    let bound = next.filter(|&(_, chord)| register(h, HOTKEY as i32, chord));
    ui(|u| {
        u.manual.bound = bound;
        u.manual.loading = None;
    });
}

pub unsafe fn resume(h: HWND) {
    if let Some(p) = ui(|u| u.dock.as_ref().map(|d| d.picker)) {
        bind(h, Some(p));
    }
}

pub unsafe fn detached(h: HWND, p: Picker) {
    if ui(|u| u.manual.bound.is_some_and(|(bound, _)| bound == p)) && !eligible(h, p) {
        bind(h, None);
    }
}

fn current(h: HWND, p: Picker) -> bool {
    eligible(h, p) && ui(|u| u.manual.bound.is_some_and(|(bound, _)| bound == p))
}

fn choices(mut rows: Items, settings: &settings::Settings) -> Items {
    let mut seen = std::collections::HashSet::new();
    rows.extend(
        settings
            .favorites
            .iter()
            .filter(|f| f.folder)
            .map(|f| (crate::i18n::Msg::Star.text().into(), f.path.clone())),
    );
    rows.retain(|(_, p)| p.is_absolute() && seen.insert(p.to_string_lossy().to_lowercase()));
    rows
}

pub unsafe fn request(h: HWND, chord: keys::Chord) {
    let Some((p, bound)) = ui(|u| u.manual.bound) else {
        return;
    };
    if chord != bound {
        return;
    }
    if !current(h, p) {
        bind(h, None);
        return;
    }
    let (tx, rx) = mpsc::channel();
    let Some(settings) = ui(|u| {
        if u.manual.loading.is_some() {
            return None;
        }
        let settings = u.shared.read().unwrap().clone();
        u.manual.loading = Some(Pending {
            picker: p,
            settings: settings.clone(),
            rx,
        });
        Some(settings)
    }) else {
        return;
    };
    let popup = h as usize;
    std::thread::spawn(move || {
        crate::i18n::set(settings.language);
        let mut first = true;
        let mut publish = |items: Items, done| {
            if tx.send((items, done)).is_ok() && first {
                first = false;
                PostMessageW(popup as HWND, READY, 0, 0);
            }
        };
        #[cfg(not(test))]
        let rows = jump::opened_progressive(&settings.managers, |rows| publish(rows, false));
        #[cfg(test)]
        let rows = {
            publish(vec![], false);
            std::thread::sleep(std::time::Duration::from_millis(350));
            vec![("Test".into(), std::env::current_dir().unwrap())]
        };
        publish(rows, true);
    });
}

fn menu_rows(rows: &Items, done: bool, shortcut: &str) -> Vec<popup::Row> {
    use crate::i18n::Msg;
    let title = if !rows.is_empty() {
        format!("{}    {shortcut}", Msg::Jump.text())
    } else if done {
        Msg::NoFolders.text().into()
    } else {
        Msg::LoadingFolders.text().into()
    };
    let mut choices = vec![popup::Row::place(&title, None, 0)];
    for (i, (label, path)) in rows.iter().enumerate() {
        choices.push(popup::Row::place(
            label,
            Some(path.to_string_lossy().into_owned()),
            i + 1,
        ));
    }
    choices
}

pub unsafe fn show(h: HWND) {
    let Some((
        Pending {
            picker: p,
            settings,
            rx,
        },
        (batch, mut done),
    )) = ui(|u| {
        let ready = u.manual.loading.as_ref()?.rx.try_iter().last()?;
        Some((u.manual.loading.take()?, ready))
    })
    else {
        return;
    };
    if !current(h, p) || !ui(|u| Arc::ptr_eq(&settings, &u.shared.read().unwrap())) {
        return;
    }
    let mut rect = RECT::default();
    if GetWindowRect(p.hwnd(), &mut rect) == 0 {
        return;
    }
    let mut rows = choices(batch, &settings);
    let shortcut = settings.keys.bindings[keys::JUMP].label();
    let initial = menu_rows(&rows, done, &shortcut);
    let mut refresh = || {
        if done {
            return None;
        }
        let (batch, finished) = rx.try_iter().last()?;
        done = finished;
        let n = rows.len();
        rows.extend(batch);
        rows = choices(std::mem::take(&mut rows), &settings);
        (rows.len() > n || (n == 0 && done)).then(|| menu_rows(&rows, done, &shortcut))
    };
    // A local menu owner also works when the search companion is disabled.
    // Never use a foreign HWND as the owner of a popup menu.
    let d = scale::target(
        h,
        MonitorFromWindow(p.hwnd(), MONITOR_DEFAULTTONEAREST),
        rect,
    );
    let mut bar = RECT::default();
    let attached = ui(|u| u.dock.as_ref().is_some_and(|dock| dock.picker == p))
        && IsWindowVisible(h) != 0
        && GetWindowRect(h, &mut bar) != 0;
    let gap = (4 * d / 96).max(1);
    let (x, y) = if attached {
        bar.bottom = bar.top + HEAD * d / 96 + gap;
        bar.top -= gap;
        (bar.left + gap, bar.bottom)
    } else {
        (rect.left + 40 * d / 96, rect.top + 64 * d / 96)
    };
    ui(|u| u.picking = true);
    let owner = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        w!("STATIC"),
        w!("Popik.ManualMenu"),
        WS_POPUP | WS_VISIBLE,
        x,
        y,
        1,
        1,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    let mut action = 0;
    if !owner.is_null() {
        let width = if attached {
            ((bar.right - bar.left - 2 * gap) * 96 / d).clamp(240, 456)
        } else {
            456
        };
        SetForegroundWindow(owner);
        action = popup::track(
            owner,
            popup::Anchor {
                at: POINT { x, y },
                above: if attached { bar.top } else { y },
                width,
                dpi: d,
            },
            initial,
            Vec::new(),
            false,
            Some(&mut refresh),
        );
        if GetForegroundWindow() == owner && p.valid() {
            SetForegroundWindow(p.hwnd());
        }
        DestroyWindow(owner);
    }
    ui(|u| u.picking = false);
    if action > 0
        && let Some((_, path)) = rows.get(action as usize - 1)
        && current(h, p)
    {
        companion::apply(h, p, path.clone(), false);
    }
}

#[test]
fn deduplicate_locations_and_skip_files() {
    let mut s = settings::Settings::default();
    s.add_favorite(r"D:\项目".into(), true).unwrap();
    s.add_favorite(r"D:\文档".into(), true).unwrap();
    s.add_favorite(r"D:\报告.doc".into(), false).unwrap();
    let rows = choices(vec![("Arke".into(), r"d:\项目".into())], &s);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, "Arke");
    assert_eq!(rows[1].0, crate::i18n::Msg::Star.text());
}
