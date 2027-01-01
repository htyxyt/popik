use crate::i18n::Msg;
use crate::search::{Hit, Hits, Kind};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alias {
    pub keyword: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Commands(pub Vec<Alias>);

// Keep saved keywords stable across display language changes.
const TOOLS: [(Msg, &str, &str); 4] = [
    (Msg::Calculator, "jsq", "calc.exe"),
    (Msg::Notepad, "bj", "notepad.exe"),
    (Msg::TaskManager, "rw", "Taskmgr.exe"),
    (Msg::SnipTool, "jt", "SnippingTool.exe"),
];

pub(crate) fn system_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| r"C:\Windows".into())
            .join("System32")
    })
}

pub fn tool_name(path: &Path) -> Option<&'static str> {
    let file = path.file_name()?;
    if file.eq_ignore_ascii_case("pwsh.exe") {
        return Some("PowerShell");
    }
    if file.eq_ignore_ascii_case("powershell.exe") {
        return Some("Windows PowerShell");
    }
    if !path
        .parent()?
        .as_os_str()
        .eq_ignore_ascii_case(system_dir().as_os_str())
    {
        return None;
    }
    if file.eq_ignore_ascii_case("cmd.exe") {
        return Some(Msg::Cmd.text());
    }
    TOOLS
        .into_iter()
        .find(|(_, _, exe)| file.eq_ignore_ascii_case(std::ffi::OsStr::new(exe)))
        .map(|(name, _, _)| name.text())
}

fn drive(path: &Path) -> Option<u8> {
    use std::path::{Component, Prefix};
    let Component::Prefix(prefix) = path.components().next()? else {
        return None;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return None;
    };
    let s = path.to_str()?;
    (path.is_absolute() && !s[2..].contains([':', '\0', '"'])).then_some(letter)
}

fn exe(path: &Path) -> bool {
    drive(path).is_some() && crate::settings::Settings::executable(path)
}

fn local_file(path: &Path) -> bool {
    let Some(letter) = drive(path) else {
        return false;
    };
    let root = [letter as u16, 58, 92, 0];
    // Check the drive before inspecting the file. The stack buffer is live for this call.
    matches!(
        unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) },
        2 | 3 | 5 | 6
    ) && path.is_file()
}

pub fn available(path: &Path) -> bool {
    exe(path) && local_file(path)
}

// Read the local shortcut as data only, without Resolve, shell execution or argument expansion.
fn shortcut(path: &Path, require_no_args: bool) -> Option<PathBuf> {
    use windows::{
        Win32::{
            Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, WIN32_FIND_DATAW},
            System::Com::*,
            UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink},
        },
        core::{HSTRING, Interface},
    };
    // The caller initializes COM. Objects and buffers stay on this thread.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)
            .ok()?;
        let mut buf = vec![0u16; 32768];
        if require_no_args {
            link.GetArguments(&mut buf).ok()?;
            if buf[0] != 0 {
                return None;
            }
        }
        let mut detail = WIN32_FIND_DATAW::default();
        link.GetPath(&mut buf, &mut detail, SLGP_RAWPATH.0 as u32)
            .ok()?;
        if detail.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0)?;
        Some(String::from_utf16(&buf[..n]).ok()?.into())
    }
}

pub(crate) fn app_shortcut(path: &Path) -> bool {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    if !local_file(path) {
        return false;
    }
    // Search workers initialize COM on demand. Even S_FALSE requires a
    // balanced uninitialize. An existing STA can also read this shortcut.
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        if init.is_err() && init != windows::Win32::Foundation::RPC_E_CHANGED_MODE {
            return false;
        }
        let app = shortcut(path, false).is_some_and(|target| exe(&target));
        if init.is_ok() {
            CoUninitialize();
        }
        app
    }
}

pub fn program(path: PathBuf) -> Result<PathBuf, Msg> {
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
    {
        return local_file(&path)
            .then(|| shortcut(&path, true))
            .flatten()
            .filter(|p| available(p))
            .ok_or(Msg::LinkUnsupported);
    }
    if available(&path) {
        Ok(path)
    } else {
        Err(Msg::CommandMissing)
    }
}

