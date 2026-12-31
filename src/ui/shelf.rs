use super::*;
use crate::favorites::{self, Favorite, Groups};
use std::sync::mpsc;

pub(super) const LOADED: u32 = WM_APP + 9;
#[derive(Default)]
pub(super) struct Shelf {
    pub groups: Groups,
    system: Vec<Favorite>,
    loading: Option<mpsc::Receiver<Option<Vec<Favorite>>>>,
    pub failed: bool,
    pub save_error: Option<&'static str>,
}

impl Ui {
    pub fn home(&self) -> bool {
        self.mode == Mode::Files && self.query.term.trim().is_empty()
    }
    pub fn visual_len(&self) -> usize {
        if self.home() {
            self.shelf.groups.rows()
        } else {
            self.hits.len()
        }
    }
    pub fn row(&self, i: usize) -> usize {
        if self.home() {
            self.shelf.groups.row(i)
        } else {
            i
        }
    }
    pub fn item(&self, row: usize) -> Option<usize> {
        if self.home() {
            self.shelf.groups.item(row)
        } else {
            (row < self.hits.len()).then_some(row)
        }
    }
    pub fn rebuild_home(&mut self) {
        if !self.home() {
            return;
        }
        let previous = self.hits.get(self.selected);
        let (groups, hits) = favorites::list(&self.shared.read().unwrap(), &self.shelf.system);
        self.hits = hits.into();
        self.shelf.groups = groups;
        self.pending = false;
        let i = previous
            .and_then(|p| self.hits.iter().position(|item| item.path() == p.path()))
            .unwrap_or(self.selected);
        self.select(i);
    }
    pub fn starred(&self, hit: &search::Hit) -> bool {
        self.shared
            .read()
            .unwrap()
            .favorite_index(&hit.path())
            .is_some()
    }
}

// Only a message number crosses the thread boundary. Replacing the receiver
// discards late snapshots after the Windows source has been turned off.
pub(super) fn refresh(h: HWND) {
    let hwnd = h as usize;
    ui(|u| {
        if !u.shared.read().unwrap().show_windows {
            u.shelf.system.clear();
            u.shelf.loading = None;
            u.shelf.failed = false;
            return;
        }
        if u.shelf.loading.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        u.shelf.loading = Some(rx);
        std::thread::spawn(move || {
            #[cfg(not(test))]
            let result = favorites::windows_favorites();
            #[cfg(test)]
            let result = Some(vec![
                Favorite {
                    path: r"C:\Users\Demo\Documents".into(),
                    folder: true,
                },
                Favorite {
                    path: r"D:\项目\进度表.xlsx".into(),
                    folder: false,
                },
            ]);
            if tx.send(result).is_ok() {
                // No pointer payload. A destroyed window can ignore the notification.
                unsafe {
                    PostMessageW(hwnd as HWND, LOADED, 0, 0);
                }
            }
        });
    });
}

pub(super) unsafe fn loaded(h: HWND) {
    let redraw = ui(|u| {
        let Some(snapshot) = u.shelf.loading.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return false;
        };
        u.shelf.loading = None;
        u.shelf.failed = snapshot.is_none();
        if let Some(snapshot) = snapshot {
            u.shelf.system = snapshot;
        }
        u.rebuild_home();
        u.home() && u.preferences.is_none()
    });
    if redraw && IsWindowVisible(h) != 0 {
        place(h, false);
    }
}

pub(super) unsafe fn toggle(h: HWND, hit: Option<search::Hit>) {
    let Some(hit) = hit else {
        return;
    };
    let added = ui(|u| !u.starred(&hit));
    let edit = ui(|u| {
        let mut data = (**u.shared.read().unwrap()).clone();
        u.shelf.save_error = None;
        if let Some(i) = data.favorite_index(&hit.path()) {
            data.favorites.remove(i);
        } else if let Err(e) = data.add_favorite(hit.path(), hit.size().is_none()) {
            u.shelf.save_error = Some(e);
            return u.edit;
        }
        if data.save(&u.config).is_err() {
            u.shelf.save_error = Some(crate::i18n::Msg::StarError.text());
        } else {
            *u.shared.write().unwrap() = Arc::new(data);
            u.rebuild_home();
        }
        u.edit
    });
    if ui(|u| u.shelf.save_error.is_none()) {
        feedback(
            h,
            if added {
                crate::i18n::Msg::StarAdded
            } else {
                crate::i18n::Msg::StarRemoved
            },
        );
    }
    SetFocus(edit);
    InvalidateRect(h, null_mut(), 0);
}
