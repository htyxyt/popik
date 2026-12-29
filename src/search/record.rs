//! Immutable batches share directory paths and one UTF-8 arena. Results are
//! small references into the same batch, so selections survive index changes.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Folder,
    File,
    Application,
    Command,
}

#[derive(Clone)]
pub struct Record<B> {
    block: B,
    slot: usize,
}
pub type Hit = Record<Arc<Block>>;
#[cfg(test)]
pub(super) type Entry = Hit;

struct Row {
    modified: u64,
    bytes: u64,
    start: u16,
    parent: u16,
    // Four byte lengths in the common case. 255 in the first byte
    // points into the sparse wide table for long UTF-8 or pinyin keys.
    spans: [u8; 4],
}
struct Parent {
    path: Box<Path>,
    folded: Box<str>,
}
#[derive(Default)]
pub struct Block {
    rows: Vec<Row>,
    parents: Vec<Parent>,
    text: String,
    wide: Vec<[u16; 4]>,
    scratch: [String; 3],
    custom: Option<(String, Kind, PathBuf)>,
}

impl Block {
    pub fn push(&mut self, out: &mut Table, path: &Path, dir: bool, modified: u64, size: u64) {
        let parent = path.parent().unwrap_or(Path::new(""));
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.push_name(out, parent, &name, dir, modified, size);
    }
    pub fn push_name(
        &mut self,
        out: &mut Table,
        parent: &Path,
        name: &str,
        dir: bool,
        modified: u64,
        size: u64,
    ) {
        let mut tmp = std::mem::take(&mut self.scratch);
        let [lower, roman, initials] = &mut tmp;
        lower.clear();
        roman.clear();
        initials.clear();
        if name.is_ascii() {
            if name.bytes().any(|b| b.is_ascii_uppercase()) {
                lower.push_str(name);
                lower.make_ascii_lowercase();
            }
        } else {
            lower.extend(
                name.chars()
                    .map(syntax::narrow)
                    .flat_map(char::to_lowercase),
            );
            for c in lower.chars() {
                if let Some(p) = c.to_pinyin() {
                    roman.push_str(p.plain());
                    initials.push(p.plain().as_bytes()[0] as char);
                } else {
                    roman.push(c);
                    initials.push(c);
                }
            }
            if roman == lower {
                roman.clear();
                initials.clear();
            }
        }
        if name == lower.as_str() {
            lower.clear();
        }
        // Windows filesystem component lengths fit the u16 byte fields.
        if [name.len(), lower.len(), roman.len(), initials.len()]
            .into_iter()
            .any(|n| n > u16::MAX as usize)
        {
            return;
        }
        if self.text.len() > u16::MAX as usize {
            self.finish(out);
        }
        let parent_id = self
            .parents
            .iter()
            .rposition(|p| p.path.as_os_str() == parent.as_os_str())
            .unwrap_or_else(|| {
                self.parents.push(Parent {
                    path: parent.into(),
                    folded: normalize(&parent.to_string_lossy())
                        .replace('/', "\\")
                        .into_boxed_str(),
                });
                self.parents.len() - 1
            });
        let lengths = [name.len(), lower.len(), roman.len(), initials.len()];
        let spans = if lengths[0] < 255 && lengths.iter().all(|n| *n <= 255) {
            lengths.map(|n| n as u8)
        } else {
            let [a, b] = (self.wide.len() as u16).to_le_bytes();
            self.wide.push(lengths.map(|n| n as u16));
            [255, a, b, 0]
        };
        self.rows.push(Row {
            start: self.text.len() as u16,
            parent: parent_id as u16,
            spans,
            modified,
            bytes: if dir { u64::MAX } else { size },
        });
        for part in [name, lower.as_str(), roman.as_str(), initials.as_str()] {
            self.text.push_str(part)
        }
        self.scratch = tmp;
        if self.rows.len() == WIDTH {
            self.finish(out)
        }
    }
    pub fn finish(&mut self, out: &mut Table) {
        if self.rows.is_empty() {
            return;
        }
        self.text.shrink_to_fit();
        self.rows.shrink_to_fit();
        self.parents.shrink_to_fit();
        let scratch = std::mem::take(&mut self.scratch);
        let block = Arc::new(std::mem::take(self));
        self.scratch = scratch;
        out.len += block.rows.len();
        out.runs.push(Run {
            slots: 0..block.rows.len(),
            block,
        });
    }
}