pub fn suggest(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let word: String = crate::search::normalize(&stem)
        .chars()
        .filter(|&c| c.is_alphanumeric() || c == '_' || c == '-')
        .skip_while(|&c| c == '-')
        .take(32)
        .collect();
    if matches!(word.as_str(), "and" | "or" | "not") {
        String::new()
    } else {
        word
    }
}

impl Default for Commands {
    fn default() -> Self {
        static DEFAULT: OnceLock<Commands> = OnceLock::new();
        DEFAULT
            .get_or_init(|| {
                let root = system_dir();
                let at = |var: &str, p: &str| {
                    std::env::var_os(var).map(|base| PathBuf::from(base).join(p))
                };
                let ps = [
                    at("ProgramFiles", r"PowerShell\7\pwsh.exe"),
                    at("LOCALAPPDATA", r"Microsoft\WindowsApps\pwsh.exe"),
                ]
                .into_iter()
                .flatten()
                .find(|p| p.is_absolute() && p.exists())
                .unwrap_or_else(|| root.join(r"WindowsPowerShell\v1.0\powershell.exe"));
                let mut entries = vec![
                    Alias {
                        keyword: "pwsh".into(),
                        path: ps,
                    },
                    Alias {
                        keyword: "cmd".into(),
                        path: root.join("cmd.exe"),
                    },
                ];
                for (_, word, file) in TOOLS {
                    let path = root.join(file);
                    if available(&path) {
                        entries.push(Alias {
                            keyword: word.into(),
                            path,
                        });
                    }
                }
                Commands(entries)
            })
            .clone()
    }
}

