//! The threads that do everything that takes time. They talk to the window only
//! through channels.
//!
//! - *library*: changes folders, and starts and cancels scans
//! - *scan*: one scan after the other
//! - *search*: always answers the newest question only

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};
use vault_core::{Error, Folder, FolderId, Library, Query, ScanReport, SearchPage};

/// Most files the list shows. Nobody scrolls further; the search narrows it down.
pub const LIST_LIMIT: u32 = 10_000;

/// Time between two progress reports.
const PROGRESS: Duration = Duration::from_millis(250);

/// Orders for the library thread. Each is answered with [`Event::CommandDone`].
#[derive(Debug)]
pub enum Command {
    AddFolder(PathBuf),
    RemoveFolder(FolderId),
    Rescan,
    CancelScans,
}

/// News for the window.
#[derive(Debug)]
pub enum Event {
    /// The index cannot be used at all.
    Fatal(String),
    /// The watched folders, or what is known about them, changed.
    Folders(Vec<Folder>),
    /// A scan waits for its turn. [`Event::ScanEnded`] follows for each.
    ScanQueued,
    /// The running scan has found this many files.
    ScanProgress { root: PathBuf, found: u64 },
    /// A scan is over.
    ScanEnded(Result<ScanReport, String>),
    /// Answer to a search.
    Found {
        generation: u64,
        page: Result<SearchPage, String>,
    },
    /// The folder dialog was closed.
    Picked(Option<PathBuf>),
    /// A command failed.
    Problem(String),
    /// A command was carried out or has failed.
    CommandDone,
}

/// Sends news and wakes the window up to read them.
#[derive(Clone)]
pub struct Reporter {
    events: Sender<Event>,
    wake: Arc<dyn Fn() + Send + Sync>,
    /// Held while folders are read and sent, so that no older list arrives last.
    folders: Arc<Mutex<()>>,
}

/// Tells the window if its thread dies, so that it does not wait forever.
struct Watch(Reporter);

impl Drop for Watch {
    fn drop(&mut self) {
        if thread::panicking() {
            let text = "An internal error occurred. Your files are safe. Please restart Vaultiton.";
            self.0.send(Event::Fatal(text.into()));
        }
    }
}

impl Reporter {
    fn send_folders(&self, library: &Library) -> Result<Vec<Folder>, Error> {
        let _order = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let folders = library.folders()?;
        self.send(Event::Folders(folders.clone()));
        Ok(folders)
    }

    fn spawn(&self, work: impl FnOnce(&Self) + Send + 'static) {
        let watch = Watch(self.clone());
        thread::spawn(move || work(&watch.0));
    }

    pub fn send(&self, event: Event) {
        // Fails only while the program is closing.
        let _ = self.events.send(event);
        (self.wake)();
    }
}

/// The window's end of the channels. Dropping it cancels all scans and ends the
/// threads.
pub struct Workers {
    commands: Sender<Command>,
    searches: Sender<(u64, Query)>,
    pub events: Receiver<Event>,
    pub reporter: Reporter,
}

impl Workers {
    /// Opens the index in the background, reports the folders and scans them.
    pub fn start(index: PathBuf, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (commands, command_queue) = channel();
        let (searches, search_queue) = channel();
        let (events, incoming) = channel();
        let reporter = Reporter {
            events,
            wake: Arc::new(wake),
            folders: Arc::default(),
        };
        reporter.spawn(move |report| {
            if let Err(error) = run_library(&index, command_queue, search_queue, report) {
                report.send(Event::Fatal(error.to_string()));
            }
        });
        Self {
            commands,
            searches,
            events: incoming,
            reporter,
        }
    }

    pub fn command(&self, command: Command) {
        // Fails only if the index could not be opened, which was reported.
        let _ = self.commands.send(command);
    }

    pub fn search(&self, generation: u64, query: Query) {
        let _ = self.searches.send((generation, query));
    }
}

struct Job {
    folder: Folder,
    cancel: Arc<AtomicBool>,
}

/// Scans that wait or run. The scan thread owns the flags; once it has dropped
/// one, that scan is over.
struct Scans {
    jobs: Sender<Job>,
    open: HashMap<FolderId, Weak<AtomicBool>>,
}

