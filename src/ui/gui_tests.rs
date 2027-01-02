use super::*;
use std::{thread, time::Duration};
use windows_sys::Win32::System::StationsAndDesktops::*;
pub(super) static HOST_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub(super) static MENU_RESULT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
// Record About clicks on the private desktop without launching a browser or
// modifying the interactive user's clipboard.
pub(super) static ABOUT_ACTION: std::sync::Mutex<Option<Target>> = std::sync::Mutex::new(None);
pub const INSPECT: u32 = WM_APP + 6;

const REFRESH: usize = 101;
const ACTIVATE: usize = 102;
const PRESS: usize = 103;
const EMPTY_DOWN: usize = 104;
const BOUND_PICKER: usize = 105;
const HEADER_HIT: usize = 106;
const FOCUS_NAME: usize = 107;
const BACKWARD: usize = 108;
static IME_CHECKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const IME_BARRIER: usize = 109;
const NEXT_CONTROL: usize = 110;
const EDIT_LAYOUT: usize = 111;
const HOVER_PAINT: usize = 112;
const CATEGORY_ROWS: usize = 113;
const CATEGORY: usize = 114;
const HIDE_CATEGORIES: usize = 115;
const PINNED: usize = 116;
const TOGGLE_PIN: usize = 117;
const ALLOW_FULLSCREEN: usize = 118;
const STARTUP: usize = 119;
const FILTER_TAB: usize = 120;
const FILTER_EDIT: usize = 121;
const EXTENSIONS: usize = 122;
const KEYWORDS: usize = 123;
const PRESETS: usize = 124;
const FILTER_PAUSED: usize = 125;
const PATTERNS: usize = 126;
const ORIGINAL: &str = r"D:\alpha\report.txt";
thread_local! {
    static ACTIVATION: std::cell::Cell<Option<isize>> = const { std::cell::Cell::new(None) };
}
// Stop before Shell or a file dialog can see a synthetic path.
pub(super) fn capture_activation(hit: &search::Hit, locate: bool) -> bool {
    if ACTIVATION.get().is_none() {
        return false;
    }
    ACTIVATION.set(Some(if hit.path() == std::path::Path::new(ORIGINAL) {
        if locate { 2 } else { 1 }
    } else {
        -1
    }));
    true
}

unsafe fn click_category(h: HWND, index: i32, expected: search::Category, hits: isize) {
    let get = |cmd| SendMessageW(h, INSPECT, cmd, 0);
    let edit = GetDlgItem(h, 1);
    let mut original = [0u16; 512];
    GetWindowTextW(edit, original.as_mut_ptr(), 512);
    get(21);
    let rows = get(CATEGORY_ROWS) as i32;
    assert!((1..=2).contains(&rows));
    let cols = 10 / rows;
    let width = ((get(6) as i32 - 24) / cols).min(68);
    let x = 12 + (index % cols) * width + width / 2;
    let y = HEAD + CATEGORY_ROW * (index / cols) + 14;
    let point = ((px(y) << 16) | px(x)) as isize;
    SendMessageW(h, WM_LBUTTONDOWN, 1, point);
    SendMessageW(h, WM_LBUTTONUP, 0, point);
    assert_eq!(
        get(CATEGORY),
        expected as isize,
        "{expected:?}, {rows} rows"
    );
    wait(|| get(8) == 0 && get(2) == hits);
    let mut after = [0u16; 512];
    GetWindowTextW(edit, after.as_mut_ptr(), 512);
    assert_eq!(original, after);
}

unsafe fn check_category_bar(h: HWND, counts: [isize; 10]) {
    use search::Category;
    let categories = [
        Category::All,
        Category::Folder,
        Category::App,
        Category::Document,
        Category::Text,
        Category::Code,
        Category::Image,
        Category::Audio,
        Category::Video,
        Category::Archive,
    ];
    for (i, (category, count)) in categories.into_iter().zip(counts).enumerate() {
        click_category(h, i as i32, category, count);
    }
    click_category(h, 0, Category::All, counts[0]);
    let get = |id| SendMessageW(h, INSPECT, id, 0);
    for backwards in [true, false] {
        for step in 1..=categories.len() {
            let index = if backwards {
                categories.len() - step
            } else {
                step % categories.len()
            };
            if backwards {
                assert_eq!(SendMessageW(h, INSPECT, BACKWARD, VK_TAB as isize), 1);
            } else {
                PostMessageW(GetDlgItem(h, 1), WM_KEYDOWN, VK_TAB as usize, 1);
            }
            wait(|| {
                get(CATEGORY) == categories[index] as isize
                    && get(8) == 0
                    && get(2) == counts[index]
            });
        }
    }
}

unsafe fn check_main_categories(h: HWND, edit: HWND) {
    // The synthetic index has one example shortcut. Exclude it so the
    // test never reads a .lnk outside its own fixtures.
    SetWindowTextW(edit, w!("size:any NOT ext:lnk"));
    let get = |cmd| SendMessageW(h, INSPECT, cmd, 0);
    wait(|| get(8) == 0 && get(2) == 127);
    check_category_bar(h, [127, 2, 0, 117, 2, 1, 2, 0, 1, 1]);
}

unsafe fn check_result_refresh(h: HWND, edit: HWND) {
    let refresh = |n| SendMessageW(h, INSPECT, REFRESH, n);
    let check = |expected| {
        for locate in [0, 1] {
            assert_eq!(
                SendMessageW(h, INSPECT, ACTIVATE, locate),
                if expected { 1 + locate } else { 0 }
            );
        }
    };
    refresh(-2);
    refresh(1);
    check(true);
    refresh(0);
    check(true);
    refresh(257);
    check(false);
    refresh(0);
    check(false);
    PostMessageW(edit, WM_KEYDOWN, VK_DOWN as usize, 1);
    wait(|| SendMessageW(h, INSPECT, ACTIVATE, 0) == 1);
    check(true);
    for inserted in [0, 1] {
        let point = SendMessageW(h, INSPECT, PRESS, 0);
        SendMessageW(h, WM_LBUTTONDBLCLK, 1, point);
        refresh(inserted);
        SendMessageW(h, WM_LBUTTONUP, 0, point);
        let released = SendMessageW(h, INSPECT, PRESS, 1);
        if inserted == 0 {
            assert!(released > 0, "unchanged target should still work");
        } else {
            assert_eq!(released, 0, "row changed while pressed");
        }
        check(true);
    }
    refresh(-2);
    for n in [1, -1] {
        MENU_RESULT.store(-1, Ordering::SeqCst);
        PostMessageW(h, INSPECT, 87, 0);
        wait(|| in_menu(h));
        refresh(n);
        for k in [VK_DOWN, VK_RETURN] {
            PostMessageW(edit, WM_KEYDOWN, k as usize, 1);
        }
        wait(|| !in_menu(h) && MENU_RESULT.load(Ordering::SeqCst) >= 0);
        assert_eq!(
            MENU_RESULT.load(Ordering::SeqCst) != 0,
            n == 1,
            "menu after refresh {n}"
        );
        check(n == 1);
    }
    refresh(-2);
    refresh(-3);
    SendMessageW(h, INSPECT, EMPTY_DOWN, 0);
    refresh(-1);
    check(false);
}

fn hotkey_param(mods: u32, vk: u16) -> isize {
    ((vk as u32) << 16 | mods) as isize
}

pub unsafe fn inspect(h: HWND, cmd: usize, l: isize) -> isize {
    match cmd {
        PINNED => ui(|u| u.pinned() as isize),
        TOGGLE_PIN => key(h, VK_T, MOD_CONTROL) as isize,
        ALLOW_FULLSCREEN => ui(|u| u.draft().data.allow_fullscreen as isize),
        FILTER_TAB => ui(|u| u.draft().filtering() as isize),
        FILTER_EDIT => ui(|u| u.draft().filter_editor.is_some() as isize),
        EXTENSIONS => ui(|u| {
            u.draft()
                .data
                .filters
                .list(search::filters::Field::Extension)
                .len() as isize
        }),
        KEYWORDS => ui(|u| {
            u.draft()
                .data
                .filters
                .list(search::filters::Field::Keyword)
                .len() as isize
        }),
        PRESETS => ui(|u| {
            let f = &u.draft().data.filters;
            f.office_locks as isize + 2 * f.downloads as isize
        }),
        PATTERNS => ui(|u| {
            u.draft()
                .data
                .filters
                .list(search::filters::Field::Pattern)
                .len() as isize
        }),
        FILTER_PAUSED => ui(|u| u.draft().data.filters.paused as isize),
        STARTUP => ui(|u| u.draft().startup as isize),
        CATEGORY_ROWS => ui(|u| u.layout.category_rows as isize),
        CATEGORY => ui(|u| u.query.category as isize),
        HIDE_CATEGORIES => ui(|u| u.draft().data.hide_categories as isize),
        NEXT_CONTROL => {
            key(h, VK_F6, 0);
            ui(|u| u.widgets.focused_row.map_or(-1, |i| i as isize))
        }
        FOCUS_NAME => ui(|u| {
            use crate::i18n::Msg;
            let name = u.surface.as_ref().and_then(|s| s.accessible_focus());
            match name.as_deref() {
                Some(text) if text.contains(Msg::FindSettings.text()) => 1,
                Some(text) if text == Msg::Language.text() => 2,
                Some(text) if text == Msg::Save.text() => 3,
                Some(text) if !text.is_empty() => 4,
                _ => 0,
            }
        }),
        BACKWARD => key(h, l as u16, MOD_SHIFT) as isize,
        IME_BARRIER => {
            // Queued after keydown, on the same thread as the native edit.
            IME_CHECKED.store(COMPOSING.with(|c| c.get()), Ordering::Release);
            1
        }
        HEADER_HIT => ui(|u| {
            let (x, y) = coords(l);
            let (lx, ly) = u.logical_point(x, y);
            if u.surface.as_ref().is_some_and(|s| s.header_control(lx, ly))
                && u.hit(x, y) == Target::None
            {
                1
            } else if u.hit(x, y) == Target::Move {
                2
            } else {
                0
            }
        }),
        BOUND_PICKER => ui(|u| u.dock.as_ref().map_or(0, |d| d.picker.hwnd() as isize)),
        PRESS if l == 0 => {
            ACTIVATION.set(Some(0));
            let y = ui(|u| u.layout.top + u.layout.row / 2);
            ((px(y) << 16) | px(90)) as isize
        }
        PRESS => ACTIVATION.take().unwrap(),
        EMPTY_DOWN => key(h, VK_DOWN, 0) as isize,
        REFRESH => {
            ui(|u| {
                let other = search::Hit::new(r"D:\beta\report.txt".into(), false, 0, 0);
                let mut rows = vec![other.clone(); l.max(0) as usize];
                if l != -1 {
                    rows.push(search::Hit::new(ORIGINAL.into(), false, 0, 0));
                }
                rows.push(other);
                if l == -3 {
                    rows.clear();
                }
                u.replace_hits(search::Hits::indexed(&rows));
                if l == -2 {
                    u.select(0);
                }
            });
            place(h, false);
            1
        }
        ACTIVATE => {
            ACTIVATION.set(Some(0));
            key(h, VK_RETURN, if l == 0 { 0 } else { MOD_CONTROL });
            ACTIVATION.take().unwrap()
        }
        0 => ui(|u| u.layout.rows as isize),
        1 => ui(|u| u.layout.files as isize),
        2 => ui(|u| u.hits.len() as isize),
        3 => ui(|u| u.offset as isize),
        4 => ui(|u| u.preferences.is_some() as isize),
        5 => ui(|u| u.layout.height as isize),
        6 => ui(|u| u.layout.width as isize),
        7 => ui(|u| u.query.order() == Some((Column::Name, false))) as isize,
        8 => ui(|u| u.pending || u.busy) as isize,
        38 => ui(|u| u.pending) as isize,
        39 => ui(|u| u.busy) as isize,
        40 => key(h, VK_F5, 0) as isize,
        47 => ui(|u| u.renaming.is_some()) as isize,
        66 => ui(|u| {
            let d = u.draft();
            d.sample_type = None;
            d.sample = [
                "编辑",
                "打印",
                "发送到蓝牙设备",
                "还原以前的版本",
                "共享",
                "创建快捷方式",
            ]
            .iter()
            .enumerate()
            .map(|(i, t)| settings::MenuCommand::Windows {
                verb: [
                    "edit",
                    "print",
                    "bluetooth",
                    "previousversions",
                    "share",
                    "link",
                ][i]
                    .into(),
                label: t.to_string(),
            })
            .collect();
            InvalidateRect(h, null_mut(), 0);
            1
        }),
        93 => ui(|u| u.draft().companion as isize),
        67 => ui(|u| u.widgets.dragging as isize),
        65 => prompt::show(h, msg_format!(ConfirmDelete, r"D:\Demo\测试文档.txt"), true) as isize,
        64 => {
            if l == 0 {
                place(h, false);
            } else {
                let layout =
                    Layout::measure(Mode::Quick, SearchInput::Empty, 0, true, (900, 512), (0, 0));
                ui(|u| {
                    u.layout = layout;
                    u.draft().frame = layout.frame;
                });
                SetWindowPos(
                    h,
                    null_mut(),
                    0,
                    0,
                    px(layout.width) + 2,
                    px(layout.height) + 2,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                scale::controls();
                InvalidateRect(h, null_mut(), 0);
            }
            UpdateWindow(h);
            1
        }
        80 => {
            // Two different source HWNDs on the isolated UI thread. The asynchronous
            // provider must read the requested one, even while the other still exists.
            let instance = GetModuleHandleW(null_mut());
            let (class, title) = if l == 0 {
                (w!("Explorer++"), w!("D:\\Demo\\Project - Explorer++"))
            } else {
                (w!("ThunderRT6FormDC"), w!("E:\\Demo\\Other - XYplorer"))
            };
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(DefWindowProcW),
                ..Default::default()
            });
            let source = CreateWindowExW(
                0,
                class,
                title,
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null_mut(),
            );
            probe_folder(h, source, None);
            source as isize
        }
        81 => ui(|u| match u.query.nearby.as_deref() {
            Some(p) if p == std::path::Path::new("D:/Demo/Project") => 1,
            Some(p) if p == std::path::Path::new("E:/Demo/Other") => 2,
            Some(_) => -1,
            None => 0,
        }),
        82 => {
            DestroyWindow(l as HWND);
            probe_folder(h, h, None);
            1
        }
        77 => ui(|u| u.aiming as isize),
        78 => ui(|u| u.draft().data.excepts(&std::env::current_exe().unwrap()) as isize),
        79 => ui(|u| u.query.nearby.as_deref() == Some(&std::env::current_dir().unwrap())) as isize,
        76 => ui(|u| (u.draft().data.mode == Mode::Files) as isize),
        75 => {
            let (config, saved) = ui(|u| {
                // An existing file cannot serve as the parent of settings.json.
                let bad = u.config.join("settings.json");
                (
                    std::mem::replace(&mut u.config, bad),
                    u.shared.read().unwrap().clone(),
                )
            });
            close_prefs(h, true);
            ui(|u| {
                u.config = config;
                let still_saved = **u.shared.read().unwrap() == *saved;
                (still_saved
                    && u.preferences.as_ref().is_some_and(|d| {
                        d.error.is_some()
                            && (d.data.mode != saved.mode || d.data.filters != saved.filters)
                    })) as isize
            })
        }
        72 => ui(|u| u.draft().page as isize),
        73 => ui(|u| u.draft().finder.is_some() as isize),
        74 => key(h, VK_F, MOD_CONTROL) as isize,
        70 => ui(|u| {
            if u.draft().sampled {
                u.draft().sample.len() as isize
            } else {
                -1
            }
        }),
        71 => ui(|u| {
            let d = u.draft();
            let bytes = serde_json::to_vec(&d.data.result_menu).unwrap();
            let saved: settings::ResultMenu = serde_json::from_slice(&bytes).unwrap();
            (saved.valid()
                && saved.0.len() == settings::ResultMenu::default().0.len() + 1
                && saved.0[0] == (d.sample[0].clone(), settings::Placement::Top))
                as isize
        }),
        68 => shell_menu::verify_mapping() as isize,
        69 => shell_menu::verify_promotion(ui(|u| u.config.clone())) as isize,
        60 => shell_menu::loaded() as isize,
        61 => popup::inspect(false),
        62 => popup::inspect(true),
        63 => ui(|u| match u.draft().data.result_menu.0[0].0 {
            settings::MenuCommand::Builtin(id) => id as isize,
            _ => -1,
        }),
        50 => ui(|u| u.surface.is_some()) as isize,
        52 => scroll_sample(h) as isize,
        53 => ui(|u| u.widgets.select_open.is_some() as isize),
        54 => ui(|u| u.draft().data.search_min_bytes as isize),
        56 => ui(|u| {
            let d = u.draft();
            match d.data.plan(d.index_path(l as usize)) {
                settings::Plan::Auto => -2,
                settings::Plan::Manual => -1,
                settings::Plan::Daily(n) => n as isize,
                settings::Plan::Every(n) => 2000 + n as isize,
            }
        }),
        58 => ui(|u| u.draft().data.disabled_roots.len() as isize),
        59 => key(h, VK_A, MOD_CONTROL) as isize,
        57 => ui(|u| u.widgets.schedule_edit.is_some() as isize),
        55 => ui(|u| u.draft().data.priorities.0.len() as isize),
        83 => key(h, VK_OEM_COMMA, MOD_CONTROL) as isize,
        84 => key(h, VK_J, MOD_CONTROL) as isize,
        87 => key(h, VK_O, MOD_CONTROL) as isize,
        85 => ui(|u| u.draft().data.priorities.0[0].level as isize),
        86 => {
            let edit = ui(|u| u.edit);
            let taken = keys::Chord(MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_F7);
            if !register(edit, 45, taken) {
                return 0;
            }
            let previous = binding(keys::JUMP);
            ui(|u| u.draft().data.keys.bindings[keys::JUMP] = taken);
            close_prefs(h, true);
            UnregisterHotKey(edit, 45);
            let rejected = binding(keys::JUMP) == previous
                && ui(|u| {
                    u.preferences
                        .as_ref()
                        .is_some_and(|d| d.error.is_some() && d.focus == keys::JUMP)
                });
            if rejected {
                ui(|u| u.draft().data.keys.bindings[keys::JUMP] = previous);
            }
            rejected as isize
        }
        EDIT_LAYOUT => {
            let edit = ui(|u| u.edit);
            UpdateWindow(edit);
            scale::controls();
            (GetUpdateRect(edit, null_mut(), 0) == 0) as isize
        }
        HOVER_PAINT => {
            let move_to = |x, y| SendMessageW(h, WM_MOUSEMOVE, 0, ((px(y) << 16) | px(x)) as isize);
            let y = ui(|u| u.layout.top + ITEM / 2);
            move_to(180, y);
            UpdateWindow(h);
            move_to(181, y);
            let quiet = GetUpdateRect(h, null_mut(), 0) == 0;
            move_to(181, y + ITEM);
            let changed = GetUpdateRect(h, null_mut(), 0) != 0;
            SendMessageW(h, WM_MOUSELEAVE, 0, 0);
            UpdateWindow(h);
            (quiet && changed) as isize
        }
        51 => check_scroll_frames(h) as isize,
        99 => check_menu_scroll(h) as isize,
        49 => {
            // Exercise dispatch on the window thread without synthesizing global input.
            assert!(!key(h, VK_G, MOD_CONTROL));
            assert!(!key(h, VK_HOME, MOD_CONTROL));
            assert!(!key(h, VK_END, MOD_SHIFT));
            if ui(|u| u.hits.is_empty()) {
                assert!(!key(h, VK_HOME, 0));
                assert!(!key(h, VK_END, 0));
                assert!(!key(h, VK_RIGHT, 0));
            }
            1
        }
        48 => ui(|u| {
            u.draft().data.search_min_bytes = l as u64;
            1
        }),
        42 => ui(|u| u.draft().scroll_y as isize),
        46 => {
            ui(|u| u.dock.is_some() && u.current_hit().is_some_and(|p| p.size().is_some())) as isize
        }
        44 => dpi() as isize,
        45 => ui(|u| u.font_height as isize),
        43 => ui(|u| u.draft().goal() as isize),
        10 => {
            crate::jump::picker::TEST_FRONT.with(|f| f.set(Some(l as usize)));
            let latest = crate::jump::picker::Picker::detect(l as HWND);
            // The production foreground hook skips our own windows.
            if l as HWND != h {
                manual::bind(h, latest);
            }
            companion::sync(h, latest);
            ui(|u| u.dock.is_some()) as isize
        }
        25 => {
            // Probe the actual OS registrations without repairing the state under test.
            let edit = ui(|u| u.edit);
            let mut occupied = 0;
            for (flag, vk) in [(1, VK_G), (2, VK_J)] {
                if register(edit, 43, keys::Chord(MOD_CONTROL, vk)) {
                    UnregisterHotKey(edit, 43);
                } else {
                    occupied |= flag;
                }
            }
            occupied
        }
        89 => ui(|u| u.hotkey_id as isize),
        90 => {
            SendMessageW(
                h,
                WM_HOTKEY,
                manual::HOTKEY,
                hotkey_param(MOD_CONTROL, VK_G),
            );
            ui(|u| u.manual.loading()) as isize
        }
        91 => ui(|u| u.draft().recording.is_some()) as isize,
        92 => {
            ui(|u| u.draft().action(Target::Toggle(0)));
            close_prefs(h, true);
            ui(|u| u.shared.read().unwrap().companion.enabled) as isize
        }
        88 => {
            ui(|u| {
                let d = u.draft();
                d.action(Target::Tab(Page::Keys));
                d.action(Target::Record(keys::JUMP));
            });
            key(h, l as u16, MOD_CONTROL) as isize
        }
        11 => {
            activate(h, true);
            0
        }
        12 => ui(|u| u.dock.as_ref().is_some_and(|d| d.failed)) as isize,
        16 => ui(|u| u.hits.get(0).is_some_and(|h| h.kind() == Kind::Command) as isize),
        17 => ui(|u| u.draft().error.is_some() as isize),
        18 => key(h, VK_F9, MOD_CONTROL | MOD_ALT | MOD_SHIFT) as isize,
        20 => {
            // This edit owns a competing registration on the isolated desktop.
            let edit = ui(|u| u.edit);
            let taken = keys::Chord(MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_F8);
            if !register(edit, 42, taken) {
                return 0;
            }
            ui(|u| u.draft().data.keys.bindings[0] = taken);
            close_prefs(h, true);
            UnregisterHotKey(edit, 42);
            let retained = binding(keys::WAKE);
            let disabled = register(edit, 42, retained);
            if disabled {
                UnregisterHotKey(edit, 42);
            }
            (!disabled
                && retained.1 == VK_F9
                && ui(|u| u.preferences.as_ref().is_some_and(|d| d.error.is_some())))
                as isize
        }
        22 => ui(|u| {
            let d = u.draft();
            d.sources = Arc::new(
                [
                    r"C:\Users\Demo\Desktop",
                    r"C:\Users\Demo\Documents",
                    r"C:\Users\Demo\Downloads",
                    r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs",
                ]
                .into_iter()
                .map(Into::into)
                .collect(),
            );
            d.data.folders = vec![r"D:\科研资料".into()];
            d.data
                .set_plan(d.sources[1].clone(), settings::Plan::Daily(510));
            d.data
                .set_plan(d.sources[2].clone(), settings::Plan::Every(60));
            d.data
                .set_plan(r"D:\科研资料".into(), settings::Plan::Manual);
            d.data.excluded = vec![
                r"D:\科研资料\临时数据".into(),
                r"D:\科研资料\归档备份".into(),
            ];
            1
        }),
        23 => ui(|u| {
            let data = (**u.shared.read().unwrap()).clone();
            let sources = u.index.sources.clone();
            let d = u.draft();
            d.sources = sources;
            d.data.folders = data.folders;
            d.data.excluded = data.excluded;
            d.data.schedules = data.schedules;
            d.data.disabled_roots = data.disabled_roots;
            1
        }),
        41 => ui(|u| u.widgets.select_open.is_some()) as isize,
        37 => (crate::i18n::current() == crate::i18n::Language::En) as isize,
        24 => ui(|u| u.draft().excluding as isize),
        21 => {
            UpdateWindow(h);
            ui(|u| u.count as isize)
        }
        98 => ui(|u| {
            u.draft()
                .form
                .as_ref()
                .is_some_and(|f| f.path == std::env::current_exe().unwrap()) as isize
        }),
        94 => ui(|u| u.draft().error.is_some() as isize),
        95 => ui(|u| u.draft().data.commands.0.len() as isize),
        96 => ui(|u| {
            let path = crate::launcher::system_dir().join("calc.exe");
            u.hits.command(search::Hit::special(
                &path,
                "calc.exe".into(),
                Kind::Application,
            ));
            u.select(0);
            1
        }),
        97 => {
            preferences::program(h, crate::launcher::system_dir().join("notepad.exe"));
            1
        }
        19 => ui(|u| u.draft().form.is_some() as isize),
        15 => key(h, VK_D, MOD_CONTROL) as isize,
        14 => ui(|u| u.selected as isize),
        13 => ui(|u| u.dock.is_some()) as isize,
        _ => capture(h, l).is_ok() as isize,
    }
}

