use super::class;
use std::{path::Path, ptr::null_mut, thread::sleep, time::Duration};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
};

pub(crate) fn children(hwnd: HWND) -> Vec<HWND> {
    unsafe extern "system" fn visit(child: HWND, p: LPARAM) -> i32 {
        unsafe { (&mut *(p as *mut Vec<HWND>)).push(child) };
        1
    }
    let mut list = Vec::new();
    unsafe {
        EnumChildWindows(hwnd, Some(visit), (&raw mut list) as isize);
    }
    list
}
fn focus(hwnd: HWND) -> HWND {
    unsafe {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let tid = GetWindowThreadProcessId(hwnd, null_mut());
        if tid != 0 && GetGUIThreadInfo(tid, &mut info) != 0 && info.hwndActive == hwnd {
            info.hwndFocus
        } else {
            null_mut()
        }
    }
}

pub(super) fn address(dialog: HWND) -> Option<HWND> {
    if class(dialog) != "#32770" {
        return None;
    }
    let mut view = false;
    let mut band = None;
    for h in children(dialog) {
        if unsafe { IsWindowVisible(h) } == 0 {
            continue;
        }
        match class(h).as_str() {
            "SHELLDLL_DefView" => view = true,
            "Address Band Root" => band = Some(h),
            _ => {}
        }
    }
    if view { band } else { None }
}

