//! Immutable batches share directory paths and one UTF-8 arena. Results are
//! small references into the same batch, so selections survive index changes.
use super::*;
use std::borrow::Cow;

// A block has at most WIDTH large sizes. Reserve that many codes below the
// folder sentinel and keep exact 64-bit values only for the exceptional rows.
const LARGE: u32 = u32::MAX - WIDTH as u32;
const CASED: u8 = 254;
const WIDE: u8 = 255;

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
    modified: [u8; 8],
    bytes: u32,
    start: u16,
    parent: u16,
    // Four byte lengths, or a tagged reference to a case mask or wide lengths.
    spans: [u8; 4],
}
// Directory listings often visit adjacent paths with long common prefixes.
// Each suffix references one complete base in this block, never another suffix.
// The original path can be read in two slices regardless of directory depth.
struct Dir {
    start: u32,
    end: u32,
    base: u16,
    shared: u16,
}
#[derive(Default)]
struct Directories {
    text: String,
    rows: Vec<Dir>,
    raw: Vec<Box<Path>>,
    base: Option<u16>,
}
#[derive(Clone, Copy)]
pub(super) struct Folder<'a> {
    pool: &'a Directories,
    row: &'a Dir,
}
impl Directories {
    fn get(&self, id: u16) -> Folder<'_> {
        Folder {
            pool: self,
            row: &self.rows[id as usize],
        }
    }
    fn literal(&self, row: &Dir) -> &str {
        &self.text[row.start as usize..row.end as usize]
    }
    fn add(&mut self, path: &Path) -> u16 {
        // A block holds at most WIDTH distinct parents and at most WIDTH
        // Windows paths of 32K UTF-16 units, so all offsets fit in u32.
        let id = self.rows.len() as u16;
        let Some(s) = path.to_str() else {
            let pos = self.raw.len() as u32;
            self.raw.push(path.into());
            self.rows.push(Dir {
                start: pos,
                end: pos,
                base: u16::MAX,
                shared: 0,
            });
            return id;
        };
        let mut shared = 0;
        if let Some(base) = self.base {
            let prefix = self.literal(&self.rows[base as usize]);
            shared = prefix
                .bytes()
                .zip(s.bytes())
                .take_while(|(a, b)| a == b)
                .count()
                .min(u16::MAX as usize);
            while !s.is_char_boundary(shared) {
                shared -= 1;
            }
        }
        // Anchor a new cluster when the old prefix no longer covers half.
        if shared == 0 || shared * 2 < s.len() {
            self.base = Some(id);
            shared = 0;
        }
        let start = self.text.len() as u32;
        self.text.push_str(&s[shared..]);
        self.rows.push(Dir {
            start,
            end: self.text.len() as u32,
            base: self.base.unwrap(),
            shared: shared as u16,
        });
        id
    }
}
impl<'a> Folder<'a> {
    pub(super) fn id(self) -> *const () {
        std::ptr::from_ref(self.row).cast()
    }
    fn parts(self) -> Option<(&'a str, &'a str)> {
        let base = self.pool.rows.get(self.row.base as usize)?;
        Some((
            &self.pool.literal(base)[..self.row.shared as usize],
            self.pool.literal(self.row),
        ))
    }
    fn raw(self) -> &'a Path {
        &self.pool.raw[self.row.start as usize]
    }
    fn matches(self, path: &Path) -> bool {
        let Some((head, tail)) = self.parts() else {
            return self.raw().as_os_str() == path.as_os_str();
        };
        path.as_os_str()
            .as_encoded_bytes()
            .strip_prefix(head.as_bytes())
            == Some(tail.as_bytes())
    }
    pub(super) fn in_buffer<'b>(self, buf: &'b mut PathBuf) -> &'b Path
    where
        'a: 'b,
    {
        match self.parts() {
            None => self.raw(),
            Some(("", tail)) => Path::new(tail),
            Some((head, tail)) => {
                buf.clear();
                buf.as_mut_os_string().push(head);
                buf.as_mut_os_string().push(tail);
                buf.as_path()
            }
        }
    }
    pub(super) fn path(self) -> Cow<'a, Path> {
        match self.parts() {
            None => Cow::Borrowed(self.raw()),
            Some(("", tail)) => Cow::Borrowed(Path::new(tail)),
            Some((head, tail)) => Cow::Owned(PathBuf::from([head, tail].concat())),
        }
    }
}

