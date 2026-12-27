use crate::{
    search::{Hit, Kind},
    settings::Settings,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Favorite {
    pub path: PathBuf,
    pub folder: bool,
}

fn key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

impl Settings {
    pub fn favorite_index(&self, path: &Path) -> Option<usize> {
        let k = key(path);
        self.favorites.iter().position(|f| key(&f.path) == k)
    }
    pub fn add_favorite(&mut self, path: PathBuf, folder: bool) -> Result<(), &'static str> {
        if !path.is_absolute() {
            return Err(crate::i18n::Msg::FullPath.text());
        }
        if self.favorite_index(&path).is_some() {
            return Err(crate::i18n::Msg::FavoriteExists.text());
        }
        // Keep insertion order inside each section.
        let index = if folder {
            self.favorites.partition_point(|f| f.folder)
        } else {
            self.favorites.len()
        };
        self.favorites.insert(index, Favorite { path, folder });
        Ok(())
    }
}

// Selection always indexes real items. Separators occupy visual rows only.
#[derive(Clone, Copy, Debug, Default)]
pub struct Groups {
    pub folders: usize,
    pub files: usize,
    local_folders: usize,
    local_files: usize,
}
impl Groups {
    pub fn rows(self) -> usize {
        self.folders + self.files + usize::from(self.folders > 0) + usize::from(self.files > 0)
    }
    pub fn row(self, index: usize) -> usize {
        index + 1 + usize::from(self.folders > 0 && index >= self.folders)
    }
    pub fn item(self, row: usize) -> Option<usize> {
        if row == 0 || row >= self.rows() {
            return None;
        }
        if self.folders == 0 || row <= self.folders {
            return Some(row - 1);
        }
        (row != self.folders + 1).then_some(row - 2)
    }
    pub fn windows(self, index: usize) -> bool {
        if index < self.folders {
            index >= self.local_folders
        } else {
            index - self.folders >= self.local_files
        }
    }
}

pub fn list(s: &Settings, system: &[Favorite]) -> (Groups, Vec<Hit>) {
    let mut seen = HashSet::new();
    let mut groups = Groups::default();
    let mut hits = Vec::new();
    let windows = if s.show_windows { system } else { &[] };
    for folder in [true, false] {
        for (external, items) in [(false, s.favorites.as_slice()), (true, windows)] {
            for f in items.iter().filter(|f| f.folder == folder) {
                if !seen.insert(key(&f.path)) {
                    continue;
                }
                if folder {
                    groups.folders += 1;
                    groups.local_folders += usize::from(!external);
                } else {
                    groups.files += 1;
                    groups.local_files += usize::from(!external);
                }
                // Favorites have a separate view without date or size columns.
                // Preserve the directory/file distinction used by picker actions.
                hits.push(Hit::special(
                    &f.path,
                    f.path
                        .file_name()
                        .unwrap_or(f.path.as_os_str())
                        .to_string_lossy()
                        .into_owned(),
                    if folder { Kind::Folder } else { Kind::File },
                ));
            }
        }
    }
    (groups, hits)
}