impl Commands {
    pub fn put(
        &mut self,
        index: Option<usize>,
        word: &str,
        path: PathBuf,
    ) -> Result<(), &'static str> {
        let keyword = crate::search::normalize(word.trim());
        if keyword.is_empty()
            || keyword.chars().count() > 32
            || !keyword
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
            || keyword.starts_with('-')
            || matches!(keyword.as_str(), "not" | "or" | "and")
        {
            return Err(crate::i18n::Msg::KeywordRule.text());
        }
        if !exe(&path) {
            return Err(crate::i18n::Msg::ExeRequired.text());
        }
        if self
            .0
            .iter()
            .enumerate()
            .any(|(i, a)| Some(i) != index && a.keyword == keyword)
        {
            return Err(crate::i18n::Msg::CommandExists.text());
        }
        let alias = Alias { keyword, path };
        if let Some(i) = index {
            self.0[i] = alias;
        } else {
            self.0.push(alias);
        }
        Ok(())
    }
    pub fn find(&self, term: &str) -> Option<usize> {
        let word = crate::search::normalize(term.trim());
        self.0
            .iter()
            .position(|a| a.keyword == word && exe(&a.path))
    }
    pub fn prepend(&self, term: &str, hits: &mut Hits) {
        let Some(index) = self.find(term) else {
            return;
        };
        let a = &self.0[index];
        let name = a.path.file_stem().unwrap_or_default().to_string_lossy();
        let label = tool_name(&a.path).unwrap_or(&name);
        hits.command(Hit::special(
            &a.path,
            format!("{}   ·   {}", a.keyword, label),
            Kind::Command,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_commands_do_not_regain_removed_defaults() {
        use crate::settings::Settings;
        let mut settings = Settings::default();
        for count in [2, 0] {
            settings.commands.0.truncate(count);
            let json = serde_json::to_vec(&settings).unwrap();
            let loaded: Settings = serde_json::from_slice(&json).unwrap();
            assert_eq!(loaded.commands, settings.commands);
        }
    }

    #[test]
    fn local_alias_rules() {
        let mut commands = Commands::default();
        assert_eq!(commands.find("pwsh"), Some(0));
        assert_eq!(commands.find("cmd"), Some(1));
        for (name, word, file) in TOOLS {
            let path = system_dir().join(file);
            let found = commands.find(word);
            assert_eq!(found.is_some(), available(&path));
            if let Some(i) = found {
                assert_eq!(commands.0[i].path, path);
                assert_eq!(tool_name(&path), Some(name.text()));
                assert_eq!(commands.find(&format!("{word} arg")), None);
                commands.0.remove(i);
            }
        }
        assert_eq!(commands.0.len(), 2);
        for p in [
            r"\\server\share\app.exe",
            "https://example.invalid/a.exe",
            r"C:\Apps\x.txt:app.exe",
            r"C:\Apps\foo.lnk",
            "C:\\Apps\\x.exe\0other.exe",
        ] {
            assert!(commands.put(None, "test", p.into()).is_err());
            assert!(!available(Path::new(p)));
        }
        assert_eq!(
            suggest(Path::new(r"C:\Demo\--Editor 2.0 中文.exe")),
            "editor20中文"
        );
        assert_eq!(suggest(Path::new("not.exe")), "");
        assert!(matches!(
            program(system_dir().join("popik-missing-test-target.exe")),
            Err(Msg::CommandMissing)
        ));
    }

    #[test]
    fn local_link_never_forwards_arguments() {
        use windows::{
            Win32::{
                System::Com::*,
                UI::Shell::{IShellLinkW, ShellLink},
            },
            core::{HSTRING, Interface, w},
        };
        let root = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("link-test-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("demo.lnk");
        let target = system_dir().join("cmd.exe");
        // Save a private test link, read its metadata on the same STA and never run it.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let file: IPersistFile = link.cast().unwrap();
            link.SetPath(&HSTRING::from(target.as_os_str())).unwrap();
            let name = HSTRING::from(path.as_os_str());
            file.Save(&name, true).unwrap();
            assert!(
                program(path.clone())
                    .is_ok_and(|p| p.as_os_str().eq_ignore_ascii_case(target.as_os_str()))
            );
            link.SetArguments(w!("example")).unwrap();
            file.Save(&name, true).unwrap();
            assert!(matches!(program(path.clone()), Err(Msg::LinkUnsupported)));
            drop(file);
            drop(link);
            CoUninitialize();
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn exact_alias_only() {
        let mut commands = Commands::default();
        let mut hits = Hits::default();
        for word in ["cm", "cmd test", "cmd.exe", "cmd /c echo"] {
            commands.prepend(word, &mut hits);
            assert!(hits.is_empty());
        }
        commands.prepend(" ＣＭＤ ", &mut hits);
        assert_eq!(hits.get(0).unwrap().path(), commands.0[1].path);
        commands.prepend("cmd", &mut hits);
        assert_eq!(hits.len(), 1);
        let p = PathBuf::from(r"C:\Tools\Something.exe");
        assert!(commands.put(None, "CMD", p.clone()).is_err());
        assert!(commands.put(None, "test", "invalid.exe".into()).is_err());
        assert!(commands.put(None, "test", r"D:\not.txt".into()).is_err());
        commands.put(Some(0), "编辑器", p.clone()).unwrap();
        commands.prepend("编辑器", &mut hits);
        assert_eq!(hits.get(0).unwrap().path(), p);
    }
    #[test]
    #[ignore = "launch built-in terminals hidden with fixed exit arguments"]
    fn live_launch_targets() {
        for a in Commands::default()
            .0
            .into_iter()
            .filter(|a| matches!(a.keyword.as_str(), "cmd" | "pwsh"))
        {
            use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
            use windows_sys::{
                Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_HIDE},
                core::w,
            };
            assert!(a.path.exists(), "{}", a.keyword);
            let path = a
                .path
                .as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<_>>();
            let args = if a.keyword == "pwsh" {
                w!("-NoLogo -NoProfile -NonInteractive -Command exit")
            } else {
                w!("/d /c exit")
            };
            // Use only fixed defaults, never load personal settings. Both buffers
            // live until ShellExecute returns. No interactive shell remains open.
            let result = unsafe {
                ShellExecuteW(
                    null_mut(),
                    w!("open"),
                    path.as_ptr(),
                    args,
                    null_mut(),
                    SW_HIDE,
                )
            } as isize;
            assert!(result > 32, "{} Shell launch returned {result}", a.keyword);
            println!("{} -> {:?}", a.keyword, a.path.file_name().unwrap());
        }
    }
}
