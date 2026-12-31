//! Bounded lookahead. Only the scanner queues children and builds rows,
//! preserving breadth-first tie order even if a later directory opens first.
use super::*;
use std::io;

const MAX_HELPERS: usize = 2;
const BATCH: usize = 4;
const PREVIEW: usize = 24;
type Items = std::iter::Chain<std::vec::IntoIter<io::Result<fs::DirEntry>>, fs::ReadDir>;
type Opened = (PathBuf, io::Result<Items>);

fn open(path: PathBuf, limit: usize) -> Opened {
    let items = fs::read_dir(&path).map(|mut rest| {
        // Consume short listings (including empty ones) on the helper.
        // Preserve errors and stream the tail of large directories in place.
        let first: Vec<_> = rest.by_ref().take(limit).collect();
        first.into_iter().chain(rest)
    });
    (path, items)
}

struct Lane {
    tasks: mpsc::Sender<Vec<PathBuf>>,
    results: mpsc::Receiver<Opened>,
}

#[derive(Default)]
pub(super) struct Openers {
    lanes: Vec<Lane>,
    pending: usize,
    receive: usize,
}

impl Openers {
    pub(super) fn start<'s>(scope: &'s thread::Scope<'s, '_>) -> Self {
        let helpers = match thread::available_parallelism().map(|n| n.get()) {
            Err(_) | Ok(0..=1) => 0,
            Ok(2..=3) => 1,
            Ok(_) => MAX_HELPERS,
        };
        Self::with_helpers(scope, helpers)
    }

    fn with_helpers<'s>(scope: &'s thread::Scope<'s, '_>, helpers: usize) -> Self {
        let mut readers = Self::default();
        for _ in 0..helpers {
            let (tasks, input) = mpsc::channel::<Vec<PathBuf>>();
            let (output, results) = mpsc::channel();
            let worker = thread::Builder::new().spawn_scoped(scope, move || {
                for batch in input {
                    for path in batch {
                        if output.send(open(path, PREVIEW)).is_err() {
                            return;
                        }
                    }
                }
            });
            if worker.is_err() {
                break;
            }
            readers.lanes.push(Lane { tasks, results });
        }
        readers
    }

    pub(super) fn next(&mut self, dirs: &mut VecDeque<PathBuf>) -> Option<Opened> {
        let n = self.lanes.len();
        if self.receive != 0 {
            let lane = &self.lanes[n - self.receive];
            self.receive -= 1;
            return Some(lane.results.recv().unwrap());
        }
        if n != 0 && self.pending == 0 && dirs.len() > n {
            // Each round leaves one path on this thread, then takes one per
            // helper. The retained paths stay ahead of newly found children.
            self.pending = (dirs.len() / (n + 1)).min(BATCH);
            let mut batches = [const { Vec::new() }; MAX_HELPERS];
            for i in 1..=self.pending {
                for batch in &mut batches[..n] {
                    batch.push(dirs.remove(i).unwrap());
                }
            }
            for (lane, batch) in self.lanes.iter().zip(batches) {
                lane.tasks.send(batch).unwrap();
            }
        }
        if self.pending > 0 {
            self.receive = n;
            self.pending -= 1;
        }
        Some(open(dirs.pop_front()?, 0))
    }
}

#[test]
fn opening_order_survives_queue_growth_and_errors() {
    for helpers in 0..=MAX_HELPERS {
        thread::scope(|scope| {
            let mut openers = Openers::with_helpers(scope, helpers);
            let paths = [
                "src",
                "src/search",
                "src/ui",
                "Cargo.toml",
                "src/search/index",
            ];
            for n in 1..=2 * BATCH * (helpers + 1) + 1 {
                let mut dirs: VecDeque<_> =
                    paths.iter().cycle().take(n).map(PathBuf::from).collect();
                let mut expected = dirs.clone();
                while let Some((path, result)) = openers.next(&mut dirs) {
                    assert_eq!(Some(&path), expected.pop_front().as_ref());
                    assert_eq!(result.is_ok(), path.is_dir());
                    if path == Path::new("src") {
                        dirs.push_back("src/ui/render".into());
                        expected.push_back("src/ui/render".into());
                    }
                }
                assert!(expected.is_empty());
            }
            // Dropping the queue with pending jobs must also shut the helper down.
            let mut dirs = VecDeque::from(paths.map(PathBuf::from));
            assert!(openers.next(&mut dirs).is_some());
        });
    }
}

#[test]
fn buffered_listings_keep_the_first_and_remaining_entries() {
    let root = std::env::temp_dir().join(format!("popik-head-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let mut files = Vec::new();
    for count in [0, 1, PREVIEW - 1, PREVIEW, PREVIEW + 1, 3 * PREVIEW] {
        while files.len() < count {
            let path = root.join(format!("数据-{}.txt", files.len()));
            fs::File::create_new(&path).unwrap();
            files.push(path);
        }
        let names = |rows: Items| rows.map(|r| r.unwrap().file_name()).collect::<Vec<_>>();
        let direct = names(open(root.clone(), 0).1.unwrap());
        assert_eq!(direct.len(), count);
        assert_eq!(names(open(root.clone(), PREVIEW).1.unwrap()), direct);
    }
    for path in files {
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(root).unwrap();
}
