//! Bounded lookahead for the first walk. Only the scanner consumes entries,
//! queues children and builds rows, preserving breadth-first tie order.
use super::*;

type Opened = (PathBuf, std::io::Result<fs::ReadDir>);

struct Lane {
    tasks: mpsc::Sender<Vec<PathBuf>>,
    results: mpsc::Receiver<Opened>,
}

#[derive(Default)]
pub(super) struct Openers {
    lane: Option<Lane>,
    pending: usize,
    receive: bool,
}

impl Openers {
    pub(super) fn start<'s>(scope: &'s thread::Scope<'s, '_>) -> Self {
        if !thread::available_parallelism().is_ok_and(|n| n.get() >= 2) {
            return Self::default();
        }
        let (tasks, input) = mpsc::channel::<Vec<PathBuf>>();
        let (output, results) = mpsc::channel();
        let worker = thread::Builder::new().spawn_scoped(scope, move || {
            for batch in input {
                for path in batch {
                    let opened = fs::read_dir(&path);
                    if output.send((path, opened)).is_err() {
                        return;
                    }
                }
            }
        });
        Self {
            lane: worker.ok().map(|_| Lane { tasks, results }),
            ..Default::default()
        }
    }

    pub(super) fn next(&mut self, dirs: &mut VecDeque<PathBuf>) -> Option<Opened> {
        if let Some(lane) = &self.lane {
            if self.receive {
                self.receive = false;
                self.pending -= 1;
                return Some(lane.results.recv().unwrap());
            }
            // Keep odd positions on this thread, offload at most four even ones.
            if self.pending == 0 && dirs.len() >= 2 {
                self.pending = (dirs.len() / 2).min(4);
                let batch = (1..=self.pending)
                    .map(|i| dirs.remove(i).unwrap())
                    .collect();
                lane.tasks.send(batch).unwrap();
            }
            self.receive = self.pending > 0;
        }
        let path = dirs.pop_front()?;
        let opened = fs::read_dir(&path);
        Some((path, opened))
    }
}

#[test]
fn opening_order_survives_queue_growth_and_errors() {
    thread::scope(|scope| {
        let mut openers = Openers::start(scope);
        let paths = [
            "src",
            "src/search",
            "src/ui",
            "Cargo.toml",
            "src/search/index",
        ];
        for n in 1..=13 {
            let mut dirs: VecDeque<_> = paths.iter().cycle().take(n).map(PathBuf::from).collect();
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
        let mut dirs = VecDeque::from([PathBuf::from("src"), PathBuf::from("src/ui")]);
        assert!(openers.next(&mut dirs).is_some());
    });
}
