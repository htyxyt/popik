//! Directory Opus' built-in /info paths interface, only for manual requests.
use std::{
    fs::File,
    io::Read,
    os::windows::{io::FromRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, INVALID_HANDLE_VALUE},
    Storage::FileSystem::*,
    System::{Pipes::*, Threading::CREATE_NO_WINDOW},
    UI::Shell::IsUserAnAdmin,
};

// Do not execute programs from arbitrary application folders or window titles.
fn command(h: HWND) -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("ProgramFiles")?).join(r"GPSoftware\Directory Opus");
    if unsafe { IsUserAnAdmin() } != 0
        || !dir.is_absolute()
        || !super::process_path(h)?.eq_ignore_ascii_case(dir.join("dopus.exe").to_str()?)
    {
        return None;
    }
    Some(dir.join("dopusrt.exe"))
}

pub(super) fn tabs(h: HWND, pid: u32) -> Option<Vec<(usize, PathBuf)>> {
    let exe = command(h)?;
    let guid = unsafe { windows::Win32::System::Com::CoCreateGuid().ok()? };
    let name = format!(r"\\.\pipe\Popik-{:?}", guid);
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    // Use a fresh local, inbound-only pipe rather than a file containing private paths.
    // A nonblocking handle lets the worker abandon a stalled publisher.
    let handle = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            65536,
            0,
            std::ptr::null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut pipe = unsafe { File::from_raw_handle(handle) };
    let mut child = Command::new(&exe)
        .current_dir(exe.parent()?)
        .arg("/info")
        .arg(format!("{name},paths"))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    let mut bytes = Vec::new();
    let mut buf = [0; 16384];
    let mut valid = false;
    while start.elapsed() < Duration::from_millis(750) {
        if let Ok(n @ 1..) = pipe.read(&mut buf) {
            if !valid {
                let mut client = 0;
                if unsafe { GetNamedPipeClientProcessId(handle, &mut client) } == 0
                    || (client != pid && client != child.id())
                {
                    break;
                }
                valid = true;
            }
            if bytes.len() + n > 1_048_576 {
                break;
            }
            bytes.extend_from_slice(&buf[..n]);
            continue;
        }
        if let Ok(Some(status)) = child.try_wait() {
            if !status.success() || super::owner(h) != Some(pid) {
                return None;
            }
            return parse(std::str::from_utf8(&bytes).ok()?);
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

// Accept only complete UTF-8 paths replies. The display_path attribute can
// contain translated Shell names, so only use the actual element text.
fn parse(xml: &str) -> Option<Vec<(usize, PathBuf)>> {
    let (_, body) = xml.split_once("<results command=\"paths\" result=\"1\">")?;
    let mut body = body.trim().strip_suffix("</results>")?.trim();
    let mut out = vec![];
    while !body.is_empty() {
        let (attrs, rest) = body.strip_prefix("<path ")?.split_once('>')?;
        let (text, rest) = rest.split_once("</path>")?;
        let (_, value) = attrs.split_once("lister=\"0x")?;
        let (id, _) = value.split_once('"')?;
        let id = usize::from_str_radix(id, 16).ok()?;
        if text.contains('<') {
            return None;
        }
        let mut path = String::new();
        let mut parts = text.split('&');
        path.push_str(parts.next()?);
        for part in parts {
            let (entity, tail) = part.split_once(';')?;
            path.push(match entity {
                "amp" => '&',
                "apos" => '\'',
                "quot" => '"',
                "lt" => '<',
                "gt" => '>',
                _ if entity.starts_with("#x") => {
                    char::from_u32(u32::from_str_radix(&entity[2..], 16).ok()?)?
                }
                _ => char::from_u32(entity.strip_prefix('#')?.parse().ok()?)?,
            });
            path.push_str(tail);
        }
        if id != 0
            && let Some(path) = super::local_path(&path)
        {
            out.push((id, path));
        }
        body = rest.trim_start();
    }
    Some(out)
}

#[test]
fn paths_are_scoped_to_listers_and_not_display_names() {
    let xml = r#"<results command="paths" result="1">
    <path display_path="C:\display" lister="0x1a" tab="0x1">C:\A&amp;B</path>
    <path lister="0x21" side="2">D:\&#x7814;究</path>
    <path lister="0x1a">ftp://site</path></results>"#;
    assert_eq!(
        parse(xml).unwrap(),
        [(26, r"C:\A&B".into()), (33, r"D:\研究".into())]
    );
    assert!(parse(xml.trim_end_matches("</results>")).is_none());
    assert!(parse(&xml.replace("amp;", "bad;")).is_none());
}