// Each worker expands and folds at most one path per group of siblings.
#[derive(Default)]
pub(super) struct FolderKey {
    last: Option<*const ()>,
    text: String,
}
impl FolderKey {
    pub(super) fn get(&mut self, folder: Folder<'_>) -> &str {
        if self.last != Some(folder.id()) {
            self.last = Some(folder.id());
            self.text.clear();
            if let Some((head, tail)) = folder.parts() {
                self.text.push_str(head);
                self.text.push_str(tail);
            } else {
                self.text.push_str(&folder.raw().to_string_lossy());
            }
            if self.text.is_ascii() && !self.text.contains('/') {
                self.text.make_ascii_lowercase();
            } else {
                self.text = normalize(&self.text).replace('/', "\\");
            }
        }
        &self.text
    }
}
#[derive(Default)]
pub struct Block {
    rows: Vec<Row>,
    parents: Directories,
    large: Vec<u64>,
    cases: Vec<u8>,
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
            .rows
            .last()
            .map(|r| r.parent)
            .filter(|&id| self.parents.get(id).matches(parent))
            .unwrap_or_else(|| self.parents.add(parent));
        let lengths = [name.len(), lower.len(), roman.len(), initials.len()];
        // For ASCII names with capitals the folded spelling is the search
        // key. One bit per byte recovers the exact filename on demand.
        let masked = !lower.is_empty() && name.len() <= 255 && name.is_ascii();
        let spans = if masked {
            // At most 32 mask bytes per row, 512 rows per block.
            let [a, b] = (self.cases.len() as u16).to_le_bytes();
            for chunk in name.as_bytes().chunks(8) {
                let mut bits = 0;
                for (i, c) in chunk.iter().enumerate() {
                    bits |= u8::from(c.is_ascii_uppercase()) << i;
                }
                self.cases.push(bits);
            }
            [CASED, name.len() as u8, a, b]
        } else if lengths[0] < CASED as usize && lengths.iter().all(|n| *n <= 255) {
            lengths.map(|n| n as u8)
        } else {
            let [a, b] = (self.wide.len() as u16).to_le_bytes();
            self.wide.push(lengths.map(|n| n as u16));
            [WIDE, a, b, 0]
        };
        self.rows.push(Row {
            start: self.text.len() as u16,
            parent: parent_id,
            spans,
            modified: modified.to_ne_bytes(),
            bytes: if dir {
                u32::MAX
            } else if size < u64::from(LARGE) {
                size as u32
            } else {
                self.large.push(size);
                LARGE + self.large.len() as u32 - 1
            },
        });
        if !masked {
            self.text.push_str(name);
        }
        for part in [lower.as_str(), roman.as_str(), initials.as_str()] {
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
        self.parents.text.shrink_to_fit();
        self.parents.rows.shrink_to_fit();
        self.cases.shrink_to_fit();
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
    fn siblings(&self) -> impl Iterator<Item = (Folder<'_>, std::ops::Range<usize>)> {
        let mut slot = self.slots.start;
        self.block.rows[self.slots.clone()]
            .chunk_by(|a, b| a.parent == b.parent)
            .map(move |group| {
                let start = slot;
                slot += group.len();
                (self.block.parents.get(group[0].parent), start..slot)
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
    pub(super) fn groups(&self, mut add: impl FnMut(&Path, std::ops::Range<usize>)) {
        let mut buffer = PathBuf::new();
        for (n, r) in self.runs.iter().enumerate() {
            for (parent, slots) in r.siblings() {
                add(
                    parent.in_buffer(&mut buffer),
                    n * WIDTH + slots.start..n * WIDTH + slots.end,
                );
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
        finder: Option<&memchr::memmem::Finder<'_>>,
        parent: Option<&str>,
        cancelled: &impl Fn() -> bool,
        mut visit: impl FnMut(usize, Record<&Block>),
    ) -> bool {
        let mut folder = FolderKey::default();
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
                    if folder.get(dir).contains(needle) {
                        slots.for_each(&mut emit);
                    }
                }
                continue;
            }
            if let Some(find) = finder {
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
            Some(&memchr::memmem::Finder::new(term.as_bytes())),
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
    pub(crate) fn same_target(&self, other: &Self) -> bool {
        self.kind() == other.kind() && self.path() == other.path()
    }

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
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.slot == other.slot && Arc::ptr_eq(&self.block, &other.block)
    }
}
impl<B: std::ops::Deref<Target = Block>> Record<B> {
    fn row(&self) -> &Row {
        &self.block.rows[self.slot]
    }
    pub fn modified(&self) -> u64 {
        u64::from_ne_bytes(self.row().modified)
    }
    pub fn size(&self) -> Option<u64> {
        let n = self.row().bytes;
        match n {
            u32::MAX => None,
            LARGE.. => Some(self.block.large[(n - LARGE) as usize]),
            _ => Some(u64::from(n)),
        }
    }
    pub(super) fn folder(&self) -> Folder<'_> {
        self.block.parents.get(self.row().parent)
    }
    pub fn parent(&self) -> Cow<'_, Path> {
        self.folder().path()
    }
    pub fn path(&self) -> PathBuf {
        if let Some((_, _, path)) = &self.block.custom {
            return path.clone();
        }
        self.parent().join(self.name().as_ref())
    }
    #[inline]
    fn spans(&self, r: &Row) -> [usize; 4] {
        if let [CASED, n, _, _] = r.spans {
            [n as usize, 0, 0, 0]
        } else if let [WIDE, a, b, _] = r.spans {
            self.block.wide[u16::from_le_bytes([a, b]) as usize].map(usize::from)
        } else {
            r.spans.map(usize::from)
        }
    }
    // Original spelling except that ASCII capitals may already be folded.
    // Case-insensitive checks of extension boundaries need no reconstruction.
    pub(super) fn spelling(&self) -> &str {
        let r = self.row();
        &self.block.text[r.start as usize..][..self.spans(r)[0]]
    }
    // Bulk comparisons and snapshot writes reuse the caller's small buffer.
    pub(super) fn name_in<'a>(&'a self, buf: &'a mut [u8; 255]) -> &'a str {
        let key = self.spelling();
        let [CASED, _, a, b] = self.row().spans else {
            return key;
        };
        let bits = &self.block.cases[u16::from_le_bytes([a, b]) as usize..];
        let bytes = &mut buf[..key.len()];
        bytes.copy_from_slice(key.as_bytes());
        for (chunk, &mask) in bytes.chunks_mut(8).zip(bits) {
            let mut ones = mask;
            while ones != 0 {
                chunk[ones.trailing_zeros() as usize].make_ascii_uppercase();
                ones &= ones - 1;
            }
        }
        std::str::from_utf8(bytes).unwrap()
    }
    pub fn name(&self) -> Cow<'_, str> {
        if self.row().spans[0] == CASED {
            Cow::Owned(self.name_in(&mut [0; 255]).to_owned())
        } else {
            Cow::Borrowed(self.spelling())
        }
    }
    pub fn title(&self) -> Cow<'_, str> {
        if let Some((title, _, _)) = &self.block.custom {
            return Cow::Borrowed(title);
        }
        let mut name = self.name();
        if self.size().is_some()
            && name
                .as_bytes()
                .last_chunk::<4>()
                .is_some_and(|tail| tail.eq_ignore_ascii_case(b".lnk"))
        {
            let len = name.len() - 4;
            match &mut name {
                Cow::Borrowed(s) => *s = &s[..len],
                Cow::Owned(s) => s.truncate(len),
            }
        }
        name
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
        if self.spelling().chars().any(|c| syntax::narrow(c) != c) {
            self.spelling().to_lowercase().contains(phrase)
        } else {
            self.lower().contains(phrase)
        }
    }
    #[cfg(test)]
    pub(super) fn score(&self, q: &str) -> Option<u8> {
        self.score_by(q, |s| s.contains(q))
    }
    pub(super) fn score_by(&self, q: &str, contains: impl Fn(&str) -> bool) -> Option<u8> {
        let (lower, roman, initials) = self.keys();
        if lower == q {
            Some(0)
        } else if lower.starts_with(q) {
            Some(1)
        } else if initials == q || roman == q {
            Some(2)
        } else if contains(lower) {
            Some(3)
        } else if !roman.is_empty() && (contains(initials) || contains(roman)) {
            Some(4)
        } else {
            None
        }
    }
}

#[test]
fn wide_keys_and_arena_rollover() {
    assert_eq!(size_of::<Row>(), 20);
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

#[test]
fn case_masks_and_exact_metadata_survive_full_blocks() {
    let parent = Path::new(r"D:\Test\资料");
    let mut table = Table::default();
    let mut block = Block::default();
    let lengths = [1, 7, 8, 9, 15, 16, 17, 253, 254, 255, 256];
    let name = |n: usize| "aBcDefGH".repeat(n.div_ceil(8))[..n].to_owned();
    for i in 0..WIDTH * 2 {
        let size = u64::from(LARGE) + i as u64;
        block.push_name(
            &mut table,
            parent,
            &name(lengths[i % lengths.len()]),
            false,
            !size,
            size,
        );
    }
    block.finish(&mut table);
    for (i, hit) in table.iter().enumerate() {
        let size = u64::from(LARGE) + i as u64;
        let original = name(lengths[i % lengths.len()]);
        assert_eq!(hit.size(), Some(size));
        assert_eq!(hit.modified(), !size);
        assert_eq!(hit.name(), original);
        assert_eq!(hit.path(), parent.join(&original));
        assert_eq!(hit.lower(), original.to_ascii_lowercase());
        assert_eq!(hit.score(&original.to_ascii_lowercase()), Some(0));
    }
    let max_small = u64::from(LARGE) - 1;
    let link = Hit::new(parent.join("MiXeD.LNK"), false, 0, max_small);
    assert_eq!(link.size(), Some(max_small));
    assert_eq!(link.title(), "MiXeD");
    assert_eq!(link.kind(), Kind::Application);
    assert_eq!(Hit::new(parent.join("TEST"), true, 0, 1).size(), None);
}

#[test]
fn path_key_updates_between_siblings_and_folders() {
    let mut key = FolderKey::default();
    let mut block = Block::default();
    let mut table = Table::default();
    for dir in [
        r"C:\Mixed\A",
        r"C:\Mixed\A",
        "D:/Ｄｅｍｏ/文档",
        r"C:\Mixed\B",
        r"C:\Mixed\A",
    ] {
        block.push_name(&mut table, Path::new(dir), "File.TXT", false, 0, 1);
    }
    block.finish(&mut table);
    for hit in table.iter() {
        let expected = normalize(&hit.parent().to_string_lossy()).replace('/', "\\");
        assert_eq!(key.get(hit.folder()), expected);
        assert_eq!(key.get(hit.folder()), expected);
    }
}

#[test]
fn directory_prefixes_preserve_exact_os_paths() {
    use std::os::windows::ffi::OsStringExt;
    let raw = std::ffi::OsString::from_wide(&[68, 58, 92, 0xd800]);
    let paths = [
        Path::new(r"D:\research\data\实测一"),
        Path::new(r"D:\research\data\实测二"),
        Path::new(r"D:\research\data"),
        Path::new(&raw),
        Path::new(r"D:\research\data\实测一"),
        Path::new(r"E:\elsewhere"),
        Path::new(""),
    ];
    let mut pool = Directories::default();
    for path in paths {
        pool.add(path);
    }
    let mut buf = PathBuf::new();
    assert!(pool.rows[1].shared > 0);
    for (i, path) in paths.into_iter().enumerate() {
        let dir = pool.get(i as u16);
        assert!(dir.matches(path));
        assert_eq!(dir.path().as_os_str(), path.as_os_str());
        assert_eq!(dir.in_buffer(&mut buf).as_os_str(), path.as_os_str());
    }
}