// Request only explicitly pinned Home items and local shortcut targets.
// Never invoke shell verbs, include recent-history items, or change Explorer.
pub fn windows_favorites() -> Option<Vec<Favorite>> {
    use windows::{
        Win32::{
            System::{Com::*, Variant::VARIANT},
            UI::Shell::*,
        },
        core::{BSTR, Interface},
    };
    // COM objects and VARIANTs are owned and released on this background STA.
    unsafe fn read() -> Option<Vec<Favorite>> {
        let shell: IShellDispatch = CoCreateInstance(&Shell, None, CLSCTX_ALL).ok()?;
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut available = false;
        for (name, links) in [
            ("shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}", false),
            ("shell:::{f874310e-b6b7-47dc-bc84-b9e6b38f5903}", false),
            ("shell:Links", true),
            ("shell:Favorites", true),
        ] {
            let Ok(items) = shell
                .NameSpace(&VARIANT::from(name))
                .and_then(|f| f.Items())
            else {
                continue;
            };
            available = true;
            for i in 0..items.Count().unwrap_or(0) {
                let Ok(item) = items.Item(&VARIANT::from(i)) else {
                    continue;
                };
                let Ok(raw) = item.Path() else { continue };
                let mut path = PathBuf::from(raw.to_string());
                let folder = if links {
                    if !path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                    {
                        continue;
                    }
                    let Ok(target) = item
                        .GetLink()
                        .and_then(|o| o.cast::<IShellLinkDual>())
                        .and_then(|link| link.Path())
                    else {
                        continue;
                    };
                    path = PathBuf::from(target.to_string());
                    if !path.is_absolute() {
                        continue;
                    }
                    let Ok(meta) = std::fs::metadata(&path) else {
                        continue;
                    };
                    meta.is_dir()
                } else {
                    let Ok(details) = item.cast::<FolderItem2>() else {
                        continue;
                    };
                    let pinned = ["System.Home.IsPinned", "System.Home.IsFavorite"]
                        .iter()
                        .any(|name| {
                            details
                                .ExtendedProperty(&BSTR::from(*name))
                                .is_ok_and(|value| bool::try_from(&value) == Ok(true))
                        });
                    if !pinned || !item.IsFileSystem().is_ok_and(|v| v.as_bool()) {
                        continue;
                    }
                    let Ok(dir) = item.IsFolder() else { continue };
                    dir.as_bool()
                };
                if path.is_absolute() && seen.insert(key(&path)) {
                    out.push(Favorite { path, folder });
                }
            }
        }
        available.then_some(out)
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let result = read();
        CoUninitialize();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_and_single_section_rows() {
        for (folders, files) in [(0, 0), (1, 0), (0, 1), (0, 10), (10, 0), (2, 7)] {
            let g = Groups {
                folders,
                files,
                ..Default::default()
            };
            let items = (0..g.rows() + 2)
                .filter_map(|row| g.item(row))
                .collect::<Vec<_>>();
            assert_eq!(items, (0..folders + files).collect::<Vec<_>>());
            for i in items {
                assert_eq!(g.item(g.row(i)), Some(i));
            }
        }
    }

    #[test]
    fn grouped_and_deduplicated() {
        let mut s = Settings::default();
        s.add_favorite(r"C:\Docs\A.txt".into(), false).unwrap();
        s.add_favorite(r"C:\Docs".into(), true).unwrap();
        assert!(s.add_favorite("C:/docs/a.TXT".into(), false).is_err());
        let win = [
            Favorite {
                path: r"c:\docs".into(),
                folder: true,
            },
            Favorite {
                path: r"C:\Images".into(),
                folder: true,
            },
            Favorite {
                path: r"C:\B.doc".into(),
                folder: false,
            },
        ];
        assert_eq!(list(&s, &win).1.len(), 2);
        s.show_windows = true;
        let (g, hits) = list(&s, &win);
        assert_eq!((g.folders, g.files, g.rows()), (2, 2, 6));
        assert_eq!(
            hits.iter().map(|h| h.title()).collect::<Vec<_>>(),
            ["Docs", "Images", "A.txt", "B.doc"]
        );
        assert_eq!(
            (0..6).map(|r| g.item(r)).collect::<Vec<_>>(),
            [None, Some(0), Some(1), None, Some(2), Some(3)]
        );
        for i in 0..4 {
            assert_eq!(g.item(g.row(i)), Some(i));
            assert_eq!(g.windows(i), i % 2 == 1);
        }
    }

    #[test]
    #[ignore = "read-only Windows Shell favorites on this computer"]
    fn live_windows_favorites() {
        let rows = windows_favorites().expect("Shell unavailable");
        assert!(rows.iter().all(|f| f.path.is_absolute()));
        println!(
            "Shell folders={}, files={}",
            rows.iter().filter(|f| f.folder).count(),
            rows.iter().filter(|f| !f.folder).count()
        );
    }
}
