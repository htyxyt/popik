//! The per-user Startup shortcut is the setting. Copying a portable profile
//! must never opt a different PC or user into starting Popik.
use crate::i18n::Msg;
use std::{
    fs, io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Storage::FileSystem::{MoveFileW, WIN32_FIND_DATAW},
        System::Com::*,
        UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink},
    },
    core::{HSTRING, Interface},
};

pub(super) const ARG: &str = "--startup";

pub(super) fn at(_config: &Path) -> Option<PathBuf> {
    #[cfg(test)]
    return Some(_config.with_file_name("Popik.lnk"));
    #[cfg(not(test))]
    {
        use windows::Win32::UI::Shell::{FOLDERID_Startup, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
        // The shell allocates the path. Copy it before releasing the buffer.
        unsafe {
            let raw = SHGetKnownFolderPath(&FOLDERID_Startup, KF_FLAG_DEFAULT, None).ok()?;
            let dir = std::ffi::OsString::from_wide(raw.as_wide());
            CoTaskMemFree(Some(raw.0.cast()));
            Some(PathBuf::from(dir).join("Popik.lnk"))
        }
    }
}

// Called on the OLE-initialized window thread, outside any UI borrow. Never
// resolve or run a shortcut. Both the raw target and our argument must match.
fn owned(path: &Path, exe: &Path) -> io::Result<bool> {
    let info = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        other => other?,
    };
    if !info.is_file() || info.is_symlink() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
        let mut buf = vec![0u16; 32768];
        link.GetArguments(&mut buf)?;
        if !buf
            .iter()
            .copied()
            .take_while(|&u| u != 0)
            .eq(ARG.encode_utf16())
        {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let mut data = WIN32_FIND_DATAW::default();
        link.GetPath(&mut buf, &mut data, SLGP_RAWPATH.0 as u32)?;
        let len = buf
            .iter()
            .position(|&u| u == 0)
            .ok_or(io::ErrorKind::InvalidData)?;
        if !std::ffi::OsString::from_wide(&buf[..len]).eq_ignore_ascii_case(exe.as_os_str()) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
    }
    Ok(true)
}

pub(super) fn enabled(path: &Path) -> bool {
    std::env::current_exe()
        .and_then(|exe| owned(path, &exe))
        .unwrap_or(false)
}

fn set(path: &Path, exe: &Path, enable: bool) -> io::Result<()> {
    if owned(path, exe)? == enable {
        return Ok(());
    }
    if !enable {
        return fs::remove_file(path);
    }
    // IPersistFile::Save can overwrite files. Stage in a new directory and
    // publish with MoveFileW, which fails if another file appeared meanwhile.
    let dir = path.with_file_name(format!(".popik-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let temp = dir.join("Popik.lnk");
    let result = (|| -> io::Result<()> {
        // Pointers live through each call. COM handles drop on this same STA.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetArguments(&HSTRING::from(ARG))?;
            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(temp.as_os_str()), true)?;
            drop(file);
            drop(link);
            if !owned(&temp, exe)? {
                return Err(io::ErrorKind::InvalidData.into());
            }
            MoveFileW(
                &HSTRING::from(temp.as_os_str()),
                &HSTRING::from(path.as_os_str()),
            )?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    let _ = fs::remove_dir(dir);
    result
}

pub(super) fn save(
    config: &Path,
    enable: bool,
    persist: impl FnOnce() -> io::Result<()>,
) -> Result<(), Msg> {
    let path = at(config).ok_or(Msg::StartupError)?;
    let exe = std::env::current_exe().map_err(|_| Msg::StartupError)?;
    let previous = owned(&path, &exe).map_err(|_| Msg::StartupError)?;
    set(&path, &exe, enable).map_err(|_| Msg::StartupError)?;
    if persist().is_err() {
        set(&path, &exe, previous).map_err(|_| Msg::StartupRollback)?;
        return Err(Msg::SaveError);
    }
    Ok(())
}

#[test]
fn startup_link_ownership_and_rollback() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("startup-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let config = dir.join("settings.json");
    let path = at(&config).unwrap();
    assert_eq!(path.parent(), Some(dir.as_path()));
    // Only synthetic links in the test tree. No startup folder or shell activation.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
    let fail = || Err(io::ErrorKind::PermissionDenied.into());
    assert!(matches!(save(&config, true, fail), Err(Msg::SaveError)));
    assert!(!path.exists());
    assert!(save(&config, true, || Ok(())).is_ok());
    assert!(enabled(&path));
    assert!(matches!(save(&config, false, fail), Err(Msg::SaveError)));
    assert!(enabled(&path));
    assert!(save(&config, false, || Ok(())).is_ok());
    assert!(!path.exists());
    let other = dir.join("other.exe");
    fs::write(&other, b"test").unwrap();
    set(&path, &other, true).unwrap();
    let data = fs::read(&path).unwrap();
    for enable in [false, true] {
        assert!(matches!(
            save(&config, enable, || panic!()),
            Err(Msg::StartupError)
        ));
        assert_eq!(fs::read(&path).unwrap(), data);
    }
    fs::write(&path, b"unrelated").unwrap();
    assert!(matches!(
        save(&config, true, || panic!()),
        Err(Msg::StartupError)
    ));
    assert_eq!(fs::read(&path).unwrap(), b"unrelated");
    unsafe { CoUninitialize() };
}