// One reference per contiguous run, not per file. IDs encode (run, slot)
// inside one immutable snapshot only. Splitting a run preserves row order.
const WIDTH: usize = 512;
#[derive(Clone)]
struct Run {
    block: Arc<Block>,
    slots: std::ops::Range<usize>,
}
impl Run {
    fn siblings(&self) -> impl Iterator<Item = (&Parent, std::ops::Range<usize>)> {
        let mut slot = self.slots.start;
        self.block.rows[self.slots.clone()]
            .chunk_by(|a, b| a.parent == b.parent)
            .map(move |group| {
                let start = slot;
                slot += group.len();
                (&self.block.parents[group[0].parent as usize], start..slot)
            })
    }
}

#[derive(Default, Clone)]
pub struct Table {
    runs: Vec<Run>,
    len: usize,
}
impl Table {
    pub(super) fn len(&self) -> usize {
        self.len
    }
    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub(super) fn append(&mut self, mut next: Self) {
        self.len += next.len;
        self.runs.append(&mut next.runs);
    }
    pub(super) fn view(&self, id: usize) -> Record<&Block> {
        Record {
            block: &self.runs[id / WIDTH].block,
            slot: id % WIDTH,
        }
    }
    pub(super) fn hit(&self, id: usize) -> Hit {
        Hit {
            block: self.runs[id / WIDTH].block.clone(),
            slot: id % WIDTH,
        }
    }
    pub(super) fn iter(&self) -> impl Iterator<Item = Record<&Block>> + Clone {
        self.runs.iter().flat_map(|r| {
            r.slots.clone().map(|slot| Record {
                block: r.block.as_ref(),
                slot,
            })
        })
    }
    pub(super) fn groups<'a>(&'a self, mut add: impl FnMut(&'a Path, std::ops::Range<usize>)) {
        for (n, r) in self.runs.iter().enumerate() {
            for (parent, slots) in r.siblings() {
                add(&parent.path, n * WIDTH + slots.start..n * WIDTH + slots.end);
            }
        }
    }
    pub(super) fn retain(&mut self, mut keep: impl FnMut(Record<&Block>) -> bool) {
        let mut next = Vec::with_capacity(self.runs.len());
        for r in self.runs.drain(..) {
            let mut start = r.slots.start;
            for slot in r.slots.clone() {
                if !keep(Record {
                    block: &*r.block,
                    slot,
                }) {
                    if start < slot {
                        next.push(Run {
                            block: r.block.clone(),
                            slots: start..slot,
                        });
                    }
                    self.len -= 1;
                    start = slot + 1;
                }
            }
            if start < r.slots.end {
                next.push(Run {
                    block: r.block,
                    slots: start..r.slots.end,
                });
            }
        }
        self.runs = next;
    }

