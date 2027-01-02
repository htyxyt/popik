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
    FilterTab(bool),
    FavoriteFiles(bool),
    Companion,
    Main,
    Language,
}

impl Finder {
    fn search(query: &str, shortcuts: &keys::Keys) -> Self {
        let query = query.trim().to_lowercase().replace(" + ", "+");
        let mut hits = vec![];
        let mut add = |page: Page, label: &'static str, target: Location, hint: &str| {
            if query.is_empty() && label != page.title().text() {
                return;
            }
            let words = format!("{} {label} {hint}", page.title().text())
                .to_lowercase()
                .replace(" + ", "+");
            if query.split_whitespace().all(|q| words.contains(q)) {
                hits.push(Destination {
                    page,
                    label,
                    target,
                });
            }
        };
        for (p, name, _) in TABS {
            let hint = match p {
                Page::Managers => Msg::ManagerTip.text(),
                Page::Exceptions => Msg::ExceptionHint.text(),
                Page::Keys => Msg::KeyTip.text(),
                Page::Commands => Msg::CommandTip.text(),
                _ => "",
            };
            add(p, name.text(), Location::Page, hint);
            let mut item =
                |label: Msg, target, hint: Msg| add(p, label.text(), target, hint.text());
            match p {
                Page::About => {
                    add(
                        p,
                        Msg::Version.text().trim(),
                        Location::Page,
                        &format!("{}{VERSION_DETAILS}", version_title()),
                    );
                    add(
                        p,
                        Msg::Repository.text(),
                        Location::Page,
                        &format!(
                            "{} {}",
                            crate::ui::actions::PROJECT_URL,
                            Msg::OpenProject.text()
                        ),
                    );
                    add(p, Msg::Guide.text(), Location::Page, Msg::ReadGuide.text());
                    add(p, Msg::CopyProject.text(), Location::Page, "Ctrl + C");
                    add(
                        p,
                        Msg::LicenseNotices.text(),
                        Location::Page,
                        &format!(
                            "{} {}",
                            crate::ui::reader::SUMMARY,
                            Msg::ShowLicenses.text()
                        ),
                    );
                }
                Page::Layout => {
                    item(Msg::MainSearch, Location::Main, Msg::WakeTip);
                    item(Msg::Quick, Location::Main, Msg::QuickTip);
                    item(Msg::List, Location::Main, Msg::ListTip);
                    item(Msg::Companion, Location::Companion, Msg::AttachTip);
                    item(Msg::Bottom, Location::Companion, Msg::BottomTip);
                    item(Msg::Side, Location::Companion, Msg::SideTip);
                }
                Page::Behavior => {
                    for (i, (label, hint)) in WINDOW_OPTIONS.into_iter().enumerate() {
                        item(label, Location::Row(i), hint);
                    }
                }
                Page::Keys => {
                    for i in 0..keys::ROWS {
                        let (label, scope, key) = shortcuts.row(i);
                        add(
                            p,
                            label.text(),
                            Location::Row(i),
                            &format!("{} {key}", scope.text()),
                        );
                    }
                }
                Page::Results => {
                    let filter = Location::FilterTab(true);
                    let priority = Location::FilterTab(false);
                    item(Msg::FilterTab, filter, Msg::EnableFilters);
                    item(Msg::SearchMinimum, filter, Msg::MinimumHint);
                    item(Msg::OfficeLocks, filter, Msg::OfficeLocksHint);
                    item(Msg::Downloads, filter, Msg::DownloadTypes);
                    item(Msg::ExtensionFilter, filter, Msg::ExtensionsHint);
                    item(Msg::KeywordFilter, filter, Msg::KeywordsHint);
                    item(Msg::RegexFilter, filter, Msg::RegexHint);
                    item(Msg::Priorities, priority, Msg::PriorityHint);
                    item(Msg::PlusFolder, priority, Msg::Priorities);
                    item(Msg::RuleFile, priority, Msg::Priorities);
                    item(Msg::RestoreRules, priority, Msg::Priorities);
                    for level in crate::search::priority::Level::ALL {
                        add(p, level.label(), priority, Msg::Priorities.text());
                    }
                }
                Page::Folders => {
                    item(Msg::Included, Location::Excluded(false), Msg::PlusFolder);
                    item(Msg::Excluded, Location::Excluded(true), Msg::ExclusionTip);
                    item(Msg::PlusExclude, Location::Excluded(true), Msg::ExcludeTip);
                    item(Msg::ScanOne, Location::Excluded(false), Msg::Included);
                    item(Msg::Auto, Location::Excluded(false), Msg::UpdateMode);
                    item(Msg::Manual, Location::Excluded(false), Msg::UpdateMode);
                    item(Msg::UpdateMode, Location::Excluded(false), Msg::PlanTip);
                    item(Msg::Interval, Location::Excluded(false), Msg::IntervalHint);
                    item(Msg::DailyTime, Location::Excluded(false), Msg::UpdateTime);
                    item(Msg::Rebuild, Location::Excluded(false), Msg::Index);
                }
                Page::Menu => {
                    item(Msg::QuickBar, Location::Page, Msg::MenuHint);
                    item(Msg::MenuList, Location::Page, Msg::MenuKeys);
                    item(Msg::MoreOptions, Location::Page, Msg::NativeTip);
                    item(Msg::SampleFile, Location::Page, Msg::SampleHelp);
                    item(Msg::SampleDir, Location::Page, Msg::SampleHelp);
                }
                Page::Favorites => {
                    item(Msg::Folders, Location::FavoriteFiles(false), Msg::PlusStar);
                    item(Msg::Files, Location::FavoriteFiles(true), Msg::PlusFile);
                    add(p, Msg::ShowWindows.text(), Location::Page, "");
                }
                Page::Commands => {
                    item(Msg::PlusCommand, Location::Page, Msg::NewCommand);
                    item(Msg::Aim, Location::Page, Msg::AppHint);
                    item(Msg::Browse, Location::Page, Msg::AppHint);
                    item(Msg::CommandName, Location::Page, Msg::NameHint);
                }
                Page::Exceptions => {
                    item(Msg::Aim, Location::Page, Msg::AimTip);
                    add(p, Msg::ChooseExe.text(), Location::Page, "");
                }
                Page::Managers => {
                    for (i, a) in crate::providers::ADAPTERS.iter().enumerate() {
                        let name = if i == 0 { Msg::Explorer.text() } else { a.name };
                        add(p, name, Location::Row(i), a.hint.text());
                    }
                }
            }
        }
        if !query.is_empty() {
            if query.split_whitespace().all(|q| {
                Msg::Language.text().to_lowercase().contains(q)
                    || crate::i18n::Language::ALL
                        .iter()
                        .any(|lang| lang.native_name().to_lowercase().contains(q))
            }) {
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
            Location::FilterTab(f) => d.action(Target::FilterTab(f)),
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
        let d = u.draft();
        d.finder = Some(Finder::search(&query, &d.data.keys));
        u.widgets.reveal_match = true;
    });
    InvalidateRect(h, null_mut(), 0);
}