// Use a fixed frame clock so a slow test machine still exercises intermediate
// CPUI frames. Only the right column under the pointer should scroll.
unsafe fn check_menu_scroll(h: HWND) -> bool {
    let (count, pointer) = ui(|u| {
        let items = &mut u.draft().sample;
        let count = items.len();
        items.extend((0..20).map(|i| settings::MenuCommand::Windows {
            verb: format!("test-{i}"),
            label: format!("Item {i}"),
        }));
        (count, u.widgets.pointer)
    });
    SendMessageW(h, WM_MOUSEMOVE, 0, ((px(196) << 16) | px(716)) as isize);
    UpdateWindow(h);
    let sample = || {
        ui(|u| {
            let s = u.surface.as_ref().unwrap();
            (
                s.sample([240, 110, 300, 310]),
                s.sample([640, 130, 240, 260]),
            )
        })
    };
    let (fixed, top) = sample();
    let mut last = top.clone();
    let mut moved = 0;
    let mut ok = true;
    let start = Instant::now() - Duration::from_millis(300);
    SendMessageW(h, WM_MOUSEWHEEL, (-120i32 << 16) as usize, 0);
    for i in 0..16 {
        let time = start + Duration::from_millis(i * 15);
        ui(|u| u.surface.as_mut().unwrap().frame_time(Some(time)));
        UpdateWindow(h);
        let (left, right) = sample();
        ok &= left == fixed && right.iter().any(|c| c & 0xffffff < 0x999999);
        moved += usize::from(last != right);
        last = right;
        if !ui(|u| u.widgets.repaint_after.is_some_and(|ms| ms <= 16)) {
            break;
        }
        SendMessageW(h, WM_TIMER, WIDGET_FRAME, 0);
    }
    ui(|u| u.surface.as_mut().unwrap().frame_time(None));
    // Four fine deltas in the same frame must return immediately.
    for _ in 0..4 {
        SendMessageW(h, WM_MOUSEWHEEL, (30i32 << 16) as usize, 0);
    }
    UpdateWindow(h);
    let restored = sample().1 == top;
    ui(|u| {
        u.draft().sample.truncate(count);
        u.widgets.pointer = pointer;
    });
    InvalidateRect(h, null_mut(), 0);
    UpdateWindow(h);
    println!("menu scroll frames={moved} stable={ok} restored={restored}");
    ok && (2..16).contains(&moved) && restored
}

// Run on the popup thread so the update region can be inspected before
// Windows dispatches WM_PAINT. Drive the real animation ticks synchronously.
unsafe fn check_scroll_frames(h: HWND) -> bool {
    UpdateWindow(h);
    let settings = ui(|u| u.preferences.is_some());
    let region = CreateRectRgn(0, 0, 0, 0);
    if region.is_null() {
        return false;
    }
    // Inspect completed CPU frames separately from the timing test.
    let sample = || {
        ui(|u| {
            let s = u.surface.as_ref().unwrap();
            if settings {
                (s.sample([0, 0, 187, 440]), s.sample([225, 105, 445, 340]))
            } else {
                (
                    s.sample([0, 0, 52, 60]),
                    s.sample([14, u.layout.top, 384, ITEM * 5]),
                )
            }
        })
    };
    let (fixed, mut last) = sample();
    let mut blank = 0;
    let mut changed = 0;
    let mut stale = 0;
    let mut frames = 0;
    let mut timings = Vec::new();
    let mut ok = true;
    for delta in [-120i32, -120, -120, 120, 120, 120] {
        SendMessageW(h, WM_MOUSEWHEEL, (delta << 16) as usize, 0);
        let tick = Instant::now();
        for frame in 1..=32 {
            let start = Instant::now();
            if settings {
                scroll_frame(h, tick + Duration::from_millis(15 * frame));
            }
            GetUpdateRgn(h, region, 0);
            // A frame should update the list but leave the sidebar logo
            // or magnifier and the input row untouched.
            let y = if settings {
                200
            } else {
                ui(|u| u.layout.top + 20)
            };
            ok &=
                PtInRegion(region, px(38), px(37)) == 0 && PtInRegion(region, px(290), px(y)) != 0;
            UpdateWindow(h);
            GdiFlush();
            timings.push(start.elapsed().as_micros());
            let (still, rows) = sample();
            changed += usize::from(still != fixed);
            blank += usize::from(!rows.iter().any(|c| c & 0xffffff < 0x999999));
            stale += usize::from(last == rows);
            last = rows;
            frames += 1;
            if ui(|u| u.preferences.as_ref().is_none_or(|d| d.glide.is_none())) {
                break;
            }
        }
    }
    DeleteObject(region);
    timings.sort_unstable();
    println!(
        "frame paint_us={} p95={}",
        timings[frames / 2],
        timings[frames * 95 / 100]
    );
    println!(
        "scroll settings={settings} frames={frames} clipped={ok} blank={blank} changed={changed} stale={stale}"
    );
    ok && changed == 0
        && blank == 0
        && stale == 0
        && ui(|u| {
            u.preferences
                .as_ref()
                .map_or(u.offset == 0, |d| d.scroll_y == 0)
        })
}