    #[cfg(test)]
    pub(super) fn from_hits(rows: &[Hit]) -> Self {
        let runs = rows
            .chunk_by(|a, b| Arc::ptr_eq(&a.block, &b.block) && a.slot + 1 == b.slot)
            .map(|slice| Run {
                block: slice[0].block.clone(),
                slots: slice[0].slot..slice[0].slot + slice.len(),
            })
            .collect();
        Self {
            runs,
            len: rows.len(),
        }
    }
    #[cfg(test)]
    pub(super) fn owned(&self) -> Vec<Hit> {
        self.runs
            .iter()
            .flat_map(|r| {
                r.slots.clone().map(|slot| Hit {
                    block: r.block.clone(),
                    slot,
                })
            })
            .collect()
    }
    // Matches in gaps and across field boundaries are harmless. The caller
    // checks the complete expression on each candidate.
    pub(super) fn partitions(&self) -> usize {
        self.runs.len()
    }
    pub(super) fn scan(
        &self,
        range: std::ops::Range<usize>,
        word: Option<&str>,
        parent: Option<&str>,
        cancelled: &impl Fn() -> bool,
        mut visit: impl FnMut(usize, Record<&Block>),
    ) -> bool {
        let finder = word.map(|s| memchr::memmem::Finder::new(s.as_bytes()));
        let base = range.start;
        for (relative, run) in self.runs[range].iter().enumerate() {
            let n = base + relative;
            if cancelled() {
                return false;
            }
            let block = &*run.block;
            let mut i = run.slots.start;
            let end = run.slots.end;
            let mut matches = 0;
            let mut emit = |slot| visit(n * WIDTH + slot, Record { block, slot });
            if let Some(needle) = parent {
                for (dir, slots) in run.siblings() {
                    if dir.folded.contains(needle) {
                        slots.for_each(&mut emit);
                    }
                }
                continue;
            }
            if let Some(find) = &finder {
                let limit = block
                    .rows
                    .get(end)
                    .map_or(block.text.len(), |r| r.start as usize);
                while end - i >= 12 && (matches < 8 || i - run.slots.start >= 3 * matches) {
                    let start = block.rows[i].start as usize;
                    let Some(offset) = find.find(&block.text.as_bytes()[start..limit]) else {
                        i = end;
                        break;
                    };
                    i += block.rows[i + 1..end]
                        .partition_point(|row| row.start as usize <= start + offset);
                    matches += 1;
                    emit(i);
                    i += 1;
                }
            }
            for slot in i..end {
                emit(slot)
            }
        }
        true
    }
}

#[test]
fn arena_filter_matches_full_scan_with_holes_and_boundaries() {
    let mut b = Block::default();
    let mut rows = Table::default();
    for i in 0..1973 {
        b.push_name(
            &mut rows,
            Path::new(r"C:\index"),
            &format!("A{i}aa传感器-B{i}.txt"),
            false,
            i,
            0,
        );
    }
    b.finish(&mut rows);
    let mut rows = rows.owned();
    rows.retain(|h| !h.modified().is_multiple_of(7));
    rows.swap(2, 1089);
    for term in [
        "a", "aa", "aa传", "cgq", "感器", "013", "123", "txt", "txta", "器-b", "notfound",
    ] {
        let want: Vec<_> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, h)| h.score(term).map(|_| i))
            .collect();
        let mut actual = Vec::new();
        let table = Table::from_hits(&rows);
        table.scan(
            0..table.partitions(),
            Some(term),
            None,
            &|| false,
            |_, h| {
                if h.score(term).is_some() {
                    actual.push(h.modified());
                }
            },
        );
        let want: Vec<_> = want.into_iter().map(|i| rows[i].modified()).collect();
        assert_eq!(actual, want);
    }
}

