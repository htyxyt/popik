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

fn exe(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
}

impl Default for Commands {
    fn default() -> Self {
        static DEFAULT: OnceLock<Commands> = OnceLock::new();
        DEFAULT
            .get_or_init(|| {
                let root = std::env::var_os("SystemRoot")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| r"C:\Windows".into())
                    .join("System32");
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
                Commands(vec![
                    Alias {
                        keyword: "pwsh".into(),
                        path: ps,
                    },
                    Alias {
                        keyword: "cmd".into(),
                        path: root.join("cmd.exe"),
                    },
                ])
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
    pub fn prepend(&self, term: &str, hits: &mut Hits) {
        let word = crate::search::normalize(term.trim());
        let Some(a) = self.0.iter().find(|a| a.keyword == word && exe(&a.path)) else {
            return;
        };
        let name = a.path.file_stem().unwrap_or_default().to_string_lossy();
        let label = match name.to_ascii_lowercase().as_str() {
            "cmd" => crate::i18n::Msg::Cmd.text(),
            "pwsh" => "PowerShell",
            "powershell" => "Windows PowerShell",
            _ => &name,
        };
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
        for a in Commands::default().0 {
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
