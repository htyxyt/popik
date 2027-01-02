//! Query-time preferences. No file I/O and no extra metadata per indexed row.
use super::normalize;
use crate::i18n::Msg;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    High,
    Normal,
    Low,
    Hide,
}
impl Level {
    pub const ALL: [Self; 4] = [Self::High, Self::Normal, Self::Low, Self::Hide];
    pub fn label(self) -> &'static str {
        match self {
            Self::High => Msg::RankHigh,
            Self::Normal => Msg::RankNormal,
            Self::Low => Msg::RankLow,
            Self::Hide => Msg::RankHide,
        }
        .text()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub path: String,
    pub level: Level,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules(pub Vec<Rule>);
impl Default for Rules {
    fn default() -> Self {
        use Level::*;
        Self(
            [
                (r"%ProgramData%\Microsoft\Windows\Start Menu", Normal),
                (r"%APPDATA%\Microsoft\Windows\Start Menu", Normal),
                (r"%SystemRoot%", Low),
                (r"%ProgramFiles%", Low),
                (r"%ProgramFiles(x86)%", Low),
                (r"%ProgramData%", Low),
                (r"%USERPROFILE%\AppData", Low),
                (r"%SystemDrive%\Windows.old", Low),
                (".*", Low),
                ("~*", Low),
                ("$*", Low),
                (r"%APPDATA%\Microsoft\Windows\Recent", Hide),
            ]
            .into_iter()
            .map(|(path, level)| Rule {
                path: path.into(),
                level,
            })
            .collect(),
        )
    }
}
fn resolve(path: &str) -> Option<String> {
    let path = if let Some(rest) = path.strip_prefix('%') {
        let (key, tail) = rest.split_once('%')?;
        std::env::var(key).ok()? + tail
    } else {
        path.to_owned()
    };
    Some(
        normalize(&path)
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_owned(),
    )
}
impl Rules {
    pub fn add(&mut self, path: String) -> usize {
        let key = resolve(&path);
        if let Some(i) = self.0.iter().position(|r| resolve(&r.path) == key) {
            return i;
        }
        self.0.insert(
            0,
            Rule {
                path,
                level: Level::High,
            },
        );
        0
    }
}
#[derive(Default)]
pub(super) struct Compiled {
    source: Vec<Rule>,
    paths: HashMap<String, Level>,
    longest: usize,
    children: HashMap<String, HashMap<String, Level>>,
    prefixes: Vec<(u8, Level)>,
}
impl Compiled {
    pub fn update(&mut self, rules: &Rules) -> bool {
        if self.source == rules.0 {
            return false;
        }
        *self = Self::default();
        self.source.clone_from(&rules.0);
        for rule in &rules.0 {
            if let [ch @ (b'.' | b'~' | b'$'), b'*'] = rule.path.as_bytes() {
                self.prefixes.push((*ch, rule.level));
            } else if let Some(path) = resolve(&rule.path) {
                if let Some((parent, name)) = path.rsplit_once('\\') {
                    self.children
                        .entry(parent.into())
                        .or_default()
                        .insert(name.into(), rule.level);
                }
                self.longest = self.longest.max(path.len());
                self.paths.insert(path, rule.level);
            }
        }
        true
    }
    pub fn has_paths(&self) -> bool {
        !self.paths.is_empty()
    }

    // Resolve ancestors once per contiguous group of siblings. The most
    // specific path wins, including an explicitly "Normal" subfolder.
    pub fn group(&self, parent: &str) -> Group<'_> {
        let mut dir = parent.trim_end_matches('\\');
        let children = if dir.len() < self.longest {
            self.children.get(dir)
        } else {
            None
        };
        let level = loop {
            if dir.len() <= self.longest
                && let Some(&level) = self.paths.get(dir)
            {
                break Some(level);
            }
            let Some((up, _)) = dir.rsplit_once('\\') else {
                break None;
            };
            dir = up;
        };
        Group {
            children,
            level,
            prefixes: &self.prefixes,
        }
    }
}
pub(super) struct Group<'a> {
    children: Option<&'a HashMap<String, Level>>,
    level: Option<Level>,
    prefixes: &'a [(u8, Level)],
}
impl Group<'_> {
    pub fn level(&self, name: &str) -> Level {
        self.children
            .and_then(|map| map.get(name).copied())
            .or(self.level)
            .or_else(|| {
                self.prefixes.iter().find_map(|(ch, l)| {
                    name.as_bytes()
                        .first()
                        .is_some_and(|b| b == ch)
                        .then_some(*l)
                })
            })
            .unwrap_or(Level::Normal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn longest_path_and_portable_defaults() {
        let mut rules = Rules::default();
        rules.add(r"C:\Docs".into());
        rules.add(r"c:\docs\temp".into());
        rules.0[0].level = Level::Hide;
        rules.add(r"C:\Docs\Temp\Keep".into());
        rules.0[0].level = Level::Normal;
        let mut p = Compiled::default();
        assert!(p.update(&rules));
        assert!(!p.update(&rules));
        assert_eq!(p.group(r"c:\").level("docs"), Level::High);
        assert_eq!(p.group(r"c:\docs2").level("x"), Level::Normal);
        assert_eq!(p.group(r"c:\docs\temp").level("x"), Level::Hide);
        assert_eq!(p.group(r"c:\docs\temp\keep").level("x"), Level::Normal);
        assert_eq!(p.group(r"d:\").level("~draft"), Level::Low);
        let menu = resolve(r"%ProgramData%\Microsoft\Windows\Start Menu\Programs").unwrap();
        assert_eq!(p.group(&menu).level("app.lnk"), Level::Normal);
    }
}
