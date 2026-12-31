//! Search settings labels only. Queries never reach file search or the saved draft.
use super::*;
use crate::i18n::Msg;

pub(in crate::ui) struct Finder {
    pub hits: Vec<Destination>,
    pub selected: usize,
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct Destination {
    pub page: Page,
    pub label: &'static str,
    target: Location,
}

#[derive(Clone, Copy)]
enum Location {
    Page,
    Row(usize),
    Excluded(bool),
    FavoriteFiles(bool),
    Companion,
    Main,
    Language,
}

impl Finder {
    fn search(query: &str) -> Self {
        let query = query.trim().to_lowercase();
        let mut hits = vec![];
        let mut add = |page: Page, label: &'static str, target: Location, hint: &str| {
            if query.is_empty() && label != page.title().text() {
                return;
            }
            let words = format!("{} {label} {hint}", page.title().text()).to_lowercase();
            if query.split_whitespace().all(|q| words.contains(q)) {
                hits.push(Destination {
                    page,
                    label,
                    target,
                });
            }
        };
        for (p, name, _) in TABS {
            let aliases = match p {
                Page::About => Msg::AboutTerms.text(),
                Page::Layout => Msg::LayoutTerms.text(),
                Page::Folders => Msg::FolderTerms.text(),
                Page::Managers => Msg::ManagerTerms.text(),
                Page::Exceptions => Msg::ExceptionTerms.text(),
                Page::Results => Msg::ResultTerms.text(),
                _ => "",
            };
            add(p, name.text(), Location::Page, aliases);
            let mut item =
                |label: Msg, target, hint: Msg| add(p, label.text(), target, hint.text());
            match p {
                Page::About => {}
                Page::Layout => {
                    item(Msg::Quick, Location::Main, Msg::QuickTip);
                    item(Msg::List, Location::Main, Msg::ListTip);
                    item(Msg::Companion, Location::Companion, Msg::AttachTip);
                    item(Msg::Bottom, Location::Companion, Msg::Companion);
                    item(Msg::Side, Location::Companion, Msg::Companion);
                }
                Page::Behavior => {
                    for (i, (label, hint)) in WINDOW_OPTIONS.into_iter().enumerate() {
                        item(label, Location::Row(i), hint);
                    }
                }
                Page::Keys => {
                    for (i, label) in keys::LABELS.into_iter().enumerate() {
                        item(label, Location::Row(i), Msg::KeyTip);
                    }
                }
                Page::Results => {
                    item(Msg::SearchMinimum, Location::Page, Msg::MinimumHint);
                    item(Msg::Priorities, Location::Page, Msg::PriorityHint);
                }
                Page::Folders => {
                    item(Msg::Included, Location::Excluded(false), Msg::PlusFolder);
                    item(Msg::Excluded, Location::Excluded(true), Msg::ExclusionTip);
                    item(Msg::UpdateMode, Location::Excluded(false), Msg::PlanTip);
                    item(Msg::Interval, Location::Excluded(false), Msg::IntervalHint);
                    item(Msg::DailyTime, Location::Excluded(false), Msg::UpdateTime);
                    item(Msg::Rebuild, Location::Excluded(false), Msg::Index);
                }
                Page::Menu => {
                    item(Msg::QuickBar, Location::Page, Msg::MenuHint);
                    item(Msg::MoreOptions, Location::Page, Msg::NativeTip);
                }
                Page::Favorites => {
                    item(Msg::Folders, Location::FavoriteFiles(false), Msg::Star);
                    item(Msg::Files, Location::FavoriteFiles(true), Msg::Star);
                    item(Msg::ShowWindows, Location::Page, Msg::Star);
                }
                Page::Commands => item(Msg::NewCommand, Location::Page, Msg::CommandTip),
                Page::Exceptions => item(Msg::ChooseExe, Location::Page, Msg::AimTip),
                Page::Managers => {
                    for (i, a) in crate::providers::ADAPTERS.iter().enumerate() {
                        let name = if i == 0 { Msg::Explorer.text() } else { a.name };
                        add(p, name, Location::Row(i), a.hint.text());
                    }
                }
            }
        }
        if !query.is_empty() {
            if query
                .split_whitespace()
                .all(|q| Msg::LanguageTerms.text().to_lowercase().contains(q))
            {
                hits.insert(
                    0,
                    Destination {
                        page: Page::Layout,
                        label: Msg::Language.text(),
                        target: Location::Language,
                    },
                );
            }
            hits.sort_by_key(|dest| !dest.label.to_lowercase().contains(&query));
        }
        Self { hits, selected: 0 }
    }
}