// An isolated desktop has no interactive foreground. Supply that one input,
// but run the real search, Win32 windows, address navigation and GetResult.
#[test]
#[ignore = "private desktop and a disposable IFileOpenDialog with a test file"]
fn attached_picker() {
    use crate::jump::{dialog::tests::check_picker, picker::Picker};
    use windows::Win32::{System::Com as com, UI::Shell as shell};
    unsafe {
        if let Ok(owner) = std::env::var("POPIK_PRIVATE_PICKER") {
            let owner = owner.parse::<u32>().unwrap();
            let desk = OpenDesktopW(
                wide(&format!("PopikAttachment{owner}")).as_ptr(),
                0,
                0,
                0x1ff,
            );
            assert!(!desk.is_null() && SetThreadDesktop(desk) != 0);
            let expected = std::env::current_dir()
                .unwrap()
                .join("target")
                .join(format!("attached-{owner}"))
                .join("科研资料")
                .join("高温传感器 实验记录.txt");
            com::CoInitializeEx(None, com::COINIT_APARTMENTTHREADED)
                .ok()
                .unwrap();
            let dlg: shell::IFileOpenDialog =
                com::CoCreateInstance(&shell::FileOpenDialog, None, com::CLSCTX_INPROC_SERVER)
                    .unwrap();
            dlg.SetTitle(windows::core::w!("Popik private open"))
                .unwrap();
            dlg.SetOptions(
                dlg.GetOptions().unwrap()
                    | shell::FOS_DONTADDTORECENT
                    | shell::FOS_NOCHANGEDIR
                    | shell::FOS_FILEMUSTEXIST,
            )
            .unwrap();
            dlg.SetFileName(windows::core::w!("保留文件名.txt"))
                .unwrap();
            let initial: shell::IShellItem = shell::SHCreateItemFromParsingName(
                &windows::core::HSTRING::from(std::env::current_dir().unwrap().as_os_str()),
                None,
            )
            .unwrap();
            dlg.SetFolder(&initial).unwrap();
            if std::env::var_os("POPIK_CANCEL_PICKER").is_some() {
                if std::env::var_os("POPIK_SECOND_PICKER").is_some() {
                    dlg.SetTitle(windows::core::w!("Popik second open"))
                        .unwrap();
                }
                // Keep a real owner behind the modal picker, like a document window.
                let host = CreateWindowExW(
                    0,
                    w!("STATIC"),
                    w!("Popik test host"),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    10,
                    10,
                    600,
                    480,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null_mut()),
                    null_mut(),
                );
                assert!(!host.is_null());
                let result = dlg.Show(Some(windows::Win32::Foundation::HWND(host)));
                assert_eq!(
                    result.unwrap_err().code(),
                    windows::core::HRESULT::from_win32(ERROR_CANCELLED)
                );
                assert_ne!(IsWindowVisible(host), 0);
                assert_eq!(IsIconic(host), 0);
                assert_ne!(IsWindowEnabled(host), 0);
                assert_eq!(GetActiveWindow(), host);
                DestroyWindow(host);
                drop(initial);
                drop(dlg);
                com::CoUninitialize();
                return;
            }
            // Foreign borderless window for fullscreen detection on this desktop only.
            let screen = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Popik display fixture"),
                WS_POPUP,
                0,
                0,
                300,
                200,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            assert!(!screen.is_null());
            ShowWindow(screen, SW_SHOWNOACTIVATE);
            dlg.Show(None).unwrap();
            DestroyWindow(screen);
            let result = dlg
                .GetResult()
                .unwrap()
                .GetDisplayName(shell::SIGDN_FILESYSPATH)
                .unwrap();
            let path = std::path::PathBuf::from(result.to_string().unwrap());
            com::CoTaskMemFree(Some(result.0.cast()));
            drop(initial);
            drop(dlg);
            com::CoUninitialize();

            assert_eq!(path, expected);
            return;
        }
        let thread_desk = CreateDesktopW(
            wide(&format!("PopikAttachment{}", std::process::id())).as_ptr(),
            null_mut(),
            null_mut(),
            0,
            0x1ff,
            null_mut(),
        );
        assert!(!thread_desk.is_null() && SetThreadDesktop(thread_desk) != 0);
        let desk = thread_desk as usize;
        let root = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("attached-{}", std::process::id()));
        let folder = root.join("科研资料");
        let image = folder.join("高温传感器 实验记录.txt");
        let config = root.join("config.json");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&image, "Popik private dialog test").unwrap();
        let mut prefs = settings::Settings::default();
        prefs.folders.push(root.clone());
        prefs.add_favorite(folder.clone(), true).unwrap();
        prefs.add_favorite(image.clone(), false).unwrap();
        prefs.save(&config).unwrap();
        let parent = root.clone();
        let sub = folder.clone();
        let tester = thread::spawn(move || {
            assert_ne!(SetThreadDesktop(desk as HDESK), 0);
            let mut h = null_mut();
            wait(|| {
                h = FindWindowW(w!("Popik.Popup.v1"), null_mut());
                !h.is_null() && IsWindowVisible(h) != 0
            });
            let _exit = Closer(h);
            let edit = GetDlgItem(h, 1);
            let get = |i| SendMessageW(h, INSPECT, i, 0);
            let front = |win: HWND| SendMessageW(h, INSPECT, 10, win as isize);
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "--ignored",
                    "--exact",
                    "ui::gui_tests::attached_picker",
                    "--nocapture",
                ])
                .env("POPIK_PRIVATE_PICKER", std::process::id().to_string());
            let mut helper = command.spawn().unwrap();
            HOST_PID.store(helper.id(), Ordering::SeqCst);
            let mut picker = null_mut();
            wait(|| {
                picker = FindWindowW(w!("#32770"), w!("Popik private open"));
                let mut pid = 0;
                GetWindowThreadProcessId(picker, &mut pid);
                pid == helper.id() && Picker::detect(picker).is_some_and(|p| p.can_open())
            });
            let mut close_dialog = Closer(picker);
            let rect = |win| {
                let mut r = RECT::default();
                assert_ne!(GetWindowRect(win, &mut r), 0);
                r
            };
            let move_to = |left| {
                SetWindowPos(
                    picker,
                    null_mut(),
                    px(left),
                    px(20),
                    px(700),
                    px(450),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            };
            move_to(12);
            let screen = FindWindowW(w!("STATIC"), w!("Popik display fixture"));
            assert!(!screen.is_null());
            assert!(!fullscreen::active(screen));
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            assert_ne!(
                GetMonitorInfoW(MonitorFromWindow(screen, MONITOR_DEFAULTTONEAREST), &mut mi),
                0
            );
            let r = mi.rcMonitor;
            let resize = |width, height| {
                SetWindowPos(
                    screen,
                    HWND_BOTTOM,
                    r.left,
                    r.top,
                    width,
                    height,
                    SWP_NOACTIVATE,
                )
            };
            assert_ne!(resize(r.right - r.left, r.bottom - r.top), 0);
            assert!(fullscreen::active(screen));
            assert_ne!(resize(300, 200), 0);
            assert!(!fullscreen::active(screen));
            // Pick a real window belonging to the isolated helper process.
            SendMessageW(h, PREFS, 0, 0);
            let pos = |x: i32, y: i32| ((px(y) << 16) | px(x)) as isize;
            let tab = pos(64, Page::Exceptions.y() + 15);
            SendMessageW(h, WM_LBUTTONDOWN, 1, tab);
            SendMessageW(h, WM_LBUTTONUP, 0, tab);
            assert_eq!(get(72), Page::Exceptions as isize);
            SetWindowPos(
                h,
                null_mut(),
                px(160),
                0,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let mut pt = POINT {
                x: rect(picker).left + 25,
                y: rect(picker).top + 15,
            };
            assert_ne!(ScreenToClient(h, &mut pt), 0);
            let release = ((pt.y << 16) | (pt.x & 0xffff)) as isize;
            SendMessageW(h, WM_LBUTTONDOWN, 1, pos(LEFT + 206, OPTIONS_H - 42));
            assert_eq!(get(77), 1);
            SendMessageW(h, WM_MOUSEMOVE, 1, release);
            SendMessageW(h, WM_LBUTTONUP, 0, release);
            assert_eq!(get(78), 1);
            let commands = pos(64, Page::Commands.y() + 15);
            SendMessageW(h, WM_LBUTTONDOWN, 1, commands);
            SendMessageW(h, WM_LBUTTONUP, 0, commands);
            assert_eq!(get(72), Page::Commands as isize);
            let originals = get(95);
            let add = pos(LEFT + 64, OPTIONS_H - 42);
            SendMessageW(h, WM_LBUTTONDOWN, 1, add);
            SendMessageW(h, WM_LBUTTONUP, 0, add);
            assert_eq!(get(19), 1);
            SendMessageW(h, WM_LBUTTONDOWN, 1, pos(LEFT + 206, 325));
            assert_eq!(get(77), 1);
            SendMessageW(h, WM_MOUSEMOVE, 1, release);
            SendMessageW(h, WM_LBUTTONUP, 0, release);
            assert_eq!(
                get(98),
                1,
                "crosshair resolves the test app without launching it"
            );
            PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
            wait(|| get(19) == 0);
            assert_eq!(get(95), originals);
            PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
            wait(|| get(4) == 0);
            assert_eq!(front(picker), 1);
            wait(|| get(79) == 1);
            wait(|| get(0) == 0 && get(8) == 0);
            assert_eq!(get(1), 0);
            let old = rect(h);
            move_to(65);
            wait(|| rect(h).left != old.left);
            assert!((rect(h).left - rect(picker).left).abs() <= 2);
            assert_eq!(get(25), 1, "default folder menu binding");
            // Two independent host processes on this desktop. Only the foreground
            // signal is simulated. Both dialogs and their address controls are real.
            let mut second = command
                .env("POPIK_CANCEL_PICKER", "1")
                .env("POPIK_SECOND_PICKER", "1")
                .spawn()
                .unwrap();
            command
                .env_remove("POPIK_CANCEL_PICKER")
                .env_remove("POPIK_SECOND_PICKER");
            let mut other = null_mut();
            wait(|| {
                other = FindWindowW(w!("#32770"), w!("Popik second open"));
                crate::providers::owner(other) == Some(second.id())
                    && Picker::detect(other).is_some()
            });
            let mut close_other = Closer(other);
            let second_target = Picker::detect(other).unwrap();
            let old_target = Picker::detect(picker).unwrap();
            assert_eq!(front(other), 1);
            assert_eq!(get(BOUND_PICKER), other as isize);
            assert!(!old_target.apply(&sub, false, || get(BOUND_PICKER) == picker as isize));
            let start = std::env::current_dir().unwrap();
            assert!(check_picker(picker, &start) && check_picker(other, &start));
            assert_eq!(front(picker), 1);
            assert_eq!(get(BOUND_PICKER), picker as isize);
            PostMessageW(other, WM_CLOSE, 0, 0);
            wait(|| second.try_wait().unwrap().is_some());
            close_other.0 = null_mut();
            assert!(second.wait().unwrap().success());
            assert!(!second_target.valid());
            assert!(!second_target.apply(&sub, false, || true));
            assert!(old_target.valid());
            assert_eq!(front(null_mut()), 0);
            assert_eq!(get(25), 0, "released outside a picker");
            assert_eq!(IsWindowVisible(h), 0);
            assert_eq!(front(picker), 1);
            assert_eq!(front(h), 1);
            // Return directly to the companion without a foreground event for the host.
            for (vk, finish) in [(VK_J, VK_RETURN), (VK_G, VK_ESCAPE)] {
                SendMessageW(h, PREFS, 0, 0);
                assert_eq!(
                    get(25),
                    0,
                    "settings must let the recorder see both combinations"
                );
                assert_eq!(SendMessageW(h, INSPECT, 88, vk as isize), 1);
                PostMessageW(h, WM_KEYDOWN, finish as usize, 1);
                wait(|| get(4) == 0);
                assert_eq!(
                    get(25),
                    2,
                    "Ctrl+J must work immediately after save or cancel"
                );
                assert_eq!(
                    get(90),
                    0,
                    "a stale Ctrl+G notification must not open the menu"
                );
            }

            // The folder menu must also work without a companion.
            assert_eq!(front(picker), 1);
            SendMessageW(h, PREFS, 0, 0);
            assert_eq!(get(92), 0);
            assert_eq!(get(13), 0);
            assert_eq!(get(25), 2);
            assert_eq!(front(null_mut()), 0);
            assert_eq!(get(25), 0);
            assert_eq!(front(picker), 0);
            assert_eq!(get(25), 2);
            PostMessageW(
                h,
                WM_HOTKEY,
                manual::HOTKEY,
                hotkey_param(MOD_CONTROL, VK_J),
            );
            wait(|| in_menu(h));
            let menu_owner = FindWindowW(w!("STATIC"), w!("Popik.ManualMenu"));
            assert!(!menu_owner.is_null());
            PostMessageW(menu_owner, WM_KEYDOWN, VK_ESCAPE as usize, 1);
            wait(|| !in_menu(h));
            assert!(IsWindowVisible(picker) != 0);
            assert_eq!(front(null_mut()), 0);
            SendMessageW(h, PREFS, 0, 0);
            assert_eq!(get(92), 1);
            assert_eq!(front(picker), 1);
            let search = |text: &str| {
                assert_eq!(front(h), 1);
                SetWindowTextW(edit, wide(text).as_ptr());
                wait(|| get(8) == 0 && get(2) == 1);
            };
            let enter = || {
                PostMessageW(edit, WM_KEYDOWN, VK_RETURN as usize, 0);
            };
            search("科研资料");
            enter();
            assert!(
                check_picker(picker, &sub),
                "folder Enter failed, error={} dock={} hits={}",
                get(12),
                get(13),
                get(2)
            );
            wait(|| get(0) == 0);
            search("科研资料");
            SendMessageW(h, INSPECT, 11, 0);
            assert!(check_picker(picker, &parent), "folder parent failed");
            wait(|| get(0) == 0);
            assert_eq!(front(picker), 1);
            assert_eq!(get(25), 2);
            let started = std::time::Instant::now();
            PostMessageW(
                h,
                WM_HOTKEY,
                manual::HOTKEY,
                hotkey_param(MOD_CONTROL, VK_J),
            );
            let mut owner = null_mut();
            wait(|| {
                owner = FindWindowW(w!("STATIC"), w!("Popik.ManualMenu"));
                let mut pid = 0;
                GetWindowThreadProcessId(owner, &mut pid);
                pid == std::process::id()
            });
            wait(|| in_menu(owner));
            let popup = FindWindowW(popup::CLASS, w!("Popik.Menu"));
            assert_eq!(GetClassLongW(popup, GCL_STYLE) & CS_DROPSHADOW, 0);
            let menu = rect(popup);
            let bar = rect(h);
            println!(
                "Folder menu {}..{} at {}, bar {}..{} at {}",
                menu.top,
                menu.bottom,
                menu.left,
                bar.top,
                bar.top + px(HEAD),
                bar.left
            );
            assert!((menu.left - bar.left).abs() <= px(12));
            assert!(menu.top >= bar.top + px(HEAD) || menu.bottom <= bar.top);
            println!(
                "Folder menu visible after {:?} (includes polling)",
                started.elapsed()
            );
            assert_eq!(menu.bottom - menu.top, px(100) + 2);
            wait(|| rect(popup).bottom - rect(popup).top > menu.bottom - menu.top);
            // Digits must not activate the second row before the favorite click.
            PostMessageW(owner, WM_KEYDOWN, VK_2 as usize, 1);
            PostMessageW(owner, WM_CHAR, '2' as usize, 1);
            let favorite = ((px(68) << 16) | px(80)) as isize;
            PostMessageW(popup, WM_LBUTTONDOWN, 1, favorite);
            PostMessageW(popup, WM_LBUTTONUP, 0, favorite);
            let arrived = check_picker(picker, &sub);
            if !arrived {
                PostMessageW(owner, WM_CANCELMODE, 0, 0);
            }
            assert!(arrived, "Folder menu favorite navigation");
            // Select the delayed manager row after unrelated keypad input.
            wait(|| !in_menu(owner));
            assert_eq!(front(picker), 1);
            assert_eq!(get(25), 2);
            PostMessageW(
                h,
                WM_HOTKEY,
                manual::HOTKEY,
                hotkey_param(MOD_CONTROL, VK_J),
            );
            wait(|| {
                owner = FindWindowW(w!("STATIC"), w!("Popik.ManualMenu"));
                crate::providers::owner(owner) == Some(std::process::id()) && in_menu(owner)
            });
            wait(|| {
                let popup = FindWindowW(popup::CLASS, w!("Popik.Menu"));
                !popup.is_null() && rect(popup).bottom - rect(popup).top > menu.bottom - menu.top
            });
            PostMessageW(owner, WM_KEYDOWN, VK_NUMPAD1 as usize, 1);
            PostMessageW(owner, WM_CHAR, '1' as usize, 1);
            for key in [VK_HOME, VK_DOWN, VK_RETURN] {
                PostMessageW(owner, WM_KEYDOWN, key as usize, 1);
            }
            assert!(
                check_picker(picker, &std::env::current_dir().unwrap()),
                "Folder menu manager navigation"
            );
            search("ＧＷＣＧＱ　＊。txt　size：＜１０ＫＢ");
            check_category_bar(h, [1, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
            click_category(h, 4, search::Category::Text, 1);
            assert_eq!(SendMessageW(h, INSPECT, 9, 8), 1);
            arrows(h, edit);
            SendMessageW(h, INSPECT, 11, 0);
            assert!(check_picker(picker, &sub), "file parent failed");
            wait(|| get(0) == 0);
            assert_eq!(front(h), 1);
            SendMessageW(h, PREFS, 0, 0);
            let click = |x, y| {
                SendMessageW(h, WM_LBUTTONDOWN, 1, ((px(y) << 16) | px(x)) as isize);
                SendMessageW(h, WM_LBUTTONUP, 0, ((px(y) << 16) | px(x)) as isize);
            };
            click(778, 446);
            SendMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
            assert_ne!(IsWindowVisible(h), 0);
            assert_eq!(get(4), 1);
            click(RIGHT - 44, OPTIONS_H - 42);
            wait(|| get(4) == 0 && get(1) == 1 && get(8) == 0);
            assert!((rect(h).top - rect(picker).top).abs() <= 2);
            assert_eq!(front(h), 1);
            assert_eq!(get(2), 2);
            SendMessageW(h, INSPECT, 11, 0);
            assert!(check_picker(picker, &parent));
            wait(|| get(8) == 0 && get(2) > 1);
            SetWindowTextW(edit, w!("cmd"));
            wait(|| get(8) == 0 && get(2) == 0);
            // Leave only the minimum side width and click both rows.
            let original = rect(picker);
            SetWindowPos(
                picker,
                null_mut(),
                r.left,
                original.top,
                r.right - r.left,
                original.bottom - original.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            search("高温 (传感器 | 数据) -草稿");
            wait(|| get(CATEGORY_ROWS) == 2);
            check_category_bar(h, [1, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
            click_category(h, 4, search::Category::Text, 1);
            assert_eq!(SendMessageW(h, INSPECT, 9, 53), 1);
            click_category(h, 0, search::Category::All, 1);
            SetWindowPos(
                picker,
                null_mut(),
                original.left,
                original.top,
                original.right - original.left,
                original.bottom - original.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            check_result_refresh(h, edit);
            SetWindowTextW(edit, w!(""));
            wait(|| get(2) == 2 && get(14) == 0);
            PostMessageW(edit, WM_KEYDOWN, VK_DOWN as usize, 0);
            wait(|| get(14) == 1);
            assert_eq!(SendMessageW(h, INSPECT, 9, 9), 1);
            arrows(h, edit);
            enter();
            wait(|| helper.try_wait().unwrap().is_some() || get(12) == 1);
            assert!(
                helper.try_wait().unwrap().is_some_and(|s| s.success()),
                "file submission failed"
            );
            close_dialog.0 = null_mut();
            wait(|| get(13) == 0 && IsWindowVisible(h) == 0);
            assert_eq!(get(50), 0, "detaching releases the companion surface");
            assert_eq!(get(25), 0, "closed picker must release its shortcut");
            // Cancel from a focused companion without clicking the host dialog.
            let mut helper = command.env("POPIK_CANCEL_PICKER", "1").spawn().unwrap();
            HOST_PID.store(helper.id(), Ordering::SeqCst);
            wait(|| {
                picker = FindWindowW(w!("#32770"), w!("Popik private open"));
                crate::providers::owner(picker) == Some(helper.id())
                    && Picker::detect(picker).is_some()
            });
            close_dialog.0 = picker;
            assert_eq!(front(picker), 1);
            assert_eq!(get(25), 2);
            assert_eq!(front(h), 1);
            SetWindowTextW(edit, w!("test"));
            PostMessageW(
                h,
                WM_HOTKEY,
                manual::HOTKEY,
                hotkey_param(MOD_CONTROL, VK_J),
            );
            wait(|| in_menu(h));
            let escape = |message, flags| {
                assert_ne!(PostMessageW(edit, message, VK_ESCAPE as _, flags), 0);
            };
            let release = || escape(WM_KEYUP, 0xc0010001u32 as isize);
            escape(WM_KEYDOWN, 1);
            wait(|| !in_menu(h));
            release();
            assert!(IsWindowVisible(picker) != 0 && helper.try_wait().unwrap().is_none());
            // A release after deactivation must never cancel a dialog.
            escape(WM_KEYDOWN, 1);
            PostMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
            release();
            thread::sleep(Duration::from_millis(80));
            assert!(IsWindowVisible(picker) != 0);
            // Holding Escape must not expose the host to the rest of the keystroke.
            escape(WM_KEYDOWN, 1);
            escape(WM_KEYDOWN, 0x40010001);
            thread::sleep(Duration::from_millis(150));
            let held_open = IsWindowVisible(picker) != 0;
            release();
            wait(|| helper.try_wait().unwrap().is_some());
            assert!(helper.wait().unwrap().success());
            close_dialog.0 = null_mut();
            assert!(held_open, "cancelled before Escape was released");
            wait(|| get(13) == 0 && IsWindowVisible(h) == 0);
            SendMessageW(h, OPEN, 0, 0);
            wait(|| get(1) == 0 && get(0) == 0);
        });
        run(config.clone());
        tester.join().unwrap();
        let saved = settings::Settings::load(&config);
        assert_eq!(
            saved.keys.bindings[keys::JUMP],
            keys::Chord(MOD_CONTROL, VK_J)
        );
        assert_eq!(saved.mode, Mode::Quick);
        assert_eq!(saved.companion.mode, Mode::Files);
        std::fs::remove_file(config).unwrap();
        std::fs::remove_file(image).unwrap();
        std::fs::remove_dir(folder).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
unsafe fn capture(h: HWND, index: isize) -> std::io::Result<()> {
    let (edit, prefs) = ui(|u| (u.edit, u.preferences.is_some()));
    let mut bounds = RECT::default();
    let menu = if matches!(index, 29 | 35 | 50 | 63 | 64) {
        let window = FindWindowW(
            popup::CLASS,
            if index == 35 {
                w!("Popik.Submenu")
            } else {
                w!("Popik.Menu")
            },
        );
        if crate::providers::owner(window) != Some(std::process::id()) {
            return Err(std::io::Error::other("no local menu"));
        }
        GetClientRect(window, &mut bounds);
        Some(window)
    } else {
        GetClientRect(h, &mut bounds);
        None
    };
    let (w, hgt) = (bounds.right, bounds.bottom);
    let dc = GetDC(h);
    let mem = CreateCompatibleDC(dc);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: w,
            biHeight: -hgt,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bits.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let old = SelectObject(mem, bitmap);
    let drawn = if let Some(window) = menu {
        SendMessageW(window, WM_PRINTCLIENT, mem as usize, PRF_CLIENT as isize);
        true
    } else {
        ui(|u| {
            // Illustrate the companion with fictitious paths, never a machine's test root.
            let demo = matches!(index, 8 | 9 | 53).then(|| {
                let mut entries = vec![search::Hit::new(
                    r"D:\示例\科研资料\高温传感器 实验记录.txt".into(),
                    false,
                    134426670000000000,
                    3210,
                )];
                if index == 9 {
                    entries = vec![
                        search::Hit::new(r"D:\示例\科研资料".into(), true, 134426670000000000, 0),
                        search::Hit::new(
                            r"D:\示例\科研资料\高温传感器 实验记录.txt".into(),
                            false,
                            134426670000000000,
                            3210,
                        ),
                    ];
                }
                std::mem::replace(&mut u.hits, entries.into())
            });
            let ok = u.draw(mem, w, hgt);
            if let Some(old) = demo {
                u.hits = old;
            }
            ok
        })
    };
    if !prefs && menu.is_none() {
        SetViewportOrgEx(mem, px(SEARCH_LEFT), px(19), null_mut());
        SendMessageW(
            edit,
            WM_PRINTCLIENT,
            mem as usize,
            (PRF_CLIENT | PRF_ERASEBKGND) as isize,
        );
    }
    let keyword = GetDlgItem(h, 2);
    if menu.is_none() && prefs && IsWindowVisible(keyword) != 0 {
        let top = if ui(|u| u.draft().finder.is_some()) {
            FIND_Y
        } else {
            EDIT_Y
        };
        SetViewportOrgEx(
            mem,
            px(ui(|u| u.draft().frame.left()) + 18),
            px(top + render::settings_style::EDIT_INSET),
            null_mut(),
        );
        SendMessageW(
            keyword,
            WM_PRINTCLIENT,
            mem as usize,
            (PRF_CLIENT | PRF_ERASEBKGND) as isize,
        );
    }
    GdiFlush();
    let mut rgb = Vec::new();
    for b in std::slice::from_raw_parts(bits as *const [u8; 4], (w * hgt) as usize) {
        rgb.extend_from_slice(&[b[2], b[1], b[0]]);
    }
    SelectObject(mem, old);
    DeleteObject(bitmap);
    DeleteDC(mem);
    ReleaseDC(h, dc);
    if !drawn {
        return Err(std::io::Error::other("failed to draw"));
    }
    std::fs::create_dir_all("target/previews/popik")?;
    let name = [
        "quick",
        "results",
        "settings",
        "files",
        "managers",
        "folders",
        "boolean",
        "companion",
        "bottom",
        "side",
        "favorites",
        "manage",
        "shortcuts",
        "commands",
        "launch",
        "alias",
        "excluded",
        "index-en",
        "settings-en",
        "managers-en",
        "languages",
        "behavior",
        "indexing",
        "pinned",
        "list",
        "more-managers",
        "more-managers-en",
        "managers-end",
        "priorities",
        "result-menu",
        "modes",
        "intervals",
        "menu-settings",
        "compact",
        "compact-index",
        "shell-popup",
        "find-settings",
        "compact-layout",
        "compact-results",
        "jump-exceptions",
        "jump-exceptions-en",
        "about",
        "about-en",
        "compact-about",
        "priorities-en",
        "compact-results-en",
        "layout-companion",
        "add-command",
        "commands-en",
        "compact-command",
        "command-menu",
        "command-result",
        "category-code",
        "category-side",
        "window-options-en",
        "compact-window-options",
        "quick-pinned",
        "filters",
        "compact-filters",
        "filter-edit",
        "filters-en",
        "compact-filters-en",
        "regex-edit",
        "tray",
        "tray-en",
    ][index as usize];
    let file = std::fs::File::create(format!("target/previews/popik/{name}.png"))?;
    let mut enc = png::Encoder::new(file, w as u32, hgt as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&rgb)?;
    Ok(())
}

unsafe fn scaled_window(h: HWND) {
    let mut r = RECT::default();
    assert_ne!(GetWindowRect(h, &mut r), 0);
    let get = |i| SendMessageW(h, INSPECT, i, 0);
    let initial = get(44) as usize;
    for d in [96, 120, 144, 168, 192, 240, initial] {
        SendMessageW(h, WM_DPICHANGED, d | (d << 16), (&raw const r) as isize);
        assert_eq!(get(44) as usize, d);
        get(21);
        assert_eq!(get(50), 1, "visible window has a CPUI surface");
        let hit = |x: i32, y: i32| {
            let physical = |n: i32| (n * d as i32 + 48) / 96;
            SendMessageW(
                h,
                INSPECT,
                HEADER_HIT,
                (physical(y) << 16 | physical(x)) as isize,
            )
        };
        if get(4) == 0 {
            assert_eq!(hit(get(6) as i32 - 36, HEAD / 2), 1, "settings at {d}");
            assert_eq!(hit(18, HEAD / 2), 2, "search drag at {d}");
            let mut e = RECT::default();
            assert_ne!(GetWindowRect(GetDlgItem(h, 1), &mut e), 0);
            assert_eq!(e.bottom - e.top, (32 * d as i32 + 48) / 96);
            let w = get(6) as i32;
            let inset = 216;
            assert_eq!(
                e.right - e.left,
                ((w - inset) * d as i32 + 48) / 96,
                "native edit width"
            );
            assert_eq!(hit(w - 130, HEAD / 2), 1, "pin at {d}");
            if get(2) > 0 {
                assert_eq!(hit(w - 72, HEAD / 2), 1, "right edge of star at {d}");
            }
            assert_eq!(get(45), (21 * d as isize + 48) / 96);
        } else {
            assert_eq!(hit(43, 16), 2, "brand drag at {d}");
        }
    }
}
// Exercise the real tray callback on the private test desktop. Never register
// a notification icon or move the user's pointer.
unsafe fn tray_navigation(h: HWND, edit: HWND, files: bool) {
    let get = |cmd| SendMessageW(h, INSPECT, cmd, 0);
    let open = || {
        PostMessageW(h, TRAY, 0, WM_RBUTTONUP as isize);
        wait(|| in_menu(h));
        FindWindowW(popup::CLASS, w!("Popik.Menu"))
    };
    let press = |menu, key| {
        PostMessageW(menu, WM_KEYDOWN, key as usize, 1);
    };
    PostMessageW(edit, WM_KEYDOWN, VK_ESCAPE as usize, 1);
    wait(|| IsWindowVisible(h) == 0);
    let menu = open();
    assert_eq!(IsWindowVisible(h), 0);
    assert_eq!(SendMessageW(h, INSPECT, 9, if files { 64 } else { 63 }), 1);
    press(menu, VK_ESCAPE);
    wait(|| !in_menu(h));
    assert_eq!(IsWindowVisible(h), 0);

    let menu = open();
    PostMessageW(menu, WM_LBUTTONDOWN, 1, -1);
    wait(|| !in_menu(h));
    assert_eq!(IsWindowVisible(h), 0);
    let original = jump::ENABLED.load(Ordering::Relaxed);
    for expected in [!original, original] {
        let menu = open();
        press(menu, VK_HOME);
        press(menu, VK_DOWN);
        press(menu, VK_SPACE);
        wait(|| !in_menu(h) && jump::ENABLED.load(Ordering::Relaxed) == expected);
    }
    let menu = open();
    press(menu, VK_END);
    press(menu, VK_UP);
    press(menu, VK_RETURN);
    wait(|| get(4) == 1 && get(72) == Page::About as isize);
    assert_eq!(ABOUT_ACTION.lock().unwrap().take(), None);
    let menu = open();
    let d = GetDpiForWindow(menu) as i32;
    let x = 60 * d / 96;
    let y = (4 + 34 * 2 + 8 + 17) * d / 96;
    let point = ((y << 16) | x) as isize;
    PostMessageW(menu, WM_LBUTTONDOWN, 1, point);
    PostMessageW(menu, WM_LBUTTONUP, 0, point);
    wait(|| !in_menu(h) && get(72) == Page::Folders as isize);
    PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
    wait(|| get(4) == 0 && IsWindowVisible(h) != 0);
}

unsafe fn in_menu(h: HWND) -> bool {
    let popup = FindWindowW(popup::CLASS, w!("Popik.Menu"));
    !popup.is_null()
        && IsWindowVisible(popup) != 0
        && GetWindowThreadProcessId(popup, null_mut()) == GetWindowThreadProcessId(h, null_mut())
}
unsafe fn check_menu_position(h: HWND, edit: HWND, top: i32, height: i32) {
    let mut origin = POINT::default();
    assert_ne!(ClientToScreen(h, &mut origin), 0);
    let y = origin.y + px(top);
    let bottom = origin.y + px(top + height);
    let end = GetWindowTextLengthW(edit);
    SendMessageW(edit, EM_SETSEL, end as usize, end as isize);
    MENU_RESULT.store(-1, Ordering::SeqCst);
    PostMessageW(edit, WM_KEYDOWN, VK_RIGHT as usize, 1);
    let mut menu = RECT::default();
    wait(|| {
        let popup = FindWindowW(popup::CLASS, w!("Popik.Menu"));
        in_menu(h)
            && IsWindowVisible(popup) != 0
            && crate::providers::owner(popup) == Some(std::process::id())
            && GetWindowRect(popup, &mut menu) != 0
            && menu.bottom > menu.top
    });
    PostMessageW(edit, WM_KEYDOWN, VK_ESCAPE as usize, 1);
    wait(|| !in_menu(h) && MENU_RESULT.load(Ordering::SeqCst) == 0);
    // Very short work areas can force the system to place the popup to one side.
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    assert_ne!(
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut monitor),
        0
    );
    let room = (y - monitor.rcWork.top).max(monitor.rcWork.bottom - bottom);
    if room >= menu.bottom - menu.top + px(4) {
        let gap = (menu.top - bottom).max(y - menu.bottom);
        assert!(
            (0..=px(4)).contains(&gap),
            "selected row {y}..{bottom}, popup {}..{}",
            menu.top,
            menu.bottom
        );
    }
    println!(
        "row={y}..{bottom}, menu={}..{}, x={}",
        menu.top,
        menu.bottom,
        menu.left - origin.x
    );
}

// Exercise the message gate without injecting input into the user's desktop.
unsafe fn composing_enter(h: HWND, field: HWND) {
    IME_CHECKED.store(false, Ordering::Release);
    SendMessageW(field, WM_IME_STARTCOMPOSITION, 0, 0);
    PostMessageW(field, WM_KEYDOWN, VK_RETURN as usize, 1);
    PostMessageW(h, INSPECT, IME_BARRIER, 0);
    wait(|| IME_CHECKED.load(Ordering::Acquire));
    SendMessageW(field, WM_IME_ENDCOMPOSITION, 0, 0);
}

unsafe fn arrows(h: HWND, edit: HWND) {
    let post = |k: u16| {
        assert_ne!(PostMessageW(edit, WM_KEYDOWN, k as usize, 1), 0);
    };
    let in_menu = || in_menu(h);
    MENU_RESULT.store(-1, Ordering::SeqCst);
    let len = GetWindowTextLengthW(edit) as usize;
    let caret = || SendMessageW(edit, EM_GETSEL, 0, 0) as usize;
    let selected = SendMessageW(h, INSPECT, 14, 0);
    SendMessageW(edit, EM_SETSEL, len, len as isize);
    if len > 0 {
        post(VK_LEFT);
        wait(|| caret() & 0xffff < len);
        post(VK_RIGHT);
        wait(|| caret() == len | (len << 16));
        assert!(!in_menu());
        SendMessageW(edit, EM_SETSEL, 0, len as isize);
        post(VK_RIGHT);
        wait(|| caret() == len | (len << 16));
        assert!(!in_menu());
    }
    post(VK_RIGHT);
    wait(in_menu);
    post(VK_ESCAPE);
    wait(|| !in_menu() && MENU_RESULT.load(Ordering::SeqCst) == 0);
    assert_ne!(IsWindowVisible(h), 0);
    assert_eq!(GetWindowTextLengthW(edit) as usize, len);
    assert_eq!(SendMessageW(h, INSPECT, 14, 0), selected);
    PostMessageW(h, INSPECT, 87, 0);
    wait(in_menu);
    post(VK_DOWN);
    if SendMessageW(h, INSPECT, 13, 0) == 0 {
        assert_eq!(SendMessageW(h, INSPECT, 9, 29), 1);
    }
    post(VK_UP);
    post(VK_LEFT);
    wait(|| !in_menu() && MENU_RESULT.load(Ordering::SeqCst) == 0);
    assert_eq!(SendMessageW(h, INSPECT, 14, 0), selected);
    post(VK_RIGHT);
    wait(in_menu);
    post(VK_DOWN);
    post(VK_DOWN);
    post(VK_UP);
    post(VK_RETURN);
    wait(|| !in_menu());
    wait(|| MENU_RESULT.load(Ordering::SeqCst) != 0);
    assert_eq!(
        MENU_RESULT.load(Ordering::SeqCst),
        if SendMessageW(h, INSPECT, 46, 0) != 0 {
            3
        } else {
            2
        }
    );
}
#[track_caller]
fn wait(mut f: impl FnMut() -> bool) {
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(30));
        if f() {
            return;
        }
    }
    panic!("window state did not settle");
}
struct Closer(HWND);
impl Drop for Closer {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                PostMessageW(self.0, WM_CLOSE, 0, 0);
            }
        }
    }
}

