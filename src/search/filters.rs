//! File-only exclusions. Use the indexed leaf name, never the parent path,
//! shortcut target, transliteration or file contents.
use super::{Block, record::Record};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Extension,
    Keyword,
    Pattern,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Invalid {
    Extension,
    Keyword,
    Duplicate,
    Syntax,
    EmptyMatch,
    TooLarge,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filters {
    pub paused: bool,
    pub office_locks: bool,
    pub downloads: bool,
    extensions: Vec<String>,
    keywords: Vec<String>,
    patterns: Vec<String>,
}

// Limit the expanded program as well as the editor input. Never run a
// backtracking engine on every candidate in the index.
fn compile(raw: &str) -> Result<regex::Regex, Invalid> {
    if raw.trim().is_empty() {
        return Err(Invalid::Syntax);
    }
    if raw.encode_utf16().count() > 1024 {
        return Err(Invalid::TooLarge);
    }
    let pattern = regex::RegexBuilder::new(raw)
        .size_limit(2 << 20)
        .dfa_size_limit(256 << 10)
        .build()
        .map_err(|err| match err {
            regex::Error::CompiledTooBig(_) => Invalid::TooLarge,
            _ => Invalid::Syntax,
        })?;
    if pattern.is_match("") {
        return Err(Invalid::EmptyMatch);
    }
    Ok(pattern)
}

impl Field {
    fn parse(self, raw: &str) -> Result<String, Invalid> {
        let word = raw.trim();
        let word = match self {
            Self::Extension => word
                .strip_prefix("*.")
                .or_else(|| word.strip_prefix('.'))
                .unwrap_or(word),
            Self::Keyword => word,
            Self::Pattern => {
                compile(raw)?;
                return Ok(raw.to_owned());
            }
        };
        if word.is_empty()
            || word
                .chars()
                .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
            || self == Self::Extension && (word.contains('.') || word.contains(char::is_whitespace))
        {
            return Err(if self == Self::Extension {
                Invalid::Extension
            } else {
                Invalid::Keyword
            });
        }
        Ok(word.to_lowercase())
    }
}

impl Filters {
    pub fn list(&self, field: Field) -> &[String] {
        match field {
            Field::Extension => &self.extensions,
            Field::Keyword => &self.keywords,
            Field::Pattern => &self.patterns,
        }
    }

    fn list_mut(&mut self, field: Field) -> &mut Vec<String> {
        match field {
            Field::Extension => &mut self.extensions,
            Field::Keyword => &mut self.keywords,
            Field::Pattern => &mut self.patterns,
        }
    }

    pub fn remove(&mut self, field: Field, i: usize) {
        let list = self.list_mut(field);
        if i < list.len() {
            list.remove(i);
        }
    }

    pub fn put(&mut self, field: Field, index: Option<usize>, input: &str) -> Result<(), Invalid> {
        let list = self.list_mut(field);
        let mut added = vec![];
        // Validate the whole batch first. Spaces and commas in a name are literal.
        for part in input
            .split(|c| {
                field == Field::Extension && matches!(c, ',' | '，' | ';' | '；' | ' ' | '、')
            })
            .filter(|s| !s.trim().is_empty())
        {
            let word = field.parse(part)?;
            if list
                .iter()
                .enumerate()
                .any(|(i, s)| Some(i) != index && s == &word)
                || added.contains(&word)
            {
                return Err(Invalid::Duplicate);
            }
            added.push(word);
        }
        if added.is_empty() {
            return Err(match field {
                Field::Extension => Invalid::Extension,
                Field::Keyword => Invalid::Keyword,
                Field::Pattern => Invalid::Syntax,
            });
        }
        let start = index.unwrap_or(0);
        list.splice(start..start + usize::from(index.is_some()), added);
        Ok(())
    }

    // An empty string in a hand-edited profile must never hide every file.
    pub fn sanitize(&mut self) {
        for field in [Field::Extension, Field::Keyword, Field::Pattern] {
            let list = self.list_mut(field);
            let mut seen = std::collections::HashSet::new();
            list.retain_mut(|value| {
                let Ok(parsed) = field.parse(value) else {
                    return false;
                };
                *value = parsed;
                seen.insert(value.clone())
            });
        }
    }

    pub(super) fn compiled(&self) -> Vec<regex::Regex> {
        self.patterns
            .iter()
            .filter_map(|p| compile(p).ok())
            .collect()
    }

    pub(super) fn excludes(&self, entry: &Record<&Block>, patterns: &[regex::Regex]) -> bool {
        if self.paused || entry.size().is_none() {
            return false;
        }
        let name = entry.spelling();
        if let Some((stem, ext)) = name.rsplit_once('.')
            && !stem.is_empty()
        {
            if self.downloads
                && ["crdownload", "part", "download", "aria2"]
                    .iter()
                    .any(|s| ext.eq_ignore_ascii_case(s))
            {
                return true;
            }
            if self.office_locks
                && stem.starts_with("~$")
                && [
                    "doc", "docx", "docm", "xls", "xlsx", "xlsm", "xlsb", "ppt", "pptx", "pptm",
                ]
                .iter()
                .any(|s| ext.eq_ignore_ascii_case(s))
            {
                return true;
            }
            if !self.extensions.is_empty() {
                if ext.is_ascii() {
                    if self.extensions.iter().any(|s| ext.eq_ignore_ascii_case(s)) {
                        return true;
                    }
                } else if self.extensions.contains(&ext.to_lowercase()) {
                    return true;
                }
            }
        }
        self.keywords
            .iter()
            .any(|word| entry.contains_literal(word))
            || patterns.iter().any(|p| p.is_match(name))
    }

    pub(super) fn active(&self) -> bool {
        !self.paused
            && (self.office_locks
                || self.downloads
                || !self.extensions.is_empty()
                || !self.keywords.is_empty()
                || !self.patterns.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Category, Column, Entry, Matcher, Query};
    use super::*;

    #[test]
    fn batch_validation_is_atomic_and_keywords_are_literal() {
        let mut f = Filters::default();
        f.put(Field::Extension, None, ".Tmp，*.BAK; log").unwrap();
        assert_eq!(f.extensions, ["tmp", "bak", "log"]);
        let before = f.clone();
        for bad in ["*", " . ", "abc/def", "tmp", "bin, EXE, .Bin", "zip, *."] {
            assert!(f.put(Field::Extension, None, bad).is_err());
            assert_eq!(f, before);
        }
        f.put(Field::Extension, Some(1), "sav").unwrap();
        f.remove(Field::Extension, 0);
        assert_eq!(f.extensions, ["sav", "log"]);
        f.put(Field::Keyword, None, "  Draft, 副本  ").unwrap();
        assert_eq!(f.keywords, ["draft, 副本"]);
        assert_eq!(
            f.put(Field::Keyword, None, "draft, 副本"),
            Err(Invalid::Duplicate)
        );
        assert!(f.put(Field::Keyword, Some(0), " ").is_err());
        let mut restored: Filters =
            serde_json::from_str(r#"{"extensions":[".T","t","*"],"keywords":["","  ","备份"]}"#)
                .unwrap();
        restored.sanitize();
        assert_eq!(restored.extensions, ["t"]);
        assert_eq!(restored.keywords, ["备份"]);
    }

    #[test]
    fn regex_uses_original_leaf_spelling_and_invalid_edits_do_not_replace_rules() {
        let mut f = Filters::default();
        let pat = r"^实验\d{2}\.(pdf|txt)$";
        f.put(Field::Pattern, None, pat).unwrap();
        for bad in [" ", "[", "(?=abc)", r"(.)\1", ".*", "x?", "a{9999999}"] {
            assert!(f.put(Field::Pattern, Some(0), bad).is_err());
            assert_eq!(f.patterns, [pat]);
        }
        assert_eq!(f.put(Field::Pattern, None, pat), Err(Invalid::Duplicate));
        let entries: Vec<_> = [
            r"D:\实验01.pdf",
            r"D:\实验02.PDF",
            r"D:\实验03.txt",
            r"D:\实验04.txt\实验.pdf",
            r"D:\实验05.pdf",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, name)| Entry::new(name.into(), i == 4, 0, 4096))
        .collect();
        for attached in [false, true] {
            let mut m = Matcher::default();
            let q = Query {
                term: "实验".into(),
                attached,
                ..Default::default()
            };
            let mut rules = f.clone();
            m.set_filters(&rules);
            assert_eq!(m.run(&entries, &q).len(), 3);
            rules
                .put(Field::Pattern, Some(0), &format!("(?i){pat}"))
                .unwrap();
            m.set_filters(&rules);
            assert_eq!(m.run(&entries, &q).len(), 2);
            rules.remove(Field::Pattern, 0);
            rules.put(Field::Keyword, None, ".p[f]").unwrap();
            m.set_filters(&rules);
            assert_eq!(m.run(&entries, &q).len(), 5);
        }
        f.patterns.extend(["[".into(), ".*".into(), pat.into()]);
        f.sanitize();
        assert_eq!(f.patterns, [pat]);
    }

    #[test]
    fn exclusions_are_reversible_across_windows_categories_and_cached_prefixes() {
        let entries: Vec<_> = [
            "lab.TMP",
            "lab.tmp.pdf",
            "lab备份.txt",
            "lab.BAK",
            "lab.part",
            "~$lab.XLSX",
            "lab.tmp",
            "lab.TＭＰ",
            "lab．tmp",
            "lab.aria2",
            "lab.crdownload",
            "lab.download",
            "lab.PDF.lnk",
            "lab~$ok.docx",
            r"D:\备份\lab.txt",
            "lab-small.txt",
            "~$lab.txt",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, name)| Entry::new(name.into(), i == 6, 0, if i == 15 { 12 } else { 4096 }))
        .collect();
        let mut f = Filters {
            office_locks: true,
            downloads: true,
            ..Default::default()
        };
        f.put(Field::Extension, None, "tmp bak lnk").unwrap();
        f.put(Field::Keyword, None, "备份").unwrap();
        for attached in [false, true] {
            let mut m = Matcher::default();
            let mut q = Query {
                term: "lab".into(),
                attached,
                min_bytes: 3072,
                ..Default::default()
            };
            assert_eq!(m.run(&entries, &q).len(), 16);
            m.set_filters(&f);
            let visible = m.run(&entries, &q);
            assert_eq!(visible.len(), 7);
            for i in [1, 6, 7, 8, 13, 14, 16] {
                assert!(visible.iter().any(|e| e.path() == entries[i].path()), "{i}");
            }
            q.sort = Some((Column::Size, false));
            q.term = "lab size:any".into();
            assert_eq!(m.run(&entries, &q).len(), 8);
            q.category = Category::Text;
            assert_eq!(m.run(&entries, &q).len(), 3);
            q.category = Category::All;
            q.term = "la".into();
            assert_eq!(m.run(&entries, &q).len(), 7);
            let mut paused = f.clone();
            paused.paused = true;
            m.set_filters(&paused);
            q.term = "lab".into();
            assert_eq!(m.run(&entries, &q).len(), 17);
            m.set_filters(&f);
            assert_eq!(m.run(&entries, &q).len(), 7);
            m.set_filters(&Filters::default());
            assert_eq!(m.run(&entries, &q).len(), 16);
        }
    }
}