// The finder and both editors share one EDIT. Release all Ui borrows
// before changing its text or focus, since both can send synchronous messages.
pub(in crate::ui) unsafe fn handle(h: HWND, t: Target) {
    let field = ui(|u| u.keyword);
    if t == Target::FindSettings {
        ui(|u| {
            let d = u.draft();
            d.recording = None;
            d.finder = Some(Finder::search("", &d.data.keys));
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
        ("窗口布局", Page::Layout),
        ("文件索引", Page::Folders),
        ("快捷指令", Page::Commands),
        ("计算器", Page::Commands),
        ("选择程序", Page::Commands),
        ("屏蔽应用", Page::Exceptions),
        ("自动跳转", Page::Exceptions),
        ("项目地址", Page::About),
        ("说明书", Page::About),
        ("离线阅读", Page::About),
        ("开机启动", Page::Behavior),
        ("全屏", Page::Behavior),
        ("MITNC", Page::About),
        ("第三方声明", Page::About),
        ("版本", Page::About),
        (env!("CARGO_PKG_VERSION"), Page::About),
        ("Windows x64", Page::About),
        ("最小", Page::Results),
        ("后缀", Page::Results),
        ("关键词", Page::Results),
        ("正则表达式", Page::Results),
        ("未完成的下载", Page::Results),
        ("显示行为", Page::Behavior),
        ("分类栏", Page::Behavior),
        ("路径优先级", Page::Results),
    ] {
        Finder::search(query, &before.keys).hits[0].open(&mut d);
        assert_eq!(d.page, page, "{query}");
        if page == Page::Results {
            assert_eq!(d.filtering(), query != "路径优先级");
        }
        if query == "分类栏" {
            assert_eq!(d.focus, CATEGORY_OPTION);
        }
        if query == "排除" {
            assert!(d.excluding)
        }
        assert_eq!(d.data, before);
    }
    if !PREVIEW.is_empty() {
        for query in ["试用版", PREVIEW] {
            assert_eq!(
                Finder::search(query, &before.keys).hits[0].page,
                Page::About
            );
        }
    }
    let mut custom = before.keys;
    custom
        .assign(keys::JUMP, keys::Chord(MOD_CONTROL, VK_J))
        .unwrap();
    assert!(Finder::search("Ctrl+G", &custom).hits.is_empty());
    Finder::search("Ctrl + J", &custom).hits[0].open(&mut d);
    assert_eq!((d.page, d.focus), (Page::Keys, keys::JUMP));
    assert!(d.recording.is_none());
    // A language match opens the selector and keeps the current tab.
    for language in ["English", "简体中文", "界面语言"] {
        let hit = Finder::search(language, &before.keys).hits[0];
        assert!(matches!(hit.target, Location::Language));
        let page = d.page;
        hit.open(&mut d);
        assert_eq!(d.page, page);
        assert_eq!(d.data, before);
    }
    for hidden in [
        "黑名单",
        "应用管理",
        "搜索框形态",
        "索引与更新",
        "启动指令",
        "跳转例外",
        "搜索与目录",
        "窗口样式",
        "协议",
        "结果优先级",
    ] {
        assert!(
            Finder::search(hidden, &before.keys).hits.is_empty(),
            "{hidden}"
        );
    }
    assert_eq!(Finder::search("", &before.keys).hits.len(), TABS.len());
    crate::i18n::set(crate::i18n::Language::En);
    if !PREVIEW.is_empty() {
        assert_eq!(
            Finder::search("Preview", &before.keys).hits[0].page,
            Page::About
        );
    }
    assert!(
        Finder::search("Jump exceptions", &before.keys)
            .hits
            .is_empty()
    );
    assert_eq!(
        Finder::search("excluded apps", &before.keys).hits[0].page,
        Page::Exceptions
    );
    Finder::search("ALWAYS top", &before.keys).hits[0].open(&mut d);
    assert_eq!(d.focus, 4);
    assert_eq!(d.data, before);
    crate::i18n::set(crate::i18n::Language::ZhCn);
}