impl Scans {
    fn queue(&mut self, folder: Folder, report: &Reporter) {
        let running = self.open.get(&folder.id).and_then(Weak::upgrade);
        if running.is_some_and(|cancel| !cancel.load(Ordering::Relaxed)) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.open.insert(folder.id, Arc::downgrade(&cancel));
        // Sent first, so that the end of a scan never comes before its start.
        report.send(Event::ScanQueued);
        if self.jobs.send(Job { folder, cancel }).is_err() {
            report.send(Event::ScanEnded(Err(
                "The scanner has stopped. Please restart Vaultiton.".into(),
            )));
        }
    }

    fn cancel(&self, id: FolderId) {
        if let Some(cancel) = self.open.get(&id).and_then(Weak::upgrade) {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    fn cancel_all(&self) {
        self.open.keys().for_each(|id| self.cancel(*id));
    }
}

fn run_library(
    index: &Path,
    commands: Receiver<Command>,
    searches: Receiver<(u64, Query)>,
    report: &Reporter,
) -> Result<(), Error> {
    // The other connections rely on this one having prepared the index.
    let mut library = Library::open(index)?;
    let scanner = Library::open(index)?;
    let reader = Library::open_reader(index)?;
    let (jobs, job_queue) = channel();
    let mut scans = Scans {
        jobs,
        open: HashMap::new(),
    };
    report.spawn(move |report| run_scans(scanner, job_queue, report));
    report.spawn(move |report| run_searches(&reader, searches, report));

    for folder in report.send_folders(&library)? {
        scans.queue(folder, report);
    }
    for command in commands {
        if let Err(error) = execute(command, &mut library, &mut scans, report) {
            report.send(Event::Problem(error.to_string()));
        }
        report.send(Event::CommandDone);
    }
    scans.cancel_all();
    Ok(())
}

fn execute(
    command: Command,
    library: &mut Library,
    scans: &mut Scans,
    report: &Reporter,
) -> Result<(), Error> {
    match command {
        Command::AddFolder(path) => {
            let added = library.add_folder(&path)?;
            for id in added.absorbed {
                scans.cancel(id);
            }
            let folders = report.send_folders(library)?;
            for folder in folders.into_iter().filter(|f| f.id == added.id) {
                scans.queue(folder, report);
            }
        }
        Command::RemoveFolder(id) => {
            library.remove_folder(id)?;
            scans.cancel(id);
            report.send_folders(library)?;
        }
        Command::Rescan => {
            for folder in library.folders()? {
                scans.queue(folder, report);
            }
        }
        Command::CancelScans => scans.cancel_all(),
    }
    Ok(())
}

fn run_scans(mut library: Library, jobs: Receiver<Job>, report: &Reporter) {
    for Job { folder, cancel } in jobs {
        let mut last = Instant::now();
        let result = library.scan(folder.id, &cancel, |found| {
            if last.elapsed() >= PROGRESS {
                last = Instant::now();
                let root = folder.root.clone();
                report.send(Event::ScanProgress { root, found });
            }
        });
        // Dropped before the end is reported: a new scan may follow at once.
        drop(cancel);
        let mut result = result.map_err(|error| error.to_string());
        match report.send_folders(&library) {
            // Removed, or now part of a folder around it: that is no news.
            Ok(folders) if folders.iter().all(|f| f.id != folder.id) => {
                result = Ok(ScanReport::default());
            }
            Ok(_) => {}
            Err(error) => report.send(Event::Problem(error.to_string())),
        }
        report.send(Event::ScanEnded(result));
    }
}

fn run_searches(library: &Library, searches: Receiver<(u64, Query)>, report: &Reporter) {
    while let Ok(mut newest) = searches.recv() {
        while let Ok(newer) = searches.try_recv() {
            newest = newer;
        }
        let (generation, query) = newest;
        let page = library
            .search(&query, LIST_LIMIT)
            .map_err(|error| error.to_string());
        report.send(Event::Found { generation, page });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn next(workers: &Workers) -> Event {
        workers
            .events
            .recv_timeout(Duration::from_secs(60))
            .expect("the workers should have answered")
    }

    /// Reads news until `wanted` recognises one.
    fn wait<T>(workers: &Workers, mut wanted: impl FnMut(Event) -> Option<T>) -> T {
        loop {
            if let Some(found) = wanted(next(workers)) {
                return found;
            }
        }
    }

    fn scan_result(event: Event) -> Option<ScanReport> {
        match event {
            Event::ScanEnded(result) => Some(result.unwrap()),
            _ => None,
        }
    }

    struct Setup {
        dir: tempfile::TempDir,
        workers: Workers,
    }

    impl Setup {
        fn new(files: usize) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let sounds = dir.path().join("sounds");
            fs::create_dir(&sounds).unwrap();
            for n in 0..files {
                fs::write(sounds.join(format!("{n}.wav")), "").unwrap();
            }
            let workers = Workers::start(dir.path().join("index.db"), || {});
            Self { dir, workers }
        }

        fn sounds(&self) -> PathBuf {
            self.dir.path().join("sounds")
        }
    }

    #[test]
    fn an_added_folder_is_scanned_and_scanned_again_after_a_restart() {
        let s = Setup::new(3);
        s.workers.command(Command::AddFolder(s.sounds()));
        assert_eq!(wait(&s.workers, scan_result).added, 3);
        fs::write(s.sounds().join("new.wav"), "").unwrap();
        let again = Workers::start(s.dir.path().join("index.db"), || {});
        assert_eq!(wait(&again, scan_result).added, 1);
    }

    #[test]
    fn only_the_newest_search_has_to_be_answered() {
        let s = Setup::new(2);
        s.workers.command(Command::AddFolder(s.sounds()));
        wait(&s.workers, scan_result);
        for generation in 1..=50 {
            let query = Query {
                text: if generation == 50 { "1.wav" } else { "" }.into(),
                ..Query::default()
            };
            s.workers.search(generation, query);
        }
        let mut last = 0;
        let page = wait(&s.workers, |event| match event {
            Event::Found { generation, page } => {
                assert!(generation > last, "answers must come in order");
                last = generation;
                (generation == 50).then(|| page.unwrap())
            }
            _ => None,
        });
        assert_eq!(page.assets[0].name, "1.wav");
    }

    #[test]
    fn problems_are_reported_and_the_next_command_still_works() {
        let s = Setup::new(1);
        s.workers
            .command(Command::AddFolder(s.dir.path().join("none")));
        wait(&s.workers, |event| match event {
            Event::Problem(text) => text.contains("not a folder").then_some(()),
            _ => None,
        });
        s.workers.command(Command::AddFolder(s.sounds()));
        assert_eq!(wait(&s.workers, scan_result).added, 1);
    }

    #[test]
    fn removing_a_folder_during_its_scan_leaves_nothing() {
        let s = Setup::new(3000);
        s.workers.command(Command::AddFolder(s.sounds()));
        let id = wait(&s.workers, |event| match event {
            Event::Folders(folders) => folders.first().map(|f| f.id),
            _ => None,
        });
        s.workers.command(Command::RemoveFolder(id));
        wait(&s.workers, scan_result);
        let index = s.dir.path().join("index.db");
        let page = Library::open(&index)
            .unwrap()
            .search(&Query::default(), 1)
            .unwrap();
        assert_eq!(page.total, 0);
    }

    #[test]
    fn taking_over_folders_during_their_scans_does_not_look_cancelled() {
        let s = Setup::new(0);
        let add = |path| s.workers.command(Command::AddFolder(path));
        for name in ["a", "b", "c"] {
            let folder = s.sounds().join(name);
            fs::create_dir(&folder).unwrap();
            for n in 0..700 {
                fs::write(folder.join(format!("{n}.wav")), "").unwrap();
            }
            add(folder);
        }
        add(s.sounds());
        let mut found = 0;
        for _ in 0..4 {
            let report = wait(&s.workers, scan_result);
            assert!(!report.cancelled);
            found = report.found;
        }
        assert_eq!(found, 2100);
    }

    #[test]
    fn a_rescan_right_after_cancel_is_carried_out() {
        let s = Setup::new(2000);
        s.workers.command(Command::AddFolder(s.sounds()));
        s.workers.command(Command::CancelScans);
        s.workers.command(Command::Rescan);
        // The first one may have been done before it was cancelled.
        let last = wait(&s.workers, |event| {
            scan_result(event).filter(|report| !report.cancelled)
        });
        assert_eq!(last.found, 2000);
    }

    #[test]
    fn a_dying_thread_is_reported() {
        let s = Setup::new(0);
        s.workers.reporter.spawn(|_| panic!("on purpose"));
        wait(&s.workers, |event| {
            matches!(event, Event::Fatal(_)).then_some(())
        });
    }

    #[test]
    fn an_unusable_index_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("index.db"), "this is no database at all").unwrap();
        let workers = Workers::start(dir.path().join("index.db"), || {});
        assert!(matches!(next(&workers), Event::Fatal(_)));
    }
}