#[test]
#[ignore = "two layouts of the real Win32 window on an isolated desktop"]
fn search_window() {
    unsafe {
        let desktop = CreateDesktopW(
            wide(&format!("PopikScene{}", std::process::id())).as_ptr(),
            null_mut(),
            null_mut(),
            0,
            0x1ff,
            null_mut(),
        );
        assert!(!desktop.is_null() && SetThreadDesktop(desktop) != 0);
        let desk = desktop as usize;
        let base = std::env::temp_dir().join(format!("popik-gui-{}", std::process::id()));
        std::fs::create_dir(&base).unwrap();
        let path = base.join("settings.json");
        let mut seed = settings::Settings::default();
        // Keep account-specific application paths out of screenshots.
        seed.commands.0[0].path = r"C:\Program Files\PowerShell\7\pwsh.exe".into();
        seed.jump_exceptions
            .push(r"C:\Program Files\Demo\Editor.exe".into());
        seed.save(&path).unwrap();
        for files in [false, true] {
            if files {
                // A regular file as parent makes this target impossible to launch.
                let mut data = settings::Settings::load(&path);
                data.commands
                    .put(None, "gone", path.join("missing.exe"))
                    .unwrap();
                data.save(&path).unwrap();
            }
            let t = thread::spawn(move || {
                assert_ne!(SetThreadDesktop(desk as HDESK), 0);
                let mut h = null_mut();
                wait(|| {
                    h = FindWindowW(w!("Popik.Popup.v1"), null_mut());
                    !h.is_null() && IsWindowVisible(h) != 0
                });
                let _closer = Closer(h);
                let get = |cmd| SendMessageW(h, INSPECT, cmd, 0);
                let click = |x, y| {
                    SendMessageW(h, WM_LBUTTONDOWN, 1, ((px(y) << 16) | px(x)) as isize);
                    SendMessageW(h, WM_LBUTTONUP, 0, ((px(y) << 16) | px(x)) as isize);
                };
                let snap = |i| {
                    assert_eq!(SendMessageW(h, INSPECT, 9, i), 1);
                };
                let edit = GetDlgItem(h, 1);
                wait(|| get(8) == 0);
                tray_navigation(h, edit, files);
                if !files {
                    let mut windows = vec![];
                    for i in 0..2 {
                        let t = std::time::Instant::now();
                        let source = SendMessageW(h, INSPECT, 80, i);
                        assert_ne!(source, 0);
                        windows.push(source);
                        while get(81) != i + 1 {
                            assert!(
                                t.elapsed() < Duration::from_secs(3),
                                "wrong active folder for source {i}"
                            );
                            thread::yield_now();
                        }
                        println!(
                            "synthetic manager {i} folder available after {:?} including test polling",
                            t.elapsed()
                        );
                    }
                    for source in windows {
                        SendMessageW(h, INSPECT, 82, source);
                    }
                    assert_eq!(get(81), 0);
                }
                if files {
                    assert_eq!(get(37), 1, "language restored on restart");
                    wait(|| get(2) == 6);
                    assert_eq!(get(1), 1);
                    SetWindowTextW(edit, w!("gone"));
                    wait(|| get(16) == 1 && get(8) == 0);
                    PostMessageW(edit, WM_KEYDOWN, VK_RETURN as usize, 1);
                    wait(|| get(4) == 1 && get(19) == 1);
                    assert_eq!(get(94), 1, "missing command returns to the editor");
                    PostMessageW(h, WM_KEYDOWN, VK_RETURN as usize, 1);
                    wait(|| get(94) == 1);
                    PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                    wait(|| get(19) == 0);
                    PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                    wait(|| get(4) == 0);
                    SetWindowTextW(edit, w!(""));
                    wait(|| get(2) == 6 && get(8) == 0);
                    SendMessageW(h, PREFS, 0, 0);
                    click(LANG_X + 60, LANG_Y + LANG_ROW / 2);
                    click(LANG_X + 60, LANG_Y - 46);
                    click(65, Page::Behavior.y() + 15);
                    click(380, 162);
                    click(380, 316);
                    click(RIGHT - 44, OPTIONS_H - 42);
                    assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST, 0);
                    SendMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
                    assert_ne!(IsWindowVisible(h), 0);
                    click(get(6) as i32 - 135, 32);
                    assert_ne!(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST, 0);
                    SendMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
                    assert_ne!(IsWindowVisible(h), 0);
                    snap(23);
                    assert_eq!(get(PINNED), 1);
                    get(TOGGLE_PIN);
                    assert_eq!(get(PINNED), 0);
                    get(TOGGLE_PIN);
                    assert_eq!(get(PINNED), 1);
                    PostMessageW(edit, WM_KEYDOWN, VK_HOME as usize, 1);
                    wait(|| get(14) == 0 && get(3) == 0);
                    check_menu_position(h, edit, HEAD + BAR + ROW, ROW);
                    check_main_categories(h, edit);
                    SetWindowTextW(edit, w!("实验 | 报告 | 论文 | 图 | 会议"));
                    wait(|| get(8) == 0 && get(2) > 5);
                    snap(24);
                    let before = get(2);
                    click_category(h, 5, search::Category::Code, 1);
                    click_category(h, 0, search::Category::All, before);
                    scaled_window(h);
                    arrows(h, edit);
                    check_result_refresh(h, edit);
                    SetWindowTextW(edit, w!(""));
                    wait(|| get(8) == 0 && get(2) == 6);
                    click(get(6) as i32 - 135, 32);
                    assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST, 0);
                    SetWindowPos(h, null_mut(), 36, 45, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
                    SendMessageW(h, WM_EXITSIZEMOVE, 0, 0);
                    PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 0);
                    wait(|| IsWindowVisible(h) == 0);
                    assert_eq!(get(50), 0, "hidden window released drawing buffers");
                    SendMessageW(h, OPEN, 0, 0);
                    let mut moved = RECT::default();
                    GetWindowRect(h, &mut moved);
                    assert_eq!((moved.left, moved.top), (36, 45));
                    SendMessageW(h, PREFS, 0, 0);
                    click(380, 188);
                    click(RIGHT - 44, OPTIONS_H - 42);
                    wait(|| get(0) == 0 && get(4) == 0 && get(1) == 0);
                    SendMessageW(h, OPEN, 0, 0);
                    assert_eq!(get(0), 0);
                    return;
                }
                assert_eq!(get(0), 0);
                let mut work = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as _,
                    ..Default::default()
                };
                GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut work);
                let mut rect = RECT::default();
                GetWindowRect(h, &mut rect);
                assert!((rect.top + rect.bottom - work.rcWork.top - work.rcWork.bottom).abs() <= 1);
                assert!((rect.left + rect.right - work.rcWork.left - work.rcWork.right).abs() <= 1);
                assert_eq!(get(49), 1);
                snap(0);
                scaled_window(h);
                assert_eq!(get(PINNED), 0);
                assert_eq!(get(TOGGLE_PIN), 1);
                assert_eq!(get(PINNED), 1);
                snap(56);
                SendMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
                assert_ne!(IsWindowVisible(h), 0);
                click(get(6) as i32 - 135, 32);
                assert_eq!(get(PINNED), 0);
                get(TOGGLE_PIN);
                PostMessageW(edit, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| IsWindowVisible(h) == 0);
                SendMessageW(h, OPEN, 0, 0);
                assert_eq!(get(PINNED), 0);
                composing_enter(h, edit);
                assert_ne!(IsWindowVisible(h), 0);
                assert!(!in_menu(h));
                check_main_categories(h, edit);
                // Exercise the contextual shortcut action with a local test result.
                SetWindowTextW(edit, w!("实验"));
                wait(|| get(8) == 0 && get(2) == 6);
                click_category(h, 5, search::Category::Code, 1);
                snap(52);
                click_category(h, 7, search::Category::Audio, 0);
                let toggle_categories = || {
                    SendMessageW(h, PREFS, 0, 0);
                    click(65, Page::Behavior.y() + 15);
                    get(21);
                    let before = get(HIDE_CATEGORIES);
                    click(RIGHT - 32, 475);
                    assert_ne!(get(HIDE_CATEGORIES), before);
                };
                toggle_categories();
                click(RIGHT - 32, 534);
                click(RIGHT - 32, 594);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(4) == 0 && get(CATEGORY_ROWS) == 1 && get(2) == 0);
                toggle_categories();
                assert_eq!(get(ALLOW_FULLSCREEN), 0);
                assert_eq!(get(STARTUP), 0);
                click(RIGHT - 32, 534);
                click(RIGHT - 32, 594);
                click(RIGHT - 44, OPTIONS_H - 42);
                wait(|| get(CATEGORY_ROWS) == 0 && get(8) == 0 && get(2) == 6);
                assert_eq!(get(CATEGORY), search::Category::All as isize);
                assert_eq!(SendMessageW(h, INSPECT, BACKWARD, VK_TAB as isize), 0);
                toggle_categories();
                assert_eq!(get(ALLOW_FULLSCREEN), 1);
                assert_eq!(get(STARTUP), 1);
                click(RIGHT - 32, 534);
                click(RIGHT - 32, 594);
                click(RIGHT - 44, OPTIONS_H - 42);
                wait(|| get(CATEGORY_ROWS) == 1 && get(8) == 0 && get(2) == 6);
                // Keep the same live query through cancel, save, pause and removal.
                let open_filters = || {
                    SendMessageW(h, PREFS, 0, 0);
                    click(65, Page::Results.y() + 15);
                    click(LEFT + 160, HEADER / 2);
                    assert_eq!(get(FILTER_TAB), 1);
                };
                let save_filters = |count| {
                    click(RIGHT - 44, OPTIONS_H - 42);
                    wait(|| get(4) == 0 && get(8) == 0 && get(2) == count);
                };
                for save in [false, true] {
                    open_filters();
                    assert_eq!(get(EXTENSIONS), 0);
                    click(565, 253);
                    assert_eq!(get(FILTER_EDIT), 1);
                    SetWindowTextW(GetDlgItem(h, 2), w!("docx"));
                    click(RIGHT - 50, OPTIONS_H - 42);
                    assert_eq!(get(EXTENSIONS), 1);
                    if save {
                        assert_eq!(get(75), 1, "failed save must keep filters in the draft");
                        assert_eq!(get(EXTENSIONS), 1);
                        assert_eq!(get(2), 6);
                        save_filters(5);
                    } else {
                        // Show only changes on this page in the guide.
                        SendMessageW(h, INSPECT, 48, 3072);
                        click(LEFT + 50, 323);
                        SetWindowTextW(GetDlgItem(h, 2), w!("tmp, bak, log"));
                        click(RIGHT - 50, OPTIONS_H - 42);
                        for word in ["副本", "旧版"] {
                            click(RIGHT - 53, 253);
                            SetWindowTextW(GetDlgItem(h, 2), wide(word).as_ptr());
                            if word == "旧版" {
                                snap(59);
                            }
                            click(RIGHT - 50, OPTIONS_H - 42);
                        }
                        click(587, 175);
                        click(RIGHT - 30, 175);
                        assert_eq!(get(EXTENSIONS), 3);
                        assert_eq!(get(KEYWORDS), 2);
                        // The full-width panel has its own editor, validation and list.
                        let regex_add = || click(RIGHT - 53, 500);
                        regex_add();
                        let rule = GetDlgItem(h, 2);
                        for bad in ["[", ".*"] {
                            SetWindowTextW(rule, wide(bad).as_ptr());
                            click(RIGHT - 50, OPTIONS_H - 42);
                            assert_eq!(get(17), 1);
                            assert_eq!(get(FILTER_EDIT), 1);
                            assert_eq!(get(PATTERNS), 0);
                        }
                        SetWindowTextW(rule, wide(r"(?i)^报告[0-9]+\.pdf$").as_ptr());
                        assert_eq!(get(17), 0);
                        snap(62);
                        click(RIGHT - 50, OPTIONS_H - 42);
                        assert_eq!(get(PATTERNS), 1);
                        snap(57);
                        click(LEFT + 50, 548);
                        assert_eq!(get(FILTER_EDIT), 1);
                        SetWindowTextW(rule, wide(r"\.log$").as_ptr());
                        click(RIGHT - 50, OPTIONS_H - 42);
                        assert_eq!(get(PATTERNS), 1);
                        click(RIGHT - 45, 548);
                        assert_eq!(get(PATTERNS), 0);
                        PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                        wait(|| get(4) == 0 && get(2) == 6);
                    }
                }
                open_filters();
                click(RIGHT - CLOSE_SPACE - 18, HEADER / 2);
                save_filters(6);
                open_filters();
                assert_eq!(get(EXTENSIONS), 1);
                click(RIGHT - CLOSE_SPACE - 18, HEADER / 2);
                click(575, 323);
                assert_eq!(get(EXTENSIONS), 0);
                save_filters(6);
                get(96);
                PostMessageW(edit, WM_KEYDOWN, VK_APPS as usize, 1);
                wait(|| in_menu(h));
                let menu = FindWindowW(popup::CLASS, w!("Popik.Menu"));
                let mut bounds = RECT::default();
                GetClientRect(menu, &mut bounds);
                snap(50);
                let pt = (((bounds.bottom - px(62)) << 16) | px(82)) as isize;
                PostMessageW(menu, WM_MOUSEMOVE, 0, pt);
                PostMessageW(menu, WM_LBUTTONDOWN, 1, pt);
                PostMessageW(menu, WM_LBUTTONUP, 0, pt);
                wait(|| get(4) == 1 && get(19) == 1);
                assert_eq!(get(72), Page::Commands as isize);
                let field = GetDlgItem(h, 2);
                let mut buf = [0u16; 64];
                let len = GetWindowTextW(field, buf.as_mut_ptr(), 64);
                assert_eq!(String::from_utf16_lossy(&buf[..len as usize]), "calc");
                PostMessageW(field, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(19) == 0);
                assert_eq!(
                    get(95),
                    crate::launcher::Commands::default().0.len() as isize
                );
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(4) == 0);
                SetWindowTextW(edit, w!(""));
                wait(|| get(8) == 0 && get(0) == 0);
                // Choosing a card and cancelling must not change future invocations.
                SendMessageW(h, PREFS, 0, 0);
                click(735, 180);
                assert_eq!(
                    get(75),
                    1,
                    "write failure must preserve draft and saved mode"
                );
                SendMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
                assert_ne!(IsWindowVisible(h), 0);
                assert_eq!(get(4), 1);
                assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST, 0);
                SendMessageW(h, OPEN, 0, 0);
                assert_eq!(get(4), 1);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 0);
                wait(|| get(4) == 0 && get(0) == 0);
                SetWindowTextW(edit, w!("实验"));
                wait(|| get(8) == 0 && get(2) == 6);
                SendMessageW(h, PREFS, 0, 0);
                SendMessageW(h, INSPECT, 48, 10240);
                click(RIGHT - 44, OPTIONS_H - 42);
                wait(|| get(8) == 0 && get(2) == 4 && get(21) == 128);
                SetWindowTextW(edit, w!("实验 size：１ＫＢ～１０ＫＢ"));
                wait(|| get(8) == 0 && get(2) == 2);
                SetWindowTextW(edit, w!("实验"));
                wait(|| get(8) == 0 && get(2) == 4);
                SendMessageW(h, PREFS, 0, 0);
                SendMessageW(h, INSPECT, 48, 0);
                click(RIGHT - 44, OPTIONS_H - 42);
                wait(|| get(8) == 0 && get(2) == 6);
                check_result_refresh(h, edit);
                SetWindowTextW(edit, w!("pwsh"));
                wait(|| get(16) == 1 && get(8) == 0 && get(0) > 0);
                snap(14);
                click_category(h, 4, search::Category::Text, 0);
                click_category(h, 2, search::Category::App, 1);
                assert_eq!(get(16), 1);
                SetWindowTextW(edit, w!("　"));
                wait(|| get(CATEGORY_ROWS) == 0 && get(CATEGORY) == search::Category::All as isize);
                SetWindowTextW(edit, w!("cmd"));
                wait(|| get(16) == 1 && get(8) == 0);
                SendMessageW(edit, WM_SETTEXT, 0, w!("实验") as isize);
                wait(|| get(2) >= 4);
                let star = || click(get(6) as i32 - 96, 34);
                star();
                snap(1);
                arrows(h, edit);
                PostMessageW(edit, WM_KEYDOWN, VK_F2 as usize, 1);
                wait(|| get(47) == 1);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(47) == 0);
                SendMessageW(
                    edit,
                    WM_SETTEXT,
                    0,
                    w!("实验 （数据｜方案） －归档") as isize,
                );
                wait(|| get(2) == 4 && get(8) == 0);
                snap(6);
                SendMessageW(
                    edit,
                    WM_SETTEXT,
                    0,
                    w!("＂实验方案＂　＊．ＤＯＣＸ") as isize,
                );
                wait(|| get(2) == 1 && get(8) == 0);
                star();
                SendMessageW(edit, WM_SETTEXT, 0, w!("待读") as isize);
                wait(|| get(2) == 1 && get(8) == 0);
                star();
                SendMessageW(edit, WM_SETTEXT, 0, w!("doc") as isize);
                wait(|| get(2) == 2);
                SendMessageW(edit, WM_SETTEXT, 0, w!("实验 汇总 xlsx") as isize);
                wait(|| get(2) == 1);
                star();
                SendMessageW(edit, WM_SETTEXT, 0, w!("扫描") as isize);
                wait(|| get(2) == 110 && get(0) == 8);
                PostMessageW(edit, WM_KEYDOWN, VK_END as usize, 1);
                wait(|| get(14) == 109 && get(3) > 0);
                assert_eq!(get(49), 1);
                for (key, expected) in [
                    (VK_ESCAPE, 0),
                    (VK_RETURN, 0),
                    (VK_RIGHT, 1),
                    (VK_LBUTTON, 1),
                ] {
                    let hwnd = h as usize;
                    let t = thread::spawn(move || SendMessageW(hwnd as HWND, INSPECT, 65, 0));
                    let mut dlg = null_mut();
                    wait(|| {
                        dlg = FindWindowW(w!("STATIC"), w!("Popik"));
                        !dlg.is_null() && GetWindow(dlg, GW_OWNER) == h && IsWindowVisible(dlg) != 0
                    });
                    if key == VK_LBUTTON {
                        let mut r = RECT::default();
                        GetClientRect(dlg, &mut r);
                        let point = (((r.bottom - px(40)) << 16) | (r.right - px(65))) as isize;
                        SendMessageW(dlg, WM_MOUSEMOVE, 0, point);
                        SendMessageW(dlg, WM_LBUTTONDOWN, 1, point);
                        SendMessageW(dlg, WM_LBUTTONUP, 0, point);
                        PostMessageW(dlg, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                    } else {
                        PostMessageW(dlg, WM_KEYDOWN, key as usize, 1);
                    }
                    if key == VK_RIGHT {
                        PostMessageW(dlg, WM_KEYDOWN, VK_RETURN as usize, 1);
                    }
                    assert_eq!(t.join().unwrap(), expected);
                }
                arrows(h, edit);
                let menu_key = |k: u16| {
                    PostMessageW(edit, WM_KEYDOWN, k as usize, 1);
                };
                menu_key(VK_RIGHT);
                wait(|| in_menu(h));
                menu_key(VK_UP);
                wait(|| get(61) == 1);
                menu_key(VK_RIGHT);
                wait(|| get(62) == 1);
                menu_key(VK_RETURN);
                wait(|| !in_menu(h) && MENU_RESULT.load(Ordering::SeqCst) == actions::COPY);
                menu_key(VK_RIGHT);
                wait(|| in_menu(h));
                assert_eq!(get(60), 0);
                menu_key(VK_UP);
                menu_key(VK_UP);
                menu_key(VK_RIGHT);
                wait(|| get(60) == 1);
                assert_eq!(get(68), 1);
                let child = || FindWindowW(popup::CLASS, w!("Popik.Submenu"));
                wait(|| IsWindowVisible(child()) != 0);
                assert_eq!(GetClassLongW(child(), GCL_STYLE) & CS_DROPSHADOW, 0);
                if std::env::var_os("POPIK_MENU_INSPECT").is_some() {
                    snap(35);
                }

                menu_key(VK_ESCAPE);
                thread::sleep(Duration::from_millis(80));
                assert!(in_menu(h));
                menu_key(VK_ESCAPE);
                wait(|| !in_menu(h));
                assert_ne!(IsWindowVisible(h), 0);
                assert_eq!(get(69), 1);
                // Drive hover, cascading and toolbar clicks through the root capture.
                menu_key(VK_RIGHT);
                wait(|| in_menu(h));
                let root = FindWindowW(popup::CLASS, w!("Popik.Menu"));
                assert_eq!(GetClassLongW(root, GCL_STYLE) & CS_DROPSHADOW, 0);
                let mut client = RECT::default();
                GetClientRect(root, &mut client);
                let pt = |x: i32, y: i32| ((y << 16) | x) as isize;
                PostMessageW(root, WM_MOUSEMOVE, 0, pt(px(80), client.bottom - px(18)));
                wait(|| IsWindowVisible(child()) != 0);
                let copy = pt(px(118), px(26));
                PostMessageW(root, WM_MOUSEMOVE, 0, copy);
                wait(|| child().is_null());
                PostMessageW(root, WM_LBUTTONDOWN, 1, copy);
                PostMessageW(root, WM_LBUTTONUP, 0, copy);
                wait(|| !in_menu(h) && MENU_RESULT.load(Ordering::SeqCst) == actions::COPY);
                assert_eq!(get(14), 109);
                check_menu_position(h, edit, HEAD + CATEGORY_ROW + 7 * ITEM, ITEM);
                PostMessageW(edit, WM_KEYDOWN, VK_UP as usize, 1);
                wait(|| get(14) == 108);
                check_menu_position(h, edit, HEAD + CATEGORY_ROW + 6 * ITEM, ITEM);
                PostMessageW(edit, WM_KEYDOWN, VK_HOME as usize, 1);
                wait(|| get(14) == 0 && get(3) == 0);
                check_menu_position(h, edit, HEAD + CATEGORY_ROW, ITEM);
                assert_eq!(get(EDIT_LAYOUT), 1, "unchanged native edit stays valid");
                assert_eq!(get(HOVER_PAINT), 1, "only changing hover needs paint");
                assert_eq!(get(51), 1, "results scroll repaint");
                SendMessageW(h, WM_MOUSEWHEEL, (-120i32 << 16) as usize, 0);
                assert!(get(3) > 0);
                SendMessageW(edit, WM_SETTEXT, 0, w!("") as isize);
                wait(|| get(0) == 0);
                click(get(6) as i32 - 36, 34);
                assert_eq!(get(4), 1);
                // Directional page shortcuts and control traversal are independent.
                let press = |k: u16| {
                    PostMessageW(h, WM_KEYDOWN, k as usize, 1);
                };
                press(VK_TAB);
                wait(|| get(72) == Page::Behavior as isize);
                SendMessageW(h, INSPECT, BACKWARD, VK_TAB as isize);
                assert_eq!(get(72), Page::Layout as isize);
                press(VK_F6);
                wait(|| get(FOCUS_NAME) == 1);
                SendMessageW(h, INSPECT, BACKWARD, VK_F6 as isize);
                assert_eq!(get(FOCUS_NAME), 3, "reverse traversal reaches Save");
                press(VK_F6);
                wait(|| get(FOCUS_NAME) == 1);
                press(VK_F6);
                wait(|| get(FOCUS_NAME) == 2);
                press(VK_SPACE);
                wait(|| get(41) == 1);
                press(VK_ESCAPE);
                wait(|| get(41) == 0);
                assert_eq!(get(72), Page::Layout as isize);
                click(742, 180);
                assert_eq!(get(76), 1, "click on the preview selects its card");
                SendMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
                assert_eq!(get(4), 1);
                snap(2);
                SendMessageW(h, INSPECT, 64, 1);
                snap(37);
                SendMessageW(h, INSPECT, 64, 0);
                click(90, SettingsFrame::default().brand() + 18);
                assert_eq!(get(73), 1);
                let find = GetDlgItem(h, 2);
                SetWindowTextW(find, w!("排除"));
                composing_enter(h, find);
                assert_eq!(get(73), 1, "IME confirmation must not navigate");
                assert_eq!(GetWindowTextLengthW(find), 2);
                snap(36);
                assert_eq!(get(45), px(render::settings_style::HEADING) as isize);
                PostMessageW(find, WM_KEYDOWN, VK_RETURN as usize, 1);
                wait(|| get(73) == 0);
                assert_eq!(get(72), Page::Folders as isize);
                assert_eq!(get(24), 1);
                click(300, HEADER + 24);
                assert_eq!(get(74), 1);
                SetWindowTextW(find, w!("English"));
                PostMessageW(find, WM_KEYDOWN, VK_RETURN as usize, 1);
                wait(|| get(73) == 0 && get(41) == 1);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(41) == 0);
                assert_eq!(get(74), 1);
                SetWindowTextW(find, w!("no-matches"));
                PostMessageW(find, WM_KEYDOWN, VK_RETURN as usize, 1);
                PostMessageW(find, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(73) == 0);
                assert_eq!(get(4), 1);
                let language_menu = || click(LANG_X + 60, LANG_Y + LANG_ROW / 2);
                // The language popup opens upward above the bottom-aligned selector.
                let choose = |slot: i32| click(LANG_X + 65, LANG_Y - 46 + slot * 28);
                language_menu();
                assert_eq!(get(41), 1);
                snap(20);
                SendMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
                assert_eq!(get(41), 0);
                assert_eq!(get(4), 1);
                PostMessageW(h, WM_KEYDOWN, VK_F4 as usize, 0);
                wait(|| get(41) == 1);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 0);
                wait(|| get(41) == 0);
                assert_eq!(get(4), 1);
                let tab = |p: Page| click(69, p.y() + 20);
                tab(Page::About);
                assert_eq!(get(72), Page::About as isize);
                snap(41);
                assert_eq!(ABOUT_ACTION.lock().unwrap().take(), None);
                for (x, y, target) in [
                    (LEFT + 110, 361, Target::OpenProject),
                    (RIGHT - 80, 439, Target::OpenGuide),
                    (RIGHT - 80, 347, Target::CopyProject),
                    (RIGHT - 80, 539, Target::ShowLicenses),
                ] {
                    click(x, y);
                    get(21);
                    assert_eq!(ABOUT_ACTION.lock().unwrap().take(), Some(target));
                    assert_eq!(get(72), Page::About as isize);
                }
                SendMessageW(h, INSPECT, 64, 1);
                snap(43);
                // Version and platform information share the footer with Save and Cancel.
                click(305, 482);
                assert_eq!(get(72), Page::About as isize);
                assert_eq!(ABOUT_ACTION.lock().unwrap().take(), None);
                SendMessageW(h, INSPECT, 64, 0);
                tab(Page::Exceptions);
                snap(39);
                let aim = ((px(OPTIONS_H - 42) << 16) | px(LEFT + 206)) as isize;
                SendMessageW(h, WM_LBUTTONDOWN, 1, aim);
                assert_eq!(get(77), 1);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(77) == 0);
                assert_eq!(get(72), Page::Exceptions as isize);
                tab(Page::Menu);
                wait(|| get(70) >= 0);
                assert!(get(70) > 0, "Windows commands should load without a picker");
                println!("automatic Windows commands={}", get(70));
                let drag = |x: i32, y: i32, to_x: i32, to_y: i32| {
                    let coords = |x, y| ((px(y) << 16) | px(x)) as isize;
                    SendMessageW(h, WM_LBUTTONDOWN, 1, coords(x, y));
                    SendMessageW(h, WM_MOUSEMOVE, 1, coords(x + 10, y + 5));
                    get(21);
                    SendMessageW(h, WM_MOUSEMOVE, 1, coords(to_x, to_y));
                    get(21);
                    assert_eq!(get(67), 1, "drag did not start");
                    SendMessageW(h, WM_LBUTTONUP, 0, coords(to_x, to_y));
                    get(21);
                };
                get(21);
                drag(716, HEADER + 59, 266, HEADER + 67);
                assert_eq!(get(71), 1, "persist only the moved Windows command");
                click(320, OPTIONS_H - 42);
                assert_eq!(get(63), 4);
                get(66);
                get(21);
                assert_eq!(get(99), 1, "independent CPUI menu scroll");
                snap(32);
                SendMessageW(h, INSPECT, 64, 1);
                snap(33);
                SendMessageW(h, INSPECT, 64, 0);
                assert_eq!(get(63), 4);
                drag(290, HEADER + 70, 742, HEADER + 225);
                assert_eq!(get(63), 5);
                drag(716, HEADER + 59, 266, HEADER + 67);
                assert_eq!(get(63), -1);
                drag(289, HEADER + 70, 405, HEADER + 70);
                assert_eq!(get(63), 5);
                drag(289, HEADER + 70, 335, HEADER + 230);
                assert_eq!(get(63), -1);
                click(320, OPTIONS_H - 42);
                assert_eq!(get(63), 4);
                tab(Page::Behavior);
                snap(21);
                assert_eq!(get(ALLOW_FULLSCREEN), 0);
                assert_eq!(get(STARTUP), 0);
                click(RIGHT - 32, 534);
                click(RIGHT - 32, 594);
                assert_eq!(get(ALLOW_FULLSCREEN), 1);
                assert_eq!(get(STARTUP), 1);
                click(RIGHT - 32, 534);
                click(RIGHT - 32, 594);
                assert_eq!(get(ALLOW_FULLSCREEN), 0);
                assert_eq!(get(STARTUP), 0);
                tab(Page::Layout);
                tab(Page::Behavior);
                SendMessageW(h, INSPECT, 64, 1);
                snap(55);
                press(VK_UP);
                press(VK_UP);
                press(VK_SPACE);
                wait(|| get(HIDE_CATEGORIES) == 1);
                press(VK_SPACE);
                wait(|| get(HIDE_CATEGORIES) == 0);
                SendMessageW(h, INSPECT, 64, 0);
                tab(Page::Keys);
                snap(12);
                click(770, HEADER + 35);
                assert_eq!(get(91), 1);
                SendMessageW(h, WM_HOTKEY, get(89) as usize, hotkey_param(MOD_ALT, VK_F));
                assert_eq!(get(91), 0, "active wake shortcut reaches the recorder");
                click(770, HEADER + 35);
                assert_eq!(get(15), 1);
                assert_eq!(get(17), 1);
                click(770, HEADER + 35);
                assert_eq!(get(18), 1);
                assert_eq!(get(17), 0);
                click(770, HEADER + keys::JUMP as i32 * KEY_ROW + 25);
                assert_eq!(get(84), 1);
                assert_eq!(get(17), 0);
                tab(Page::Commands);
                snap(13);
                let field = GetDlgItem(h, 2);
                let word = || {
                    let mut buf = [0u16; 64];
                    let n = GetWindowTextW(field, buf.as_mut_ptr(), 64);
                    String::from_utf16_lossy(&buf[..n as usize])
                };
                let originals = get(95);
                SendMessageW(h, WM_LBUTTONDOWN, 1, aim);
                assert_eq!(get(77), 0, "no crosshair outside the editor");
                SendMessageW(h, WM_LBUTTONUP, 0, aim);
                click(LEFT + 64, OPTIONS_H - 42);
                assert_eq!(get(19), 1);
                assert!(word().is_empty());
                let edit_aim = ((px(325) << 16) | px(LEFT + 206)) as isize;
                SendMessageW(h, WM_LBUTTONDOWN, 1, edit_aim);
                assert_eq!(get(77), 1);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(77) == 0);
                assert_eq!(get(19), 1);
                get(97);
                assert_eq!(word(), "notepad");
                snap(47);
                SetWindowTextW(field, w!("myapp"));
                get(97);
                assert_eq!(word(), "myapp");
                PostMessageW(field, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(19) == 0);
                click(LEFT + 64, OPTIONS_H - 42);
                get(97);
                assert_eq!(word(), "notepad");
                SetWindowTextW(field, w!("CMD"));
                PostMessageW(field, WM_KEYDOWN, VK_RETURN as usize, 1);
                wait(|| get(94) == 1);
                assert_eq!(get(95), originals);
                assert_eq!(get(19), 1);
                SetWindowTextW(field, w!("mynote"));
                PostMessageW(field, WM_KEYDOWN, VK_RETURN as usize, 1);
                wait(|| get(19) == 0);
                assert_eq!(get(95), originals + 1);
                click(777, HEADER + LIST_ROW + 36);
                assert_eq!(get(19), 1);
                let field = GetDlgItem(h, 2);
                SetWindowTextW(field, w!("terminal"));
                SendMessageW(h, WM_ACTIVATE, WA_INACTIVE as usize, 0);
                assert_ne!(IsWindowVisible(field), 0);
                snap(15);
                click(RIGHT - 54, OPTIONS_H - 42);
                assert_eq!(get(19), 0);
                tab(Page::Managers);
                assert_eq!(
                    SendMessageW(
                        h,
                        INSPECT,
                        HEADER_HIT,
                        ((px(HEADER / 2) << 16) | px(RIGHT - 16)) as isize
                    ),
                    1
                );
                snap(4);
                // Traversal reveals switches below the viewport without toggling them.
                let n = crate::providers::ADAPTERS.len();
                let rows = (0..n + 8)
                    .map(|_| get(NEXT_CONTROL))
                    .filter(|&i| i >= 0)
                    .take(n)
                    .collect::<Vec<_>>();
                assert_eq!(rows, (0..n as isize).collect::<Vec<_>>());
                assert!(get(42) > 0, "F6 reveals off-screen rows");
                SendMessageW(h, WM_MOUSEWHEEL, (2400i32 << 16) as usize, 0);
                wait(|| get(42) == 0);
                let bar = |y| ((px(y) << 16) | px(RIGHT - 4)) as isize;
                SendMessageW(h, WM_MOUSEMOVE, 0, bar(HEADER + 9));
                get(21);
                SendMessageW(h, WM_LBUTTONDOWN, 1, bar(HEADER + 9));
                SendMessageW(h, WM_MOUSEMOVE, 1, bar(HEADER + 114));
                get(21);
                SendMessageW(h, WM_LBUTTONUP, 0, bar(HEADER + 114));
                assert!(get(42) > 0, "manager scrollbar drag");
                SendMessageW(h, WM_MOUSEWHEEL, (600i32 << 16) as usize, 0);
                wait(|| get(42) == 0);
                scaled_window(h);
                assert_eq!(get(51), 1, "settings scroll repaint");
                SendMessageW(h, WM_MOUSEWHEEL, (-30i32 << 16) as usize, 0);
                assert_eq!((get(42), get(43)), (30, 30));
                SendMessageW(h, WM_MOUSEWHEEL, (30i32 << 16) as usize, 0);
                for _ in 0..3 {
                    SendMessageW(h, WM_MOUSEWHEEL, (-120i32 << 16) as usize, 0);
                }
                wait(|| get(42) == 360);
                snap(25);
                SendMessageW(h, WM_MOUSEWHEEL, (-240i32 << 16) as usize, 0);
                wait(|| get(42) == get(43) && get(42) > 360);
                snap(27);
                SendMessageW(h, WM_MOUSEWHEEL, ((get(42) - 360) << 16) as usize, 0);
                wait(|| get(42) == 360);
                click(826, HEADER + 94);
                SendMessageW(h, WM_MOUSEWHEEL, (360i32 << 16) as usize, 0);
                wait(|| get(42) == 0);
                click(826, HEADER + 30);
                click(825, HEADER + 103);
                tab(Page::Folders);
                click(RIGHT - CLOSE_SPACE - 60, HEADER / 2);
                wait(|| get(8) == 0 && get(21) == 128);
                assert_eq!(get(22), 1);
                snap(5);
                SendMessageW(h, INSPECT, 64, 1);
                snap(34);
                SendMessageW(h, INSPECT, 64, 0);
                let plan = |i| SendMessageW(h, INSPECT, 56, i);
                let key = |k: u16| {
                    PostMessageW(h, WM_KEYDOWN, k as usize, 1);
                };
                let disabled = get(58);
                click(RIGHT - 94, INDEX_TOP + 30);
                assert_eq!(
                    get(58),
                    disabled,
                    "disabled refresh does not toggle a drive"
                );
                assert_eq!(plan(0), -2);
                click(RIGHT - 174, INDEX_TOP + 30);
                assert_eq!(get(53), 1);
                assert!(!in_menu(h));
                snap(30);
                key(VK_DOWN);
                key(VK_DOWN);
                key(VK_RETURN);
                wait(|| plan(0) == -1);
                key(VK_APPS);
                wait(|| get(53) == 1);
                key(VK_DOWN);
                key(VK_RETURN);
                wait(|| plan(0) == -2);
                assert_eq!(plan(1), 510);
                assert_eq!(plan(2), 2060);
                click(RIGHT - 254, INDEX_TOP + INDEX_ROW + 30);
                assert_eq!(get(57), 1, "time focus");
                key(VK_2);
                key(VK_3);
                key(VK_4);
                key(VK_5);
                wait(|| plan(1) == 1425);
                key(VK_UP);
                wait(|| plan(1) == 1380);
                key(VK_ESCAPE);
                wait(|| get(57) == 0);
                assert_eq!(get(4), 1);
                click(RIGHT - 154, INDEX_TOP + 2 * INDEX_ROW + 30);
                assert_eq!(get(53), 1);
                snap(31);
                key(VK_DOWN);
                key(VK_RETURN);
                wait(|| plan(2) == 2001);
                click(RIGHT - 324, INDEX_TOP + 2 * INDEX_ROW + 30);
                assert_eq!(get(57), 1, "interval focus");
                assert_eq!(get(59), 1);
                key(VK_1);
                key(VK_5);
                wait(|| plan(2) == 2015);
                key(VK_RETURN);
                wait(|| get(57) == 0);
                click(RIGHT - 154, INDEX_TOP + 2 * INDEX_ROW + 30);
                assert_eq!(get(53), 1);
                key(VK_DOWN);
                key(VK_DOWN);
                key(VK_DOWN);
                key(VK_RETURN);
                wait(|| plan(2) == 12080);
                click(RIGHT - 267, INDEX_TOP + 2 * INDEX_ROW + 30);
                assert_eq!(plan(2), 10640, "step down to six days");
                assert_eq!(get(4), 1);
                assert_eq!(get(22), 1);
                tab(Page::Results);
                click(LEFT + 160, HEADER / 2);
                assert_eq!(get(FILTER_TAB), 1);
                click(RIGHT - 80, HEADER + 26);
                assert_eq!(get(53), 1);
                click(RIGHT - 80, HEADER + 26);
                assert_eq!(get(53), 0);
                click(RIGHT - 80, HEADER + 26);
                assert_eq!(get(53), 1);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(53) == 0);
                assert_eq!(get(4), 1);
                assert_eq!(get(54), 0);
                click(RIGHT - 80, HEADER + 26);
                PostMessageW(h, WM_KEYDOWN, VK_DOWN as usize, 1);
                PostMessageW(h, WM_KEYDOWN, VK_DOWN as usize, 1);
                PostMessageW(h, WM_KEYDOWN, VK_RETURN as usize, 1);
                wait(|| get(54) > 0);
                SendMessageW(h, INSPECT, 48, 0);
                let filters_before = get(55);
                let add_filter = |x, text: &str| {
                    click(x, 253);
                    assert_eq!(get(FILTER_EDIT), 1);
                    SetWindowTextW(field, wide(text).as_ptr());
                    click(RIGHT - 50, OPTIONS_H - 42);
                };
                assert_eq!(get(PATTERNS), 0);
                click(RIGHT - 53, 500);
                SetWindowTextW(field, wide(r"(?i)^report[0-9]+\.pdf$").as_ptr());
                click(RIGHT - 50, OPTIONS_H - 42);
                assert_eq!(get(PATTERNS), 1);
                add_filter(565, "*.tmp，.bak, log");
                assert_eq!(get(EXTENSIONS), 3);
                add_filter(RIGHT - 53, "副本");
                assert_eq!(get(KEYWORDS), 1);
                add_filter(RIGHT - 53, "副本");
                assert_eq!(get(17), 1);
                assert_eq!(get(FILTER_EDIT), 1);
                assert_eq!(word(), "副本");
                SetWindowTextW(field, w!("旧版"));
                assert_eq!(get(17), 0);
                click(RIGHT - 50, OPTIONS_H - 42);
                assert_eq!(get(KEYWORDS), 2);
                click(587, 175);
                click(RIGHT - 30, 175);
                assert_eq!(get(PRESETS), 3);
                click(LEFT + 50, 323);
                assert_eq!(get(FILTER_EDIT), 1);
                assert_eq!(word(), "tmp");
                SetWindowTextW(field, w!("docx"));
                PostMessageW(field, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(FILTER_EDIT) == 0);
                click(LEFT + 50, 323);
                assert_eq!(word(), "tmp");
                SetWindowTextW(field, w!("cache"));
                PostMessageW(field, WM_KEYDOWN, VK_RETURN as usize, 1);
                wait(|| get(FILTER_EDIT) == 0);
                assert_eq!(get(EXTENSIONS), 3);
                click(RIGHT - 45, 323);
                assert_eq!(get(KEYWORDS), 1);
                click(RIGHT - CLOSE_SPACE - 18, HEADER / 2);
                assert_eq!(get(FILTER_PAUSED), 1);
                SendMessageW(h, INSPECT, 64, 1);
                snap(58);
                SendMessageW(h, INSPECT, 64, 0);
                click(RIGHT - CLOSE_SPACE - 18, HEADER / 2);
                assert_eq!(get(FILTER_PAUSED), 0);
                assert_eq!(get(EXTENSIONS), 3);
                key(VK_DELETE);
                key(VK_LEFT);
                assert_eq!(get(55), filters_before);
                click(LEFT + 48, HEADER / 2);
                assert_eq!(get(FILTER_TAB), 0);
                tab(Page::Folders);
                tab(Page::Results);
                assert_eq!(get(23), 1);
                snap(28);
                SendMessageW(h, INSPECT, 64, 1);
                snap(38);
                SendMessageW(h, INSPECT, 64, 0);
                let count = get(55);
                get(21);
                let rule_at = |x, y| ((px(y) << 16) | px(x)) as isize;
                SendMessageW(h, WM_LBUTTONDOWN, 1, rule_at(680, INDEX_TOP + 64));
                SendMessageW(h, WM_MOUSEMOVE, 1, rule_at(696, INDEX_TOP + 66));
                get(21);
                assert_eq!(get(67), 1);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| get(67) == 0);
                SendMessageW(h, WM_LBUTTONUP, 0, rule_at(370, INDEX_TOP + 105));
                assert_eq!(get(85), 1, "Escape cancels the drag");
                drag(680, INDEX_TOP + 64, 370, INDEX_TOP + 105);
                assert_eq!(get(85), 0, "move into empty High group");
                PostMessageW(h, WM_KEYDOWN, VK_RIGHT as usize, 1);
                wait(|| get(85) == 1);
                PostMessageW(h, WM_KEYDOWN, VK_LEFT as usize, 1);
                wait(|| get(85) == 0);
                PostMessageW(h, WM_KEYDOWN, VK_SPACE as usize, 1);
                PostMessageW(h, WM_KEYDOWN, VK_DELETE as usize, 1);
                wait(|| get(55) == count - 1);
                click(570, OPTIONS_H - 42);
                assert_eq!(get(55), count);
                tab(Page::Folders);
                assert_eq!(get(22), 1);
                click(300, HEADER + 24);
                language_menu();
                choose(1);
                assert_eq!(get(37), 1);
                snap(17);
                tab(Page::Exceptions);
                snap(40);
                tab(Page::About);
                snap(42);
                tab(Page::Folders);
                tab(Page::Layout);
                assert_eq!(get(23), 1);
                tab(Page::Commands);
                snap(48);
                click(777, HEADER + LIST_ROW + 36);
                assert_eq!(get(19), 1);
                SendMessageW(h, INSPECT, 64, 1);
                snap(49);
                click(730, 482);
                wait(|| get(19) == 0);
                SendMessageW(h, INSPECT, 64, 0);
                tab(Page::Layout);
                snap(18);
                key(VK_DOWN);
                wait(|| get(93) == 1);
                snap(46);
                key(VK_UP);
                wait(|| get(93) == 0);
                tab(Page::Behavior);
                snap(54);
                tab(Page::Results);
                snap(44);
                SendMessageW(h, INSPECT, 64, 1);
                snap(45);
                SendMessageW(h, INSPECT, 64, 0);
                click(LEFT + 160, HEADER / 2);
                snap(60);
                SendMessageW(h, INSPECT, 64, 1);
                snap(61);
                SendMessageW(h, INSPECT, 64, 0);
                click(LEFT + 48, HEADER / 2);
                tab(Page::Managers);
                snap(19);
                SendMessageW(h, WM_MOUSEWHEEL, (-360i32 << 16) as usize, 0);
                wait(|| get(42) == 360);
                snap(26);
                tab(Page::Folders);
                assert_eq!(get(22), 1);
                language_menu();
                choose(0);
                assert_eq!(get(37), 0);
                click(440, HEADER + 24);
                assert_eq!(get(24), 1);
                snap(16);
                click(RIGHT - CLOSE_SPACE - 60, HEADER / 2);
                assert_eq!(get(17), 1);
                assert_eq!(get(23), 1);
                tab(Page::Favorites);
                click(RIGHT - CLOSE_SPACE - 29, HEADER / 2);
                snap(11);
                language_menu();
                PostMessageW(h, WM_KEYDOWN, VK_DOWN as usize, 0);
                PostMessageW(h, WM_KEYDOWN, VK_DOWN as usize, 0);
                PostMessageW(h, WM_KEYDOWN, VK_RETURN as usize, 0);
                wait(|| get(37) == 1 && get(41) == 0);
                assert_eq!(get(4), 1);
                click(RIGHT - 44, OPTIONS_H - 42);
                wait(|| get(1) == 1 && get(2) == 6 && get(8) == 0);
                assert_eq!(get(83), 1);
                assert_eq!(get(4), 1);
                assert_eq!(
                    get(86),
                    1,
                    "dialog binding must reject a competing registration"
                );
                assert_eq!(
                    get(20),
                    1,
                    "hotkey collision must not release previous binding"
                );
                language_menu();
                choose(0);
                assert_eq!(get(37), 0);
                click(RIGHT - 144, OPTIONS_H - 42);
                wait(|| get(4) == 0 && get(2) == 6);
                assert_eq!(get(37), 1);
                snap(10);
                SetWindowTextW(edit, w!("mynote"));
                wait(|| get(8) == 0 && get(16) == 1);
                snap(51);
                SetWindowTextW(edit, w!("mynote arg"));
                wait(|| get(8) == 0 && get(16) == 0);
                SetWindowTextW(edit, w!("cmd"));
                wait(|| get(8) == 0 && get(16) == 0);
                SetWindowTextW(edit, w!("terminal"));
                wait(|| get(8) == 0 && get(16) == 1);
                SetWindowTextW(edit, w!(""));
                wait(|| get(2) == 6);
                click(70, HEAD + BAR + ROW * 4 + 14);
                assert_eq!(get(14), 0, "section header should be inert");
                click(70, HEAD + BAR + ROW * 3 + 14);
                assert_eq!(get(14), 2);
                PostMessageW(edit, WM_KEYDOWN, VK_DOWN as usize, 0);
                wait(|| get(14) == 3);
                PostMessageW(edit, WM_KEYDOWN, VK_UP as usize, 0);
                wait(|| get(14) == 2);
                click(get(6) as i32 - 60, HEAD + 15);
                assert_eq!(get(4), 1);
                click(RIGHT - CLOSE_SPACE - 29, HEADER / 2);
                click(RIGHT - 44, OPTIONS_H - 42);
                wait(|| get(2) == 4);
                click(get(6) as i32 - 60, HEAD + 15);
                click(RIGHT - CLOSE_SPACE - 29, HEADER / 2);
                click(RIGHT - 44, OPTIONS_H - 42);
                wait(|| get(2) == 6);
                SendMessageW(edit, WM_SETTEXT, 0, w!("扫描") as isize);
                wait(|| get(2) == 110 && get(8) == 0);
                assert_eq!(get(15), 1);
                star();
                snap(3);
                let bar = |y| ((px(y) << 16) | px(get(6) as i32 - 4)) as isize;
                SendMessageW(h, WM_LBUTTONDOWN, 1, bar(HEAD + CATEGORY_ROW + BAR + 180));
                SendMessageW(h, WM_LBUTTONUP, 0, bar(HEAD + CATEGORY_ROW + BAR + 180));
                assert_eq!(get(3), get(0), "page below thumb");
                SendMessageW(h, WM_LBUTTONDOWN, 1, bar(HEAD + CATEGORY_ROW + BAR + 10));
                SendMessageW(h, WM_LBUTTONUP, 0, bar(HEAD + CATEGORY_ROW + BAR + 10));
                assert_eq!(get(3), 0, "page above thumb");
                SendMessageW(h, WM_LBUTTONDOWN, 1, bar(HEAD + CATEGORY_ROW + BAR + 10));
                SendMessageW(h, WM_MOUSEMOVE, 1, bar(HEAD + CATEGORY_ROW + BAR + 130));
                get(21);
                SendMessageW(h, WM_LBUTTONUP, 0, bar(HEAD + CATEGORY_ROW + BAR + 130));
                assert!(get(3) > 0, "file scrollbar drag");
                SendMessageW(h, WM_MOUSEWHEEL, (6000i32 << 16) as usize, 0);
                assert_eq!(get(3), 0);
                let tall = get(5);
                assert!(get(0) > 8);
                PostMessageW(edit, WM_KEYDOWN, VK_NEXT as usize, 0);
                wait(|| get(3) > 0);
                let drag = |x, y| ((px(y) << 16) | px(x)) as isize;
                SendMessageW(
                    h,
                    WM_LBUTTONDOWN,
                    1,
                    drag(get(6) as i32 - 6, tall as i32 - 6),
                );
                SendMessageW(h, WM_MOUSEMOVE, 1, drag(750, 394));
                SendMessageW(h, WM_LBUTTONUP, 0, drag(750, 394));
                assert!(get(5) < tall);
                let resized = get(5);
                // Four visible rows with two sections. Cancel edits after scrolling.
                SendMessageW(
                    h,
                    WM_LBUTTONDOWN,
                    1,
                    drag(get(6) as i32 - 6, resized as i32 - 6),
                );
                SendMessageW(h, WM_MOUSEMOVE, 1, drag(750, 297));
                SendMessageW(h, WM_LBUTTONUP, 0, drag(750, 297));
                SendMessageW(edit, WM_SETTEXT, 0, w!("　") as isize);
                wait(|| get(2) == 6 && get(0) == 4);
                SendMessageW(h, WM_MOUSEWHEEL, (-120i32 << 16) as usize, 0);
                assert_eq!((get(3), get(14)), (3, 2));
                PostMessageW(edit, WM_KEYDOWN, VK_NEXT as usize, 0);
                wait(|| get(3) == 4 && get(14) == 5);
                click(get(6) as i32 - 60, HEAD + 15);
                click(900, 180);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 0);
                wait(|| get(4) == 0 && get(2) == 6 && get(14) == 5);
                SendMessageW(
                    h,
                    WM_LBUTTONDOWN,
                    1,
                    drag(get(6) as i32 - 6, get(5) as i32 - 6),
                );
                SendMessageW(h, WM_MOUSEMOVE, 1, drag(750, resized as i32 - 5));
                SendMessageW(h, WM_LBUTTONUP, 0, drag(750, resized as i32 - 5));
                SendMessageW(edit, WM_SETTEXT, 0, w!("扫描") as isize);
                wait(|| get(2) == 110 && get(8) == 0);
                click(86, HEAD + CATEGORY_ROW + 12);
                wait(|| get(7) == 1 && get(8) == 0);
                SendMessageW(
                    edit,
                    WM_SETTEXT,
                    0,
                    w!("实验 ＡＮＤ (数据 ＯＲ 方案） ＮＯＴ 归档") as isize,
                );
                wait(|| get(2) == 4 && get(8) == 0);
                SendMessageW(edit, WM_SETTEXT, 0, w!("＊。ｄｏｃｘ") as isize);
                wait(|| get(2) == 2);
                SendMessageW(edit, WM_SETTEXT, 0, w!("汇总 实验 .xls") as isize);
                wait(|| get(2) == 1);
                assert_eq!(get(5), resized);
                // The first Escape goes to the active popup. A second,
                // independent key press goes to the popup.
                let end = GetWindowTextLengthW(edit);
                SendMessageW(edit, EM_SETSEL, end as usize, end as isize);
                MENU_RESULT.store(-1, Ordering::SeqCst);
                PostMessageW(edit, WM_KEYDOWN, VK_RIGHT as usize, 1);
                wait(|| in_menu(h));
                PostMessageW(edit, WM_KEYDOWN, VK_ESCAPE as usize, 1);
                wait(|| MENU_RESULT.load(Ordering::SeqCst) == 0);
                assert_ne!(IsWindowVisible(h), 0);
                for (msg, w, l) in [
                    (OPEN, 0, 0),
                    (TRAY, 0, WM_LBUTTONUP as isize),
                    (
                        WM_HOTKEY,
                        get(89) as usize,
                        hotkey_param(MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_F9),
                    ),
                ] {
                    PostMessageW(edit, WM_KEYDOWN, VK_ESCAPE as usize, 0);
                    wait(|| IsWindowVisible(h) == 0);
                    wait(|| GetWindowTextLengthW(edit) == 0 && get(2) == 6);
                    if msg == WM_HOTKEY {
                        SendMessageW(h, msg, w, hotkey_param(MOD_ALT, VK_F));
                        assert_eq!(IsWindowVisible(h), 0, "ignore old wake chord");
                    }
                    SendMessageW(h, msg, w, l);
                    wait(|| IsWindowVisible(h) != 0 && get(2) == 6 && get(1) == 1);
                }
            });
            run(path.clone());
            t.join().unwrap();
            let settings = settings::Settings::load(&path);
            assert_eq!(
                settings.keys.bindings[keys::JUMP],
                keys::Chord(MOD_CONTROL, VK_J)
            );
            assert_eq!(
                settings.keys.bindings[0],
                keys::Chord(MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_F9)
            );
            assert_eq!(
                settings.language,
                if files {
                    crate::i18n::Language::ZhCn
                } else {
                    crate::i18n::Language::En
                }
            );
            assert_eq!(
                settings.filters.list(search::filters::Field::Extension),
                ["cache", "bak", "log"]
            );
            assert_eq!(
                settings.filters.list(search::filters::Field::Keyword),
                ["副本"]
            );
            assert_eq!(
                settings.filters.list(search::filters::Field::Pattern),
                [r"(?i)^report[0-9]+\.pdf$"]
            );
            assert_eq!(settings.commands.0[1].keyword, "terminal");
            let added = settings
                .commands
                .0
                .iter()
                .find(|cmd| cmd.keyword == "mynote")
                .unwrap();
            assert_eq!(
                added.path,
                crate::launcher::system_dir().join("notepad.exe")
            );
            let m = settings.managers;
            assert!(!m.explorer && !m.arke && !m.files && m.onecommander);
            assert_eq!(
                settings::Settings::load(&path).mode,
                if files { Mode::Quick } else { Mode::Files }
            );
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(base).unwrap();
    }
}

