//! Explicit clipboard operations use standard Windows file-drop data.
//! Shell operations handle progress, name conflicts and undo.
use super::*;
use std::path::PathBuf;
use std::{os::windows::ffi::OsStrExt, path::Path};
use windows::{
    Win32::{
        Foundation::HWND as Owner,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::{
            FOF_ALLOWUNDO, FOF_WANTNUKEWARNING, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE,
            FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName,
        },
    },
    core::{PCWSTR, Result},
};
use windows_sys::Win32::System::{
    DataExchange::*,
    Memory::*,
    Ole::{CF_HDROP, CF_UNICODETEXT},
};
pub const CUT: i32 = 4;
pub const COPY: i32 = 5;
pub const PASTE: i32 = 6;
pub const RENAME: i32 = 7;
pub const PATH: i32 = 8;
pub const DELETE: i32 = 9;
pub const PROPERTIES: i32 = 10;

fn encoded(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

// DROPFILES is a 20-byte header: offset, POINT, nonclient, UTF-16 flag.
// File lists end with an extra NUL. DragQueryFileW handles incoming lists.
fn payload(path: &Path, files: bool) -> Vec<u16> {
    let mut text = Vec::new();
    if files {
        text.extend([20, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
    }
    text.extend(encoded(path));
    if files {
        text.push(0)
    }
    text
}

unsafe fn allocate(words: &[u16]) -> HGLOBAL {
    let mem = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(words));
    if mem.is_null() {
        return mem;
    }
    let dest = GlobalLock(mem);
    if dest.is_null() {
        GlobalFree(mem);
        return null_mut();
    }
    std::ptr::copy_nonoverlapping(words.as_ptr(), dest.cast(), words.len());
    GlobalUnlock(mem);
    mem
}

pub(super) const PROJECT_URL: &str = env!("CARGO_PKG_REPOSITORY");

pub(super) const GUIDE_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/MANUAL.md");

pub(super) unsafe fn open_project(h: HWND, address: &'static str) {
    // The shell receives only the compiled HTTPS URL. No search or profile data.
    let url = wide(address);
    let result = ShellExecuteW(
        h,
        w!("open"),
        url.as_ptr(),
        null_mut(),
        null_mut(),
        SW_SHOWNORMAL,
    );
    if result as isize <= 32 {
        prompt::error(h, crate::i18n::Msg::BrowserError);
    }
}

pub(super) unsafe fn copy_project(h: HWND) {
    // PATH uses the text format only. No shell actions or URL activation.
    if write_clip(h, Path::new(PROJECT_URL), PATH) {
        feedback(h, crate::i18n::Msg::ProjectCopied);
    } else {
        prompt::error(h, crate::i18n::Msg::ActionError);
    }
}

#[test]
fn project_address_is_plain_text() {
    let data = payload(Path::new(PROJECT_URL), false);
    assert_eq!(
        String::from_utf16(&data[..data.len() - 1]).unwrap(),
        "https://github.com/htyxyt/popik"
    );
}

unsafe fn write_clip(h: HWND, path: &Path, action: i32) -> bool {
    let files = action != PATH;
    let format = if files { CF_HDROP } else { CF_UNICODETEXT };
    let effect = RegisterClipboardFormatW(w!("Preferred DropEffect"));
    let mem = allocate(&payload(path, files));
    if mem.is_null() {
        return false;
    }
    let flag = if files {
        allocate(&[if action == CUT { 2 } else { 1 }, 0])
    } else {
        null_mut()
    };
    if files && (flag.is_null() || effect == 0) || OpenClipboard(h) == 0 {
        GlobalFree(mem);
        if !flag.is_null() {
            GlobalFree(flag);
        }
        return false;
    }
    // A successful SetClipboardData transfers the HGLOBAL to Windows.
    let ok = EmptyClipboard() != 0 && !SetClipboardData(format as u32, mem).is_null();
    if !ok {
        GlobalFree(mem);
    }
    let complete = ok && (!files || !SetClipboardData(effect, flag).is_null());
    if !complete && files {
        GlobalFree(flag);
        if ok {
            EmptyClipboard();
        }
    }
    CloseClipboard();
    complete
}
unsafe fn file_list(data: HDROP) -> Vec<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    if data.is_null() {
        return Vec::new();
    }
    (0..DragQueryFileW(data, u32::MAX, null_mut(), 0))
        .filter_map(|i| {
            let len = DragQueryFileW(data, i, null_mut(), 0);
            if len == 0 || len > 32768 {
                return None;
            }
            let mut buf = vec![0u16; len as usize + 1];
            if DragQueryFileW(data, i, buf.as_mut_ptr(), len + 1) != len {
                return None;
            }
            let p = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
            p.is_absolute().then_some(p)
        })
        .collect()
}
unsafe fn paste(h: HWND, dir: &Path) -> bool {
    if OpenClipboard(h) == 0 {
        return false;
    }
    let items = file_list(GetClipboardData(CF_HDROP as u32));
    let flag = GetClipboardData(RegisterClipboardFormatW(w!("Preferred DropEffect")));
    let mut cut = false;
    if !flag.is_null() && GlobalSize(flag) >= 4 {
        let data = GlobalLock(flag);
        if !data.is_null() {
            cut = data.cast::<u32>().read_unaligned() == 2;
            GlobalUnlock(flag);
        }
    }
    let version = GetClipboardSequenceNumber();
    CloseClipboard();
    if items.is_empty() || transfer(h, &items, dir, cut).is_err() {
        return false;
    }
    // Do not clear new clipboard contents or a cancelled/partial move.
    if cut && items.iter().all(|p| matches!(p.try_exists(), Ok(false))) && OpenClipboard(h) != 0 {
        if GetClipboardSequenceNumber() == version {
            EmptyClipboard();
        }
        CloseClipboard();
    }
    true
}

unsafe fn item(path: &Path) -> Result<IShellItem> {
    let name = encoded(path);
    SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)
}
unsafe fn transfer(h: HWND, sources: &[PathBuf], dir: &Path, cut: bool) -> Result<()> {
    let folder = item(dir)?;
    let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
    op.SetOwnerWindow(Owner(h))?;
    op.SetOperationFlags(FOF_ALLOWUNDO)?;
    for p in sources {
        let source = item(p)?;
        if cut {
            op.MoveItem(&source, &folder, PCWSTR::null(), None)?;
        } else {
            op.CopyItem(&source, &folder, PCWSTR::null(), None)?;
        }
    }
    op.PerformOperations()
}
fn valid(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name.chars().any(char::is_control)
        && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !((base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && base.as_bytes()[3].is_ascii_digit())
}
unsafe fn rename(h: HWND, old: &Path, name: &str) -> Result<()> {
    let source = item(old)?;
    let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
    op.SetOwnerWindow(Owner(h))?;
    op.SetOperationFlags(FOF_ALLOWUNDO)?;
    let label = wide(name);
    op.RenameItem(&source, PCWSTR(label.as_ptr()), None)?;
    op.PerformOperations()
}

unsafe fn recycle(h: HWND, path: &Path) -> Result<()> {
    let source = item(path)?;
    let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
    op.SetOwnerWindow(Owner(h))?;
    op.SetOperationFlags(
        FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING,
    )?;
    op.DeleteItem(&source, None)?;
    op.PerformOperations()
}

pub unsafe fn apply(h: HWND, hit: search::Hit, action: i32) {
    let mut path = hit.path();
    if action == RENAME {
        let Some(name) = path.file_name() else { return };
        let field = ui(|u| {
            u.renaming = Some(path.clone());
            u.keyword
        });
        SendMessageW(field, EM_SETLIMITTEXT, 255, 0);
        SetWindowTextW(field, encoded(Path::new(name)).as_ptr());
        super::scale::controls();
        ShowWindow(field, SW_SHOW);
        SetFocus(field);
        let end = if hit.size().is_some() {
            path.file_stem().unwrap_or(name)
        } else {
            name
        };
        SendMessageW(field, EM_SETSEL, 0, end.encode_wide().count() as isize);
        return;
    }
    if action == PASTE && hit.size().is_some() {
        path.pop();
    }
    ui(|u| u.picking = true);
    let ok = match action {
        PASTE => paste(h, &path),
        PROPERTIES => {
            SHObjectProperties(h, SHOP_FILEPATH as u32, encoded(&path).as_ptr(), null_mut()) != 0
        }
        DELETE => {
            if path.file_name().is_none() || hit.kind() == Kind::Command {
                false
            } else if !prompt::show(h, msg_format!(ConfirmDelete, path.display()), true) {
                true
            } else {
                let result = recycle(h, &path);
                search::probe_missing(ui(|u| u.search.tx.clone()), path.clone());
                result.is_ok()
            }
        }
        _ => write_clip(h, &path, action),
    };
    if !ok {
        prompt::error(h, crate::i18n::Msg::ActionError);
    } else if action == PATH {
        feedback(h, crate::i18n::Msg::PathCopied);
    }
    ui(|u| u.picking = false);
}
pub unsafe fn end(h: HWND, save: bool) {
    let Some((path, field, edit)) = ui(|u| Some((u.renaming.take()?, u.keyword, u.edit))) else {
        return;
    };
    let mut buf = [0u16; 260];
    let len = GetWindowTextW(field, buf.as_mut_ptr(), 260);
    let name = String::from_utf16_lossy(&buf[..len as usize]);
    ShowWindow(field, SW_HIDE);
    SendMessageW(field, EM_SETLIMITTEXT, 64, 0);
    if !save {
        return;
    }
    SetFocus(edit);
    if path.file_name().is_some_and(|p| p == name.as_str()) {
        return;
    }
    ui(|u| u.picking = true);
    if !valid(&name) || rename(h, &path, &name).is_err() {
        prompt::error(h, crate::i18n::Msg::RenameError);
    }
    ui(|u| u.picking = false);
}
#[test]
fn filename_only() {
    assert!(valid("实验数据 2.xlsx"));
    for n in [
        "", "..", "file.", "D:\\x", "..\\x", "nul.txt", "COM1", "a:b",
    ] {
        assert!(!valid(n));
    }
}

#[test]
#[ignore = "shell operations on disposable local test files, no shared clipboard"]
fn shell_operations() {
    use std::fs;
    // Construct the same HDROP as the clipboard code, but keep it private.
    unsafe {
        assert!(windows_sys::Win32::System::Ole::OleInitialize(null_mut()) >= 0);
        let root = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("clipboard-{}", std::process::id()));
        let dest = root.join("dest");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&dest).unwrap();
        let a = root.join("文件.txt");
        let b = root.join("报告.txt");
        let c = dest.join("报告.txt");
        let moved = dest.join("移动.txt");
        fs::write(&a, "local").unwrap();
        rename(null_mut(), &a, "报告.txt").unwrap();
        assert!(b.exists() && !a.exists());
        assert_eq!(payload(&b, false), encoded(&b));
        for (cut, src, target, expected) in [
            (false, &b, &dest, &c),
            (true, &moved, &root, &root.join("移动.txt")),
        ] {
            let mem = allocate(&payload(src, true));
            let files = file_list(mem);
            GlobalFree(mem);
            assert_eq!(files, std::slice::from_ref(src));
            transfer(null_mut(), &files, target, cut).unwrap();
            assert_eq!(fs::read(expected).unwrap(), b"local");
            if !cut {
                assert!(b.exists());
                fs::rename(&c, &moved).unwrap();
            } else {
                assert!(!moved.exists());
                fs::remove_file(expected).unwrap();
            }
        }
        fs::remove_file(b).unwrap();
        fs::remove_dir(dest).unwrap();
        fs::remove_dir(root).unwrap();
        windows_sys::Win32::System::Ole::OleUninitialize();
    }
}