impl Destination {
    pub fn section(self) -> Msg {
        if matches!(self.target, Location::Language) {
            Msg::Settings
        } else {
            self.page.title()
        }
    }
    fn open(self, d: &mut Draft) {
        if matches!(self.target, Location::Language) {
            return;
        }
        d.action(Target::Tab(self.page));
        // Navigating must never toggle, record, or execute a setting.
        match self.target {
            Location::Excluded(ex) => d.action(Target::Excluded(ex)),
            Location::FavoriteFiles(files) => d.action(Target::FavoriteFiles(files)),
            Location::Main => d.companion = false,
            Location::Companion => d.companion = true,
            Location::Row(i) => {
                d.focus = i;
                d.step(0);
            }
            Location::Page | Location::Language => {}
        }
    }
}

// The host owns the EDIT and invokes this only on its GUI thread for EN_CHANGE.
// Copy the text into a bounded buffer before borrowing the draft.
pub(in crate::ui) unsafe fn update(h: HWND, field: HWND) {
    let mut buf = [0u16; 128];
    let n = GetWindowTextW(field, buf.as_mut_ptr(), 128);
    let query = String::from_utf16_lossy(&buf[..n as usize]);
    ui(|u| {
        u.draft().finder = Some(Finder::search(&query));
        u.widgets.reveal_match = true;
    });
    InvalidateRect(h, null_mut(), 0);
}

// The shared EDIT is idle outside the command form. Release all Ui borrows
// before changing its text or focus, since both can send synchronous messages.
pub(in crate::ui) unsafe fn handle(h: HWND, t: Target) {
    let field = ui(|u| u.keyword);
    if t == Target::FindSettings {
        ui(|u| {
            let d = u.draft();
            d.recording = None;
            d.finder = Some(Finder::search(""));
            u.widgets.reveal_match = true;
        });
        scale::controls();
        SetWindowTextW(field, w!(""));
        ShowWindow(field, SW_SHOW);
        SetFocus(field);
    } else {
        let mut language = false;
        let done = ui(|u| {
            let d = u.draft();
            if let Target::Found(i) = t {
                let Some(dest) = d.finder.as_ref().and_then(|f| f.hits.get(i)).copied() else {
                    return false;
                };
                language = matches!(dest.target, Location::Language);
                dest.open(d);
            } else if let Target::Tab(_) = t {
                d.action(t);
            }
            d.finder = None;
            true
        });
        if done {
            ShowWindow(field, SW_HIDE);
            SetFocus(h);
            if language {
                crate::ui::key(h, VK_F4, 0);
            }
        }
    }
    InvalidateRect(h, null_mut(), 0);
}

// Called by the owner thread after the IME has finished composing.
pub(in crate::ui) unsafe fn key(h: HWND, k: u16, mods: u32) -> bool {
    match k {
        VK_ESCAPE => handle(h, Target::Back),
        VK_RETURN => handle(
            h,
            Target::Found(ui(|u| u.draft().finder.as_ref().unwrap().selected)),
        ),
        VK_UP | VK_DOWN => {
            ui(|u| {
                let f = u.draft().finder.as_mut().unwrap();
                f.selected = if k == VK_UP {
                    f.selected.saturating_sub(1)
                } else {
                    (f.selected + 1).min(f.hits.len().saturating_sub(1))
                };
                u.widgets.reveal_match = true;
            });
            InvalidateRect(h, null_mut(), 0);
        }
        VK_F | VK_A if mods == MOD_CONTROL => {
            SendMessageW(ui(|u| u.keyword), EM_SETSEL, 0, -1);
        }
        _ => return false,
    }
    true
}

#[test]
fn lookup_only_navigates() {
    let mut d = Draft::default();
    let before = d.data.clone();
    for (query, page) in [
        ("置顶", Page::Behavior),
        ("排除", Page::Folders),
        ("重建", Page::Folders),
        ("Arke", Page::Managers),
        ("不跳转", Page::Exceptions),
        ("项目地址", Page::About),
        ("协议", Page::About),
        ("第三方声明", Page::About),
        ("版本", Page::About),
        ("最小", Page::Results),
        ("窗口样式", Page::Layout),
        ("索引管理", Page::Folders),
        ("结果优先级", Page::Results),
    ] {
        Finder::search(query).hits[0].open(&mut d);
        assert_eq!(d.page, page);
        if query == "排除" {
            assert!(d.excluding)
        }
        assert_eq!(d.data, before);
    }
    assert_eq!(Finder::search("").hits.len(), TABS.len());
    assert!(Finder::search("nonexistent setting").hits.is_empty());
    crate::i18n::set(crate::i18n::Language::En);
    Finder::search("ALWAYS top").hits[0].open(&mut d);
    assert_eq!(d.focus, 4);
    assert_eq!(d.data, before);
    crate::i18n::set(crate::i18n::Language::ZhCn);
}