// Run by itself in a fresh release test process. No hotkey registration, tray,
// system hook, document submission or personal paths in benchmark output.
#[test]
#[ignore = "isolated window, index and process counters"]
fn desktop_latency() {
    use std::time::Instant;
    use windows_sys::Win32::System::{ProcessStatus::*, Threading::*};
    fn counters(label: &str) -> f64 {
        let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
        let mut t = [FILETIME::default(); 4];
        let ticks = |v: FILETIME| {
            ((u64::from(v.dwHighDateTime) << 32) + u64::from(v.dwLowDateTime)) as f64 / 10000.
        };
        // Pseudo handle for our process. All out buffers live through each call.
        unsafe {
            let p = GetCurrentProcess();
            assert_ne!(
                GetProcessMemoryInfo(p, (&raw mut m).cast(), size_of_val(&m) as u32),
                0
            );
            assert_ne!(
                GetProcessTimes(p, &mut t[0], &mut t[1], &mut t[2], &mut t[3]),
                0
            );
        }
        println!(
            "{label} private_ws={:.2} private={:.2} working={:.2} MiB",
            m.PrivateWorkingSetSize as f64 / 1048576.,
            m.PrivateUsage as f64 / 1048576.,
            m.WorkingSetSize as f64 / 1048576.
        );
        ticks(t[2]) + ticks(t[3])
    }
    let corpus = match std::env::var("POPIK_BENCH_INDEX").as_deref() {
        Ok("default" | "snapshot") => usize::MAX,
        Ok("empty") => 0,
        Ok("10k") => 10000,
        Ok("300k") => 300_000,
        Ok("500k") => 500_000,
        Ok("1m") => 1_000_000,
        _ => 120_000,
    };
    search::BENCH.set(Some(corpus));
    // Same isolated-desktop lifetime as search_window. Only our HWND is driven.
    unsafe {
        let desk = CreateDesktopW(
            wide(&format!("PopikTiming{}", std::process::id())).as_ptr(),
            null_mut(),
            null_mut(),
            0,
            0x1ff,
            null_mut(),
        );
        assert!(!desk.is_null() && SetThreadDesktop(desk) != 0);
        let id = desk as usize;
        let tmp = std::env::temp_dir().join(format!("PopikTiming-{}.json", std::process::id()));
        settings::Settings::default().save(&tmp).unwrap();
        let start = Instant::now();
        let worker = thread::spawn(move || {
            assert_ne!(SetThreadDesktop(id as HDESK), 0);
            let mut h = null_mut();
            wait(|| {
                h = FindWindowW(w!("Popik.Popup.v1"), null_mut());
                !h.is_null() && IsWindowVisible(h) != 0
            });
            let _close = Closer(h);
            let get = |i| SendMessageW(h, INSPECT, i, 0);
            while get(8) != 0 {
                assert!(start.elapsed().as_secs() < if corpus == usize::MAX { 1800 } else { 90 });
                thread::sleep(Duration::from_millis(5));
            }
            let count = get(21);
            println!(
                "indexed={count} start_to_ready_ms={:.1}",
                start.elapsed().as_secs_f64() * 1000.
            );
            if corpus != usize::MAX {
                assert_eq!(count, corpus as isize);
            } else if std::env::var("POPIK_BENCH_INDEX").as_deref() == Ok("snapshot") {
                assert!(
                    count > 0,
                    "expected a nonempty snapshot matching default roots"
                );
            }
            counters("ready");
            let edit = GetDlgItem(h, 1);
            let toggle = || {
                SendMessageW(h, WM_HOTKEY, 1, hotkey_param(MOD_ALT, VK_F));
            };
            let mut samples = [vec![], vec![], vec![]];
            for pass in 0..32 {
                toggle();
                assert_eq!(IsWindowVisible(h), 0);
                let t = Instant::now();
                toggle();
                get(21);
                if pass >= 2 {
                    samples[0].push(t.elapsed().as_micros());
                }
                for (i, term) in if corpus == usize::MAX {
                    ["pdf", "doc"]
                } else {
                    ["sysj", "report 010"]
                }
                .iter()
                .enumerate()
                {
                    let word = wide(term);
                    let t = Instant::now();
                    SetWindowTextW(edit, word.as_ptr());
                    while get(8) != 0 {
                        assert!(t.elapsed().as_secs() < 5);
                        thread::yield_now();
                    }
                    get(21);
                    if pass >= 2 {
                        samples[1 + i].push(t.elapsed().as_micros());
                    }
                    if corpus == 1_000_000 {
                        assert_eq!(get(2), [100_000, 2691][i]);
                    }
                    if pass == 31 {
                        println!("term={term}, hits={}", get(2));
                        counters(term);
                    }
                }
            }
            for (i, mut times) in samples.into_iter().enumerate() {
                times.sort_unstable();
                println!("stage={i} median={} P95={} us", times[14], times[28]);
            }
            if corpus == 1_000_000 && std::env::var_os("POPIK_BENCH_REFRESH").is_some() {
                assert_eq!(get(40), 0);
                SendMessageW(h, PREFS, 0, 0);
                let click = |x, y| {
                    SendMessageW(h, WM_LBUTTONDOWN, 1, ((px(y) << 16) | px(x)) as isize);
                    SendMessageW(h, WM_LBUTTONUP, 0, ((px(y) << 16) | px(x)) as isize);
                };
                click(65, Page::Folders.y() + 18);
                assert_eq!(get(40), 0);
                click(RIGHT - CLOSE_SPACE - 60, HEADER / 2);
                assert_eq!(get(39), 1);
                click(RIGHT - 144, OPTIONS_H - 42);
                SetWindowTextW(edit, w!("cmd"));
                assert_eq!(get(2), 0);
                SetWindowTextW(edit, w!("sysj"));
                assert_eq!(get(39), 1);
                assert_eq!(get(2), 0);
                assert_eq!(SendMessageW(h, INSPECT, 9, 22), 1);
                SetWindowTextW(edit, w!("report 010"));
                wait(|| get(8) == 0 && get(2) == 2691);
            }
            counters("visible");
            if corpus == 1_000_000 {
                assert_eq!(get(52), 1);
                counters("scrolled");
            }
            if corpus == usize::MAX {
                SetWindowTextW(edit, w!("e"));
                wait(|| get(8) == 0);
                println!("common hits={}", get(2));
                counters("common");
            }
            toggle();
            thread::sleep(Duration::from_secs(1));
            let before = counters("hidden");
            let idle = std::env::var("POPIK_BENCH_IDLE_SECS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(10);
            thread::sleep(Duration::from_secs(idle));
            let used = counters("idle") - before;
            println!("{idle}s idle CPU={used:.2} ms");
            if matches!(corpus, usize::MAX | 1_000_000) {
                let t = Instant::now();
                toggle();
                get(21);
                let wake = t.elapsed();
                let term = if corpus == usize::MAX {
                    w!("pdf")
                } else {
                    w!("sysj")
                };
                SetWindowTextW(edit, term);
                while get(8) != 0 {
                    assert!(t.elapsed().as_secs() < 5);
                    thread::yield_now();
                }
                get(21);
                if corpus == 1_000_000 {
                    assert_eq!(get(2), 100_000);
                }
                println!(
                    "wake={wake:?} wake_to_results={:?} hits={}",
                    t.elapsed(),
                    get(2)
                );
            }
        });
        run(tmp.clone());
        worker.join().unwrap();
        if let Ok(meta) = std::fs::metadata(search::bench_file()) {
            println!("disk cache {} bytes", meta.len());
            std::fs::remove_file(search::bench_file()).unwrap();
        }
        std::fs::remove_file(tmp).unwrap();
    }
}
// Time the complete wheel message through synchronous WM_PAINT, on the popup thread.
unsafe fn scroll_sample(h: HWND) -> bool {
    UpdateWindow(h);
    let region = CreateRectRgn(0, 0, 0, 0);
    if region.is_null() {
        return false;
    }
    let mut frames = Vec::with_capacity(120);
    let (mut unchanged, mut header) = (0, 0);
    for tick in 0..120 {
        let from = ui(|u| u.offset);
        let delta = if tick < 60 { -120i32 } else { 120 };
        let start = std::time::Instant::now();
        SendMessageW(h, WM_MOUSEWHEEL, (delta << 16) as usize, 0);
        GetUpdateRgn(h, region, 0);
        header += (PtInRegion(region, px(30), px(32)) != 0) as usize;
        UpdateWindow(h);
        GdiFlush();
        frames.push(start.elapsed().as_micros());
        unchanged += (ui(|u| u.offset) == from) as usize;
    }
    DeleteObject(region);
    frames.sort_unstable();
    println!(
        "wheel frames=120 median={} p95={} max={} over16ms={} header={} unchanged={} us",
        frames[59],
        frames[113],
        frames[119],
        frames.iter().filter(|&&t| t > 16667).count(),
        header,
        unchanged
    );
    unchanged == 0 && ui(|u| u.offset == 0)
}