#[cfg(test)]
thread_local! {
    static TEXT_WRITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn send(h: HWND, msg: u32, w: usize, l: isize) -> Option<usize> {
    #[cfg(test)]
    if msg == WM_SETTEXT {
        TEXT_WRITES.set(TEXT_WRITES.get() + 1);
    }
    let mut r = 0;
    (unsafe { SendMessageTimeoutW(h, msg, w, l, SMTO_ABORTIFHUNG | SMTO_BLOCK, 200, &mut r) } != 0)
        .then_some(r)
}

// The shell leaves keyboard focus on the address toolbar after Enter.
// That control consumes Escape, preventing the dialog from cancelling.
// Return focus only if our address edit has just turned back into a toolbar.
fn restore_focus(dialog: HWND, band: HWND, edit: HWND, previous: HWND, current: impl Fn() -> bool) {
    unsafe {
        // The shell can keep its temporary address edit focused for longer
        // than a frame, especially when the destination is slow to populate.
        for _ in 0..60 {
            sleep(Duration::from_millis(5));
            if !current() || IsChild(dialog, band) == 0 {
                return;
            }
            let focused = focus(dialog);
            if focused == edit || focused.is_null() {
                continue;
            }
            if IsChild(band, focused) == 0 || class(focused) != "ToolbarWindow32" {
                return;
            }
            let usable = |c| {
                c != band
                    && IsChild(dialog, c) != 0
                    && IsChild(band, c) == 0
                    && IsWindowVisible(c) != 0
                    && IsWindowEnabled(c) != 0
            };
            let target = if usable(previous) {
                previous
            } else if let Some(name) = children(dialog).into_iter().find(|&c| {
                GetDlgCtrlID(c) == 1148
                    && class(c) == "Edit"
                    && class(GetParent(c)) == "ComboBox"
                    && usable(c)
            }) {
                name
            } else {
                return;
            };
            if current()
                && IsChild(dialog, band) != 0
                && IsChild(band, focused) != 0
                && focus(dialog) == focused
                && usable(target)
            {
                PostMessageW(dialog, WM_NEXTDLGCTL, target as usize, 1);
            }
            return;
        }
    }
}

// Never send system-wide keystrokes or change the file-name text.
pub(super) fn navigate(dialog: HWND, band: HWND, path: &Path, current: impl Fn() -> bool) -> bool {
    path.is_absolute() && current() && path.is_dir() && navigate_folder(dialog, band, path, current)
}

// The automatic reader checks directory existence on its bounded worker.
pub(super) fn navigate_folder(
    dialog: HWND,
    band: HWND,
    path: &Path,
    current: impl Fn() -> bool,
) -> bool {
    use std::os::windows::ffi::OsStrExt;
    if !path.is_absolute() || !current() {
        return false;
    }
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        if IsChild(dialog, band) == 0 || class(band) != "Address Band Root" {
            return false;
        }
        let previous = focus(dialog);
        if IsChild(band, previous) != 0 && class(previous) == "Edit" {
            // The user is already editing an address. Do not replace their input.
            return false;
        }
        if !current() || PostMessageW(dialog, WM_SYSCHAR, b'd' as usize, 0x20000001) == 0 {
            return false;
        }
        for attempt in 0..17 {
            sleep(Duration::from_millis(if attempt == 0 { 5 } else { 20 }));
            if !current() {
                return false;
            }
            let edit = focus(dialog);
            if edit.is_null() || IsChild(band, edit) == 0 || class(edit) != "Edit" {
                // During activation the shell may ignore the first address
                // shortcut. Retry only before writing any text, with unchanged focus.
                if attempt == 7
                    && !edit.is_null()
                    && edit == previous
                    && IsChild(dialog, band) != 0
                    && current()
                {
                    PostMessageW(dialog, WM_SYSCHAR, b'd' as usize, 0x20000001);
                }
                continue;
            }
            if !current()
                || focus(dialog) != edit
                || IsChild(band, edit) == 0
                || send(edit, WM_SETTEXT, 0, wide.as_ptr() as isize) != Some(1)
            {
                return false;
            }
            let mut check = vec![0u16; wide.len() + 1];
            if send(edit, WM_GETTEXT, check.len(), check.as_mut_ptr() as isize)
                != Some(wide.len() - 1)
                || !check.starts_with(&wide)
                || !current()
                || focus(dialog) != edit
                || IsChild(band, edit) == 0
            {
                return false;
            }
            if PostMessageW(edit, WM_KEYDOWN, 13, 0x001c0001) == 0 {
                return false;
            }
            restore_focus(dialog, band, edit, previous, current);
            return true;
        }
    }
    false
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use windows::Win32::{System::Com::*, UI::Shell::*};
    use windows_sys::Win32::System::StationsAndDesktops::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    use windows_sys::core::w;

    #[test]
    #[ignore = "uses a real Windows picker on an isolated desktop"]
    fn native_picker() {
        exercise_picker(std::env::current_dir().unwrap().join("src"), vec![], None);
    }

    #[test]
    #[ignore = "requires POPIK_MANAGER and POPIK_FOLDER in an open file manager"]
    fn manager_to_pickers() {
        use crate::providers::{ADAPTERS, Managers};
        let name = std::env::var("POPIK_MANAGER").unwrap();
        let target = std::path::PathBuf::from(std::env::var_os("POPIK_FOLDER").unwrap());
        assert!(target.is_absolute() && target.is_dir());
        let index = ADAPTERS
            .iter()
            .position(|a| a.name.eq_ignore_ascii_case(&name))
            .expect("unknown manager");
        let mut managers = Managers::disabled();
        managers.toggle(index);
        // Query only this manager and never print the user's folder names.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let mut current = unsafe { GetTopWindow(null_mut()) };
        let mut found = None;
        for _ in 0..2048 {
            if current.is_null() {
                break;
            }
            let class = super::super::class(current);
            if unsafe { IsWindowVisible(current) } != 0
                && managers.identify(&class, current) == Some(index)
                && managers.resolve(&class, current).as_deref() == Some(target.as_path())
            {
                assert!(Managers::disabled().resolve(&class, current).is_none());
                found = Some(current as usize);
                break;
            }
            current = unsafe { GetWindow(current, GW_HWNDNEXT) };
        }
        let id = found.expect("No matching active folder in the chosen manager");
        run_sources(target, vec![(id, managers)]);
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    #[ignore = "reads Arke's current folder and navigates two isolated Windows pickers"]
    fn arke_to_pickers() {
        use crate::providers::Managers;
        // Look up the real source before switching the test thread to an isolated desktop.
        let h = unsafe { FindWindowW(w!("ArkeWindow"), null_mut()) };
        assert!(!h.is_null(), "requires a real Arke folder");
        let mut m = Managers {
            explorer: false,
            ..Default::default()
        };
        let (window, name) = super::super::source(h as usize, &m).unwrap();
        assert_eq!(h, window);
        m.arke = false;
        assert!(m.resolve(&name, window).is_none());
        m.arke = true;
        let started = std::time::Instant::now();
        let target = m
            .resolve(&name, window)
            .expect("expected an Arke filesystem location");
        println!("Arke adapter {:?}", started.elapsed());
        assert!(target.is_dir());
        let window_id = window as usize;
        run_sources(target, vec![(window_id, m)]);
    }

    #[test]
    #[ignore = "requires a dedicated Arke window with tabs at src and assets"]
    fn arke_tab_switch() {
        use crate::providers::Managers;
        let id = std::env::var("POPIK_TEST_ARKE_HWND")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let h = id as HWND;
        let mut m = Managers::disabled();
        assert!(super::super::opened(&m).is_empty());
        m.arke = true;
        let target = m.resolve(&class(h), h).expect("Arke not available");
        let root = std::env::current_dir().unwrap();
        let rows = super::super::opened(&m);
        assert!(
            [root.join("src"), root.join("assets")].iter().all(|p| rows
                .iter()
                .filter(|(_, path)| path == p)
                .count()
                == 1)
        );
        println!(
            "folder menu includes both test folders, {} distinct paths",
            rows.len()
        );
        run_sources(target.clone(), vec![(id, m), (id, m)]);
        assert!(m.resolve(&class(h), h) == Some(target));
    }

    #[test]
    #[ignore = "requires real Arke and Explorer windows at two distinct filesystem locations"]
    fn both_managers_to_pickers() {
        use crate::providers::Managers;
        // Resolve both actual HWNDs on the main desktop before opening a test desktop.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let arke = unsafe { FindWindowW(w!("ArkeWindow"), null_mut()) };
        let explorer = unsafe { FindWindowW(w!("CabinetWClass"), null_mut()) };
        assert!(!arke.is_null() && !explorer.is_null());
        let mut m = Managers {
            explorer: false,
            ..Default::default()
        };
        assert!(m.resolve("CabinetWClass", explorer).is_none());
        let a = m.resolve("ArkeWindow", arke).unwrap();
        m.explorer = true;
        let b = m.resolve("CabinetWClass", explorer).unwrap();
        assert!(a.is_dir() && b.is_dir() && a != b);
        for (var, path) in [("POPIK_TEST_ARKE", &a), ("POPIK_TEST_EXPLORER", &b)] {
            if let Some(actual) = std::env::var_os(var) {
                assert!(path == Path::new(&actual), "wrong source: {var}");
            }
        }
        run_sources(a, vec![(arke as usize, m), (explorer as usize, m)]);
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    #[ignore = "switch away from each POPIK_MANAGER pane in POPIK_PANES order"]
    fn live_panes() {
        use crate::providers::{ADAPTERS, Managers};
        let targets: Vec<_> =
            std::env::split_paths(&std::env::var_os("POPIK_PANES").unwrap()).collect();
        assert!(!targets.is_empty());
        let mut done = 0;
        let mut m = Managers::disabled();
        let index = ADAPTERS
            .iter()
            .position(|a| a.name == std::env::var("POPIK_MANAGER").unwrap())
            .unwrap();
        m.toggle(index);
        let start = std::time::Instant::now();
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let mut last = null_mut();
            let mut old = null_mut();
            while start.elapsed() < Duration::from_secs(145) && done < targets.len() {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let h = GetForegroundWindow();
                if h != last {
                    let previous = last;
                    last = h;
                    super::super::watch_pane(h, &m);
                    if m.identify(&class(h), h) == Some(index) {
                        old = h;
                        println!("manager active");
                    } else if !old.is_null() && old == previous {
                        sleep(Duration::from_millis(110));
                        let p = m
                            .resolve(&class(old), old)
                            .expect("inactive pane unavailable");
                        assert!(p == targets[done], "unexpected folder at pane {}", done + 1);
                        run_sources(p, vec![(old as usize, m)]);
                        done += 1;
                        println!("verified pane {done}");
                    }
                }
                sleep(Duration::from_millis(15));
            }
            super::super::stop_pane_hook();
            CoUninitialize();
        }
        assert_eq!(done, targets.len());
    }
    type Sources = Vec<(usize, crate::providers::Managers)>;
    type ReadRequest = (
        usize,
        bool,
        std::sync::mpsc::Sender<Option<std::path::PathBuf>>,
    );

    fn run_sources(target: std::path::PathBuf, sources: Sources) {
        // WM_COPYDATA replies must be received on Arke's desktop. Keep COM and
        // the receiver here, while the picker stays on the isolated desktop.
        let (tx, rx) = std::sync::mpsc::channel::<ReadRequest>();
        let allowed = sources.clone();
        let test = std::thread::spawn(move || exercise_picker(target, sources, Some(tx)));
        for (id, switch, reply) in rx {
            let folder = allowed
                .iter()
                .find(|(hwnd, _)| *hwnd == id)
                .and_then(|(_, m)| {
                    let (window, name) = super::super::source(id, m)?;
                    if window as usize != id {
                        return None;
                    }
                    if switch && name == "ArkeWindow" && m.arke {
                        return crate::providers::switch_test_tab(window);
                    }
                    m.resolve(&name, window)
                });
            let _ = reply.send(folder);
        }
        test.join().unwrap();
    }

    pub(crate) fn check_picker(h: HWND, target: &Path) -> bool {
        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_millis(1400) {
            sleep(Duration::from_millis(4));
            let mut found = false;
            let mut kept = false;
            for c in children(h) {
                let kind = class(c);
                if !matches!(kind.as_str(), "Edit" | "ToolbarWindow32") {
                    continue;
                }
                let mut b = [0u16; 1024];
                let len = send(c, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize)
                    .unwrap_or(0)
                    .min(b.len());
                let v = String::from_utf16_lossy(&b[..len]);
                found |= kind == "ToolbarWindow32"
                    && v.get(v.len().saturating_sub(target.to_string_lossy().len())..)
                        .is_some_and(|end| end.eq_ignore_ascii_case(&target.to_string_lossy()));
                kept |= kind == "Edit" && v == "保留文件名.txt";
            }
            if found && kept {
                return true;
            }
        }
        false
    }

    fn exercise_picker(
        target: std::path::PathBuf,
        sources: Sources,
        reader: Option<std::sync::mpsc::Sender<ReadRequest>>,
    ) {
        unsafe {
            let desktop = CreateDesktopW(
                w!("PopikSandbox"),
                null_mut(),
                null_mut(),
                0,
                0x1ff,
                null_mut(),
            );
            assert!(!desktop.is_null() && SetThreadDesktop(desktop) != 0);
            let d = desktop as usize;
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            for clsid in [FileOpenDialog, FileSaveDialog] {
                let picker: IFileDialog =
                    CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER).unwrap();
                picker
                    .SetFileName(windows::core::w!("保留文件名.txt"))
                    .unwrap();
                picker
                    .SetOptions(
                        picker.GetOptions().unwrap() | FOS_DONTADDTORECENT | FOS_NOCHANGEDIR,
                    )
                    .unwrap();
                let mut initial_path = std::env::current_dir().unwrap();
                if initial_path == target {
                    initial_path.push("src");
                }
                let target = target.clone();
                let reader = reader.clone();
                let mut sources = sources.clone();
                if clsid == FileSaveDialog {
                    sources.reverse();
                }
                let initial: IShellItem = SHCreateItemFromParsingName(
                    &windows::core::HSTRING::from(initial_path.as_os_str()),
                    None,
                )
                .unwrap();
                picker.SetFolder(&initial).unwrap();
                picker
                    .SetTitle(windows::core::w!("Popik test picker"))
                    .unwrap();
                let test_escape = sources.is_empty();
                let t = std::thread::spawn(move || {
                    assert_ne!(SetThreadDesktop(d as HDESK), 0);
                    let mut h = null_mut();
                    for _ in 0..80 {
                        sleep(Duration::from_millis(50));
                        h = FindWindowW(w!("#32770"), w!("Popik test picker"));
                        if !h.is_null() && address(h).is_some() {
                            break;
                        }
                    }
                    if h.is_null() {
                        return false;
                    }
                    sleep(Duration::from_millis(300));
                    if let Some(band) = address(h) {
                        assert!(!navigate(h, band, &target, || false));
                    }
                    let picker_info =
                        super::super::picker::Picker::detect(h).expect("standard picker");
                    if picker_info.can_open() != (clsid == FileOpenDialog) {
                        PostMessageW(h, WM_CLOSE, 0, 0);
                        return false;
                    }
                    assert!(!picker_info.apply(&target, true, || false));
                    if clsid == FileSaveDialog {
                        assert!(!picker_info.apply(
                            &std::env::current_exe().unwrap(),
                            true,
                            || true
                        ));
                    }
                    let sent = if sources.is_empty() {
                        // Use a real HWND with a synthetic file manager title. Dispatch the
                        // foreground sequence explicitly because this desktop is isolated.
                        let managers = crate::providers::Managers::default();
                        let name = w!("Explorer++");
                        let instance =
                            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null_mut());
                        let wc = WNDCLASSW {
                            hInstance: instance,
                            lpszClassName: name,
                            lpfnWndProc: Some(DefWindowProcW),
                            ..Default::default()
                        };
                        RegisterClassW(&wc);
                        let title: Vec<_> = format!("{} - Explorer++", target.display())
                            .encode_utf16()
                            .chain([0])
                            .collect();
                        let manager = CreateWindowExW(
                            0,
                            name,
                            title.as_ptr(),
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
                        let mut visits = super::super::Visits::default();
                        visits.dispatch(manager, &managers, || true);
                        // The dialog stays foreground throughout a slow source read.
                        // A completed manual change must win even without a focus event.
                        let manual = initial_path.join("assets");
                        let mut changed = false;
                        let stale = visits.dispatch_resolved(
                            h,
                            &managers,
                            || true,
                            |_, _| {
                                changed = picker_info.apply(&manual, false, || true)
                                    && check_picker(h, &manual);
                                TEXT_WRITES.set(0);
                                Some(target.clone())
                            },
                        );
                        if !changed || stale || TEXT_WRITES.get() != 0 || !check_picker(h, &manual)
                        {
                            eprintln!("manual change={changed}, obsolete navigation sent={stale}");
                            PostMessageW(h, WM_CLOSE, 0, 0);
                            return false;
                        }
                        if !picker_info.apply(&initial_path, false, || true)
                            || !check_picker(h, &initial_path)
                        {
                            PostMessageW(h, WM_CLOSE, 0, 0);
                            return false;
                        }
                        let mut policy = crate::settings::Settings::default();
                        policy
                            .jump_exceptions
                            .push(std::env::current_exe().unwrap());
                        let blocked = !super::super::allows_jump(h, &policy)
                            && !visits
                                .dispatch(h, &managers, || super::super::allows_jump(h, &policy))
                            && picker_info.folder().as_ref() == Some(&initial_path);
                        policy.jump_exceptions.clear();
                        let sent = blocked
                            && visits
                                .dispatch(h, &managers, || super::super::allows_jump(h, &policy));
                        let repeated = visits.dispatch(h, &managers, || true);
                        // Same HWND, different active tab, no intervening foreground event.
                        let first_verified = check_picker(h, &target);
                        let mut switch = |dir: &std::path::Path| {
                            let title: Vec<_> = format!("{} - Explorer++", dir.display())
                                .encode_utf16()
                                .chain([0])
                                .collect();
                            SetWindowTextW(manager, title.as_ptr());
                            visits.dispatch(h, &managers, || true)
                                && check_picker(h, dir)
                                && !visits.dispatch(h, &managers, || true)
                        };
                        let switched = first_verified && switch(&initial_path) && switch(&target);
                        // A different manager briefly becomes active. A disabled
                        // source must never redirect to the previous window.
                        let other_name = w!("ThunderRT6FormDC");
                        RegisterClassW(&WNDCLASSW {
                            hInstance: instance,
                            lpszClassName: other_name,
                            lpfnWndProc: Some(DefWindowProcW),
                            ..Default::default()
                        });
                        let other_title: Vec<_> = format!("{} - XYplorer", initial_path.display())
                            .encode_utf16()
                            .chain([0])
                            .collect();
                        let other = CreateWindowExW(
                            0,
                            other_name,
                            other_title.as_ptr(),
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
                        let mut disabled = managers;
                        disabled.xyplorer = false;
                        visits.dispatch(other, &disabled, || true);
                        let skipped =
                            !visits.dispatch(h, &disabled, || true) && check_picker(h, &target);
                        visits.dispatch(other, &managers, || true);
                        let active = std::cell::Cell::new(true);
                        TEXT_WRITES.set(0);
                        let late = visits.dispatch_resolved(
                            h,
                            &managers,
                            || active.get(),
                            |id, _| {
                                active.set(id != other as usize);
                                Some(initial_path.clone())
                            },
                        );
                        let canceled = !active.get()
                            && !late
                            && TEXT_WRITES.get() == 0
                            && check_picker(h, &target);
                        let cross = visits.dispatch(h, &managers, || true)
                            && check_picker(h, &initial_path);
                        visits.dispatch(manager, &managers, || true);
                        visits.dispatch(other, &managers, || true);
                        visits.dispatch(manager, &managers, || true);
                        let last =
                            visits.dispatch(h, &managers, || true) && check_picker(h, &target);
                        DestroyWindow(other);
                        DestroyWindow(manager);
                        sent && !repeated && switched && skipped && canceled && cross && last
                    } else {
                        let mut visits = super::super::Visits::default();
                        let request = |id, switch| {
                            let (tx, rx) = std::sync::mpsc::channel();
                            reader.as_ref()?.send((id, switch, tx)).ok()?;
                            rx.recv_timeout(Duration::from_secs(2)).ok()?
                        };
                        let read = |id| request(id, false);
                        sources.iter().enumerate().all(|(n, (id, m))| {
                            let manager = *id as HWND;
                            let name = class(manager);
                            // Repeated Arke HWNDs exercise a real tab change without
                            // fabricating another foreground event between reads.
                            let switch = n > 0 && sources[n - 1].0 == *id && name == "ArkeWindow";
                            if !switch {
                                visits.dispatch(manager, m, || true);
                            }
                            let Some(expected) = request(*id, switch) else {
                                return false;
                            };
                            if std::env::var_os("POPIK_BENCH_JUMP").is_some() {
                                let mut samples = [Vec::new(), Vec::new(), Vec::new()];
                                for pass in 0..32 {
                                    // Let the previous shell view finish focus changes between trials.
                                    sleep(Duration::from_millis(120));
                                    if pass > 0 {
                                        let Some(band) = address(h) else {
                                            return false;
                                        };
                                        if !navigate(h, band, &initial_path, || true)
                                            || !check_picker(h, &initial_path)
                                        {
                                            eprintln!("reset failed at {pass}");
                                            return false;
                                        }
                                        sleep(Duration::from_millis(120));
                                    }
                                    visits.dispatch(manager, m, || true);
                                    let mut lookup = 0;
                                    let clock = std::time::Instant::now();
                                    let sent = visits.dispatch_using(
                                        h,
                                        m,
                                        || true,
                                        |id| {
                                            let timer = std::time::Instant::now();
                                            let result = read(id);
                                            lookup = timer.elapsed().as_micros();
                                            result
                                        },
                                    );
                                    let posted = clock.elapsed().as_micros();
                                    if !sent || !check_picker(h, &expected) {
                                        eprintln!("dispatch failed at {pass}: sent={sent}");
                                        return false;
                                    }
                                    let total = clock.elapsed().as_micros();
                                    if pass >= 2 {
                                        for (times, elapsed) in
                                            samples.iter_mut().zip([lookup, posted, total])
                                        {
                                            times.push(elapsed);
                                        }
                                    }
                                }
                                for (mut times, stage) in
                                    samples.into_iter().zip(["lookup", "post", "verified"])
                                {
                                    times.sort_unstable();
                                    println!(
                                        "{} {name} {stage} median={} P95={} us",
                                        if clsid == FileSaveDialog {
                                            "save"
                                        } else {
                                            "open"
                                        },
                                        times[14],
                                        times[28]
                                    );
                                }
                                return !visits.dispatch_using(h, m, || true, read);
                            }
                            let sent = visits.dispatch_using(h, m, || true, read);
                            let repeated = visits.dispatch_using(h, m, || true, read);
                            let verified = check_picker(h, &expected);
                            let kind = if clsid == FileSaveDialog {
                                "save"
                            } else {
                                "open"
                            };
                            println!(
                                "{kind} {name} sent={sent} repeated={repeated} verified={verified}"
                            );
                            sent && !repeated && verified
                        })
                    };
                    let checked = sent && (!sources.is_empty() || check_picker(h, &target));
                    if checked && test_escape {
                        // Deliver exactly one Escape to the host's focused child.
                        // A stuck dialog is closed below for cleanup only.
                        sleep(Duration::from_millis(60));
                        let control = focus(h);
                        if IsChild(h, control) != 0 {
                            PostMessageW(control, WM_KEYDOWN, VK_ESCAPE as usize, 0x00010001);
                            PostMessageW(
                                control,
                                WM_KEYUP,
                                VK_ESCAPE as usize,
                                0xc0010001u32 as isize,
                            );
                            for _ in 0..60 {
                                if IsWindowVisible(h) == 0 {
                                    return true;
                                }
                                sleep(Duration::from_millis(10));
                            }
                        }
                        eprintln!(
                            "Esc did not cancel the picker, focus was {}",
                            class(control)
                        );
                    }
                    PostMessageW(h, WM_CLOSE, 0, 0);
                    checked && !test_escape
                });
                let result = picker.Show(None);
                assert!(t.join().unwrap());
                if test_escape {
                    assert_eq!(
                        result.unwrap_err().code(),
                        windows::core::HRESULT::from_win32(ERROR_CANCELLED)
                    );
                }
            }
            CoUninitialize();
        }
    }
}