impl Hit {
    pub(crate) fn new(path: PathBuf, dir: bool, modified: u64, size: u64) -> Self {
        let mut out = Table::default();
        let mut block = Block::default();
        block.push(&mut out, &path, dir, modified, size);
        block.finish(&mut out);
        out.hit(0)
    }
    pub(crate) fn special(path: &Path, title: String, kind: Kind) -> Self {
        let mut hit = Self::new(path.to_owned(), kind == Kind::Folder, 0, 0);
        Arc::get_mut(&mut hit.block).unwrap().custom = Some((title, kind, path.to_owned()));
        hit
    }
    #[cfg(test)]
    pub(super) fn same(&self, other: &Self) -> bool {
        self.slot == other.slot && Arc::ptr_eq(&self.block, &other.block)
    }
}
impl<B: std::ops::Deref<Target = Block>> Record<B> {
    fn row(&self) -> &Row {
        &self.block.rows[self.slot]
    }
    pub fn modified(&self) -> u64 {
        self.row().modified
    }
    pub fn size(&self) -> Option<u64> {
        let n = self.row().bytes;
        (n != u64::MAX).then_some(n)
    }
    pub fn parent(&self) -> &Path {
        &self.block.parents[self.row().parent as usize].path
    }
    pub(super) fn folded_parent(&self) -> &str {
        &self.block.parents[self.row().parent as usize].folded
    }
    pub fn path(&self) -> PathBuf {
        if let Some((_, _, path)) = &self.block.custom {
            return path.clone();
        }
        self.parent().join(self.name())
    }
    #[inline]
    fn spans(&self, r: &Row) -> [usize; 4] {
        if let [255, a, b, _] = r.spans {
            self.block.wide[u16::from_le_bytes([a, b]) as usize].map(usize::from)
        } else {
            r.spans.map(usize::from)
        }
    }
    pub fn name(&self) -> &str {
        let r = self.row();
        &self.block.text[r.start as usize..][..self.spans(r)[0]]
    }
    pub fn title(&self) -> &str {
        if let Some((title, _, _)) = &self.block.custom {
            return title;
        }
        let name = self.name();
        if self.size().is_some()
            && name
                .as_bytes()
                .last_chunk::<4>()
                .is_some_and(|tail| tail.eq_ignore_ascii_case(b".lnk"))
        {
            &name[..name.len() - 4]
        } else {
            name
        }
    }
    pub fn kind(&self) -> Kind {
        if let Some((_, k, _)) = &self.block.custom {
            return *k;
        }
        if self.size().is_none() {
            Kind::Folder
        } else if self.lower().ends_with(".exe") || self.lower().ends_with(".lnk") {
            Kind::Application
        } else {
            Kind::File
        }
    }
    #[inline]
    fn keys(&self) -> (&str, &str, &str) {
        let r = self.row();
        let [n, l, p, i] = self.spans(r);
        let text = &self.block.text[r.start as usize..];
        let lower = if l == 0 { &text[..n] } else { &text[n..n + l] };
        let rest = &text[n + l..];
        (lower, &rest[..p], &rest[p..p + i])
    }
    pub(super) fn lower(&self) -> &str {
        self.keys().0
    }
    #[cfg(test)]
    pub(super) fn initials(&self) -> &str {
        self.keys().2
    }
    pub(super) fn contains_literal(&self, phrase: &str) -> bool {
        if self.name().chars().any(|c| syntax::narrow(c) != c) {
            self.name().to_lowercase().contains(phrase)
        } else {
            self.lower().contains(phrase)
        }
    }
    pub(super) fn score(&self, q: &str) -> Option<u8> {
        let (lower, roman, initials) = self.keys();
        if lower == q {
            Some(0)
        } else if lower.starts_with(q) {
            Some(1)
        } else if initials == q || roman == q {
            Some(2)
        } else if lower.contains(q) {
            Some(3)
        } else if !roman.is_empty() && (initials.contains(q) || roman.contains(q)) {
            Some(4)
        } else {
            None
        }
    }
}

#[test]
fn wide_keys_and_arena_rollover() {
    assert_eq!(size_of::<Row>(), 24);
    let mut b = Block::default();
    let mut rows = Table::default();
    let parent = Path::new(r"C:\索引");
    for i in 0..1500 {
        let name = format!("{}-{i}.TXT", "长".repeat(200));
        b.push_name(&mut rows, parent, &name, false, i, u64::from(u32::MAX) + i);
        b.push_name(&mut rows, parent, &"a".repeat(255), false, i, i);
    }
    b.finish(&mut rows);
    let rows = rows.owned();
    assert_eq!(rows.len(), 3000);
    for (i, pair) in rows.as_chunks::<2>().0.iter().enumerate() {
        assert_eq!(pair[0].name(), format!("{}-{i}.TXT", "长".repeat(200)));
        assert_eq!(pair[0].size(), Some(u64::from(u32::MAX) + i as u64));
        assert_eq!(pair[0].initials().len(), 200 + format!("-{i}.txt").len());
        assert_eq!(pair[1].lower(), "a".repeat(255));
    }
}
