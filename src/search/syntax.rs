//! Compile once per query. Scoring a file only reads the index and this expression.
use super::record::{Block, FolderKey, Record};

// Full-width ASCII occupies a contiguous block in Unicode. Chinese input
// methods also commonly emit the ideographic stop for the period key.
pub(super) fn narrow(c: char) -> char {
    match c {
        '！'..='～' => (c as u32 - 0xfee0) as u8 as char,
        '　' => ' ',
        '。' => '.',
        _ => c,
    }
}

// Fold before tokenizing, so full-width operators and mixed-width keywords
// take the same parser and candidate-cache paths as their ASCII equivalents.
pub(crate) fn normalize(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut quoted = false;
    text.chars()
        .map(|c| {
            if matches!(c, '"' | '＂' | '“' | '”') {
                quoted = !quoted;
                '"'
            } else if quoted {
                c
            } else {
                narrow(c)
            }
        })
        .flat_map(char::to_lowercase)
        .collect()
}

pub(super) enum Expr<'a> {
    Plain(Vec<&'a str>),
    Word(&'a str),
    Literal(&'a str),
    Extension(&'a str),
    Size(u64, u64),
    AnySize,
    Parent(String),
    Full(String),
    Kind(&'a str),
    Not(Box<Self>),
    All(Vec<Self>),
    Any(Vec<Self>),
    Empty,
}

// Size comparisons use binary units and an inclusive byte interval. Parse
// once per expression, without rounding through floating-point numbers.
// Return floor and ceiling so "size:<1.1KB" includes a 1126-byte file.
fn bytes(s: &str) -> Option<(u64, u64)> {
    let (value, unit) = s.split_at(
        s.find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(s.len()),
    );
    let scale: u64 = match unit {
        "" | "b" => 1,
        "k" | "kb" | "kib" => 1 << 10,
        "m" | "mb" | "mib" => 1 << 20,
        "g" | "gb" | "gib" => 1 << 30,
        "t" | "tb" | "tib" => 1 << 40,
        _ => return None,
    };
    let Some((whole, fraction)) = value.split_once('.') else {
        let n = value.parse::<u64>().ok()?.checked_mul(scale)?;
        return Some((n, n));
    };
    if fraction.is_empty() || fraction.len() > 9 {
        return None;
    }
    let part = fraction.parse::<u128>().ok()? * u128::from(scale);
    let divisor = 10u128.pow(fraction.len() as u32);
    let base = whole.parse::<u64>().ok()?.checked_mul(scale)?;
    Some((
        base.checked_add((part / divisor) as u64)?,
        base.checked_add(part.div_ceil(divisor) as u64)?,
    ))
}

fn delimiter(c: char) -> bool {
    c.is_whitespace() || matches!(c, '|' | '&' | '!' | '(' | ')' | '"')
}

impl<'a> Expr<'a> {
    // The caller already lowercased the query. Preserve the fast path for
    // ordinary name searches, including internal hyphens such as 2026-01.
    pub(super) fn parse(mut text: &'a str) -> Self {
        let words: Vec<_> = text.split_whitespace().collect();
        if words.iter().all(|&s| {
            !s.contains(delimiter)
                && !s.starts_with('-')
                && !s.starts_with("*.")
                && !s.contains([':', '\\', '/'])
                && !matches!(s, "and" | "or" | "not")
        }) {
            return Self::Plain(words);
        }
        if matches!(text, "and" | "or" | "not") {
            return Self::Word(text);
        }
        Self::group(&mut text, 0).unwrap_or(Self::Empty)
    }

    fn size_filter(s: &str) -> Option<Self> {
        if matches!(s, "any" | "all") {
            return Some(Self::AnySize);
        }
        let (min, max) = if let Some((lo, hi)) = s.split_once("..").or_else(|| s.split_once('~')) {
            (bytes(lo)?.1, bytes(hi)?.0)
        } else if let Some(v) = s.strip_prefix(">=").or_else(|| s.strip_prefix('≥')) {
            (bytes(v)?.1, u64::MAX)
        } else if let Some(v) = s.strip_prefix("<=").or_else(|| s.strip_prefix('≤')) {
            (0, bytes(v)?.0)
        } else if let Some(v) = s.strip_prefix('>') {
            (bytes(v)?.0.checked_add(1)?, u64::MAX)
        } else if let Some(v) = s.strip_prefix('<') {
            (0, bytes(v)?.1.checked_sub(1)?)
        } else {
            let (floor, ceil) = bytes(s.strip_prefix('=').unwrap_or(s))?;
            (ceil, floor)
        };
        (min <= max).then_some(Self::Size(min, max))
    }

    pub(super) fn has_size(&self) -> bool {
        match self {
            Self::Size(..) | Self::AnySize => true,
            Self::Not(x) => x.has_size(),
            Self::All(v) | Self::Any(v) => v.iter().any(Self::has_size),
            _ => false,
        }
    }

    // Each group is a list of alternatives, each alternative a conjunction.
    // Incomplete input (e.g. "图表 |" or "(图表") keeps the completed terms.
    fn group(rest: &mut &'a str, depth: usize) -> Option<Self> {
        if depth > 32 {
            return None;
        }
        let mut alternatives = Vec::new();
        let mut terms = Vec::new();
        let mut negate = false;
        loop {
            *rest = rest.trim_start();
            let Some(c) = rest.chars().next() else { break };
            let start = *rest;
            *rest = &start[c.len_utf8()..];
            let atom = match c {
                ')' if depth > 0 => break,
                ')' => continue,
                '(' => Self::group(rest, depth + 1)?,
                '"' => {
                    let (phrase, tail) = rest.split_once('"').unwrap_or((*rest, ""));
                    *rest = tail;
                    if phrase.is_empty() {
                        continue;
                    }
                    Self::Literal(phrase)
                }
                _ => {
                    let word = match c {
                        '!' | '-' => "not",
                        '&' => "and",
                        '|' => "or",
                        _ => {
                            let (word, tail) =
                                start.split_at(start.find(delimiter).unwrap_or(start.len()));
                            *rest = tail;
                            word
                        }
                    };
                    // Only English names introduce filters. Chinese text, including
                    // labels followed by a full-width colon, belongs to the filename.
                    match word {
                        "and" => continue,
                        "or" => {
                            if !terms.is_empty() {
                                alternatives.push(Self::conjunction(std::mem::take(&mut terms)));
                            }
                            negate = false;
                            continue;
                        }
                        "not" => {
                            negate = !negate;
                            continue;
                        }
                        _ if word.starts_with("path:") => {
                            let mut p = word.split_once(':')?.1;
                            if p.is_empty()
                                && let Some(after) = rest.trim_start().strip_prefix('"')
                            {
                                (p, *rest) = after.split_once('"').unwrap_or((after, ""));
                            }
                            if p.is_empty() {
                                continue;
                            }
                            Self::Parent(p.replace('/', "\\"))
                        }
                        _ if word.contains(['\\', '/']) => Self::Full(word.replace('/', "\\")),
                        _ if word.starts_with("size:") => {
                            Self::size_filter(word.split_once(':')?.1).unwrap_or(Self::Empty)
                        }
                        _ if word.starts_with("ext:") => {
                            let ext = word.split_once(':')?.1.trim_start_matches('.');
                            if ext.is_empty() {
                                continue;
                            }
                            Self::Extension(ext)
                        }
                        _ if word.starts_with("type:") => Self::Kind(word.split_once(':')?.1),
                        _ if word.split_once(':').is_some_and(|(k, _)| {
                            matches!(k, "dir" | "folder" | "file" | "app")
                        }) =>
                        {
                            let (kind, term) = word.split_once(':')?;
                            let k = Self::Kind(kind);
                            if term.is_empty() {
                                k
                            } else {
                                Self::All(vec![k, Self::Word(term)])
                            }
                        }
                        _ => match word.strip_prefix("*.") {
                            Some(ext) if !ext.is_empty() && !ext.contains('.') => {
                                Self::Extension(ext)
                            }
                            _ => Self::Word(word),
                        },
                    }
                }
            };
            if !matches!(atom, Self::Empty) {
                terms.push(if negate {
                    Self::Not(Box::new(atom))
                } else {
                    atom
                });
            }
            negate = false;
        }
        if !terms.is_empty() {
            alternatives.push(Self::conjunction(terms));
        }
        Some(match alternatives.len() {
            0 => Self::Empty,
            1 => alternatives.pop().unwrap(),
            _ => Self::Any(alternatives),
        })
    }

    fn conjunction(mut terms: Vec<Self>) -> Self {
        if terms.len() == 1 {
            terms.pop().unwrap()
        } else {
            Self::All(terms)
        }
    }

    // Only a required, zero-score parent predicate can be evaluated once
    // for adjacent siblings. Never move a term out of an OR or a negation.
    pub(super) fn split_parent(self) -> (Option<String>, Option<Self>) {
        match self {
            Self::Parent(path) => (Some(path), None),
            Self::All(mut terms) => {
                if let Some(i) = terms.iter().position(|t| matches!(t, Self::Parent(_)))
                    && let Self::Parent(path) = terms.remove(i)
                {
                    return (Some(path), Some(Self::conjunction(terms)));
                }
                (None, Some(Self::All(terms)))
            }
            other => (None, Some(other)),
        }
    }

    #[cfg(test)]
    pub(super) fn score(
        &self,
        entry: &Record<impl std::ops::Deref<Target = Block>>,
    ) -> Option<u32> {
        self.score_with(entry, &mut FolderKey::default())
    }
    pub(super) fn score_with(
        &self,
        entry: &Record<impl std::ops::Deref<Target = Block>>,
        folder: &mut FolderKey,
    ) -> Option<u32> {
        match self {
            Self::Plain(words) => words
                .iter()
                .try_fold(0, |s, word| Some(s + u32::from(entry.score(word)?))),
            Self::Word(word) => entry.score(word).map(u32::from),
            Self::Literal(s) => entry.contains_literal(s).then_some(0),
            Self::Parent(s) => folder.get(entry.folder()).contains(s).then_some(0),
            Self::Full(s) => {
                let dir = folder.get(entry.folder());
                let (base, tail) = s.rsplit_once('\\')?;
                (dir.contains(s)
                    || dir.trim_end_matches('\\').ends_with(base)
                        && entry.lower().starts_with(tail))
                .then_some(0)
            }
            Self::AnySize => Some(0),
            Self::Size(lo, hi) => (*lo..=*hi).contains(&entry.size()?).then_some(0),
            Self::Kind(s) => {
                let ext = entry.lower().rsplit_once('.').map_or("", |(_, e)| e);
                let file = entry.size().is_some();
                match *s {
                    "dir" | "folder" => !file,
                    "file" => file,
                    "app" => entry.kind() == super::Kind::Application,
                    "image" | "pic" => {
                        file && matches!(
                            ext,
                            "png"
                                | "jpg"
                                | "jpeg"
                                | "webp"
                                | "gif"
                                | "bmp"
                                | "svg"
                                | "tif"
                                | "tiff"
                                | "heic"
                                | "avif"
                        )
                    }
                    "doc" | "document" => {
                        file && matches!(
                            ext,
                            "doc"
                                | "docx"
                                | "pdf"
                                | "xls"
                                | "xlsx"
                                | "ppt"
                                | "pptx"
                                | "txt"
                                | "md"
                                | "rtf"
                                | "csv"
                                | "odt"
                        )
                    }
                    "video" => {
                        file && matches!(
                            ext,
                            "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v"
                        )
                    }
                    "audio" => {
                        file && matches!(
                            ext,
                            "mp3" | "flac" | "wav" | "m4a" | "aac" | "ogg" | "opus"
                        )
                    }
                    "archive" => {
                        file && matches!(ext, "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2")
                    }
                    _ => false,
                }
                .then_some(0)
            }
            Self::Extension(ext) => {
                // Keep the real filesystem extension boundary, even when the
                // name contains full-width dots that look like separators.
                entry.size()?;
                let actual = std::path::Path::new(entry.spelling()).extension()?;
                let matches = if actual.is_ascii() {
                    ext.split([',', ';'])
                        .any(|e| actual.eq_ignore_ascii_case(e))
                } else {
                    let name = normalize(actual.to_str()?);
                    ext.split([',', ';']).any(|e| name == e)
                };
                matches.then_some(0)
            }
            Self::Not(expr) => expr.score_with(entry, folder).is_none().then_some(0),
            Self::All(terms) => terms
                .iter()
                .try_fold(0, |s, expr| Some(s + expr.score_with(entry, folder)?)),
            Self::Any(branches) => branches
                .iter()
                .filter_map(|expr| expr.score_with(entry, folder))
                .min(),
            Self::Empty => None,
        }
    }
}

// The parser borrows its normalized input. Own just the display terms so
// the same query can highlight any number of rows, including later frames.
#[derive(Default)]
pub(crate) struct Highlights {
    terms: [Vec<(String, bool)>; 2],
}

impl Highlights {
    pub(crate) fn new(query: &str) -> Self {
        let normalized = normalize(query);
        let expr = Expr::parse(&normalized);
        fn collect<'a>(e: &'a Expr, negative: bool, path: bool, out: &mut Vec<(&'a str, bool)>) {
            match e {
                Expr::Not(x) => collect(x, !negative, path, out),
                Expr::All(v) | Expr::Any(v) => {
                    for x in v {
                        collect(x, negative, path, out)
                    }
                }
                _ if negative => (),
                Expr::Full(s) => {
                    if let Some((base, tail)) = s.rsplit_once('\\') {
                        out.push((if path { base } else { tail }, false))
                    }
                }
                Expr::Parent(p) if path => out.push((p, false)),
                _ if path => (),
                Expr::Plain(v) => out.extend(v.iter().map(|s| (*s, true))),
                Expr::Word(w) => out.push((w, true)),
                Expr::Literal(w) => out.push((w, false)),
                Expr::Extension(w) => out.extend(w.split([',', ';']).map(|s| (s, false))),
                _ => (),
            }
        }
        let terms = [false, true].map(|path| {
            let mut terms = Vec::new();
            collect(&expr, false, path, &mut terms);
            terms
                .into_iter()
                .map(|(word, phonetic)| (word.to_owned(), phonetic))
                .collect()
        });
        Self { terms }
    }

    // Match ranges are byte offsets into this exact spelling. Remove terms
    // matched literally before trying full pinyin and initials for this row.
    pub(crate) fn spans(&self, text: &str, path: bool) -> Vec<(usize, usize)> {
        use pinyin::ToPinyin;
        let mut terms: Vec<_> = self.terms[path as usize]
            .iter()
            .map(|(word, phonetic)| (word.as_str(), *phonetic))
            .collect();
        if terms.is_empty() {
            return vec![];
        }
        let mut spans = Vec::new();
        for mode in 0..=2 {
            if mode > 0 && (path || text.is_ascii() || terms.is_empty()) {
                break;
            }
            let mut plain = String::new();
            let mut map = Vec::new();
            for (pos, orig) in text.char_indices() {
                let start = plain.len();
                for c in narrow(orig).to_lowercase() {
                    if mode > 0
                        && let Some(p) = c.to_pinyin()
                    {
                        let syllable = p.plain();
                        plain.push_str(if mode == 1 { syllable } else { &syllable[..1] });
                    } else {
                        plain.push(c)
                    }
                }
                let end = pos + orig.len_utf8();
                map.extend(std::iter::repeat_n((pos, end), plain.len() - start));
            }
            terms.retain(|&(term, phonetic)| {
                if term.is_empty() || mode > 0 && !phonetic {
                    return false;
                }
                let mut missing = true;
                for (offset, s) in plain.match_indices(term) {
                    spans.push((map[offset].0, map[offset + s.len() - 1].1));
                    missing = false;
                }
                missing
            });
        }
        spans.sort_unstable();
        spans.dedup();
        spans
    }
}

#[cfg(test)]
pub(super) fn highlights(query: &str, text: &str, path: bool) -> Vec<(usize, usize)> {
    Highlights::new(query).spans(text, path)
}

#[test]
fn highlight_utf8_and_pinyin() {
    let text = "😀实验数据.xlsx";
    let spans = highlights("sysj 实验 数据", text, false);
    let parts: Vec<_> = spans.iter().map(|&(a, b)| &text[a..b]).collect();
    assert_eq!(parts, ["实验", "实验数据", "数据"]);
    assert_eq!(
        highlights("sysj -数据", "😀实验数据.xlsx", false),
        vec![(4, 16)]
    );
    assert_eq!(highlights("path:论文 报告", "D:\\论文", true), vec![(3, 9)]);
    assert_eq!(highlights("报告 !旧", "旧报告", false), vec![(3, 9)]);
}
