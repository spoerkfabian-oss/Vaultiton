//! What the window knows. Changed only by news from the workers and by actions.

use crate::workers::Event;
use std::path::PathBuf;
use vault_core::{Folder, FolderId, Query, ScanReport, SearchPage};

/// More messages than this help nobody.
const MAX_PROBLEMS: usize = 5;

/// What the window shows.
#[derive(Default)]
pub struct State {
    /// The index cannot be used; nothing else matters then.
    pub fatal: Option<String>,
    /// `None` until the index is open.
    pub folders: Option<Vec<Folder>>,
    pub query: Query,
    pub page: SearchPage,
    /// Number of the newest search, and of the last one that was answered.
    pub asked: u64,
    pub answered: u64,
    /// Scans that run or wait.
    pub scans: u32,
    /// Folder of the running scan and files found in it.
    pub progress: Option<(PathBuf, u64)>,
    pub last_scan: Option<ScanReport>,
    pub commands: u32,
    pub picking: bool,
    /// The folder the user is asked about.
    pub removing: Option<FolderId>,
    pub problems: Vec<String>,
}

/// What has to follow news.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FollowUp {
    /// The list may be outdated.
    pub search: bool,
    /// The user chose this folder.
    pub add: Option<PathBuf>,
}

impl State {
    /// True while a worker or a dialog is busy.
    pub fn is_busy(&self) -> bool {
        self.fatal.is_none()
            && (self.folders.is_none()
                || self.scans > 0
                || self.commands > 0
                || self.picking
                || self.answered < self.asked)
    }

    /// The folder the user is asked about, if it still exists.
    pub fn folder_to_remove(&self) -> Option<&Folder> {
        let id = self.removing?;
        self.folders.iter().flatten().find(|f| f.id == id)
    }

    pub fn apply(&mut self, event: Event) -> FollowUp {
        let mut follow_up = FollowUp::default();
        match event {
            Event::Fatal(text) => self.fatal = Some(text),
            Event::Folders(mut folders) => {
                // The list shows names, not whole paths.
                folders.sort_by_cached_key(|f| {
                    f.root
                        .file_name()
                        .map(|name| name.to_string_lossy().to_lowercase())
                });
                self.folders = Some(folders);
                follow_up.search = true;
            }
            Event::ScanQueued => {
                if self.scans == 0 {
                    self.last_scan = None;
                }
                self.scans += 1;
            }
            Event::ScanProgress { root, found } => {
                self.progress = Some((root, found));
                // Skipped while a search runs, so that searches never pile up.
                follow_up.search = self.answered == self.asked;
            }
            Event::ScanEnded(result) => {
                self.scans = self.scans.saturating_sub(1);
                self.progress = None;
                match result {
                    Ok(report) => add(self.last_scan.get_or_insert_default(), &report),
                    Err(text) => self.problem(text),
                }
            }
            Event::Found { generation, page } => {
                self.answered = generation;
                // An older answer does not fit what the user typed since.
                if generation == self.asked {
                    match page {
                        Ok(page) => self.page = page,
                        Err(text) => self.problem(text),
                    }
                }
            }
            Event::Picked(path) => {
                self.picking = false;
                follow_up.add = path;
            }
            Event::Problem(text) => self.problem(text),
            Event::CommandDone => self.commands = self.commands.saturating_sub(1),
        }
        follow_up
    }

    fn problem(&mut self, text: String) {
        if !self.problems.contains(&text) {
            self.problems.push(text);
            let extra = self.problems.len().saturating_sub(MAX_PROBLEMS);
            self.problems.drain(..extra);
        }
    }
}

/// Several folders scanned in a row count as one scan for the user.
fn add(sum: &mut ScanReport, report: &ScanReport) {
    sum.found += report.found;
    sum.added += report.added;
    sum.changed += report.changed;
    sum.removed += report.removed;
    sum.unreadable += report.unreadable;
    sum.cancelled |= report.cancelled;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(generation: u64, total: u64) -> Event {
        let page = SearchPage {
            total,
            ..SearchPage::default()
        };
        Event::Found {
            generation,
            page: Ok(page),
        }
    }

    #[test]
    fn outdated_answers_are_ignored() {
        let mut state = State {
            asked: 3,
            ..State::default()
        };
        state.apply(found(2, 20));
        assert_eq!((state.page.total, state.answered), (0, 2));
        state.apply(found(3, 30));
        assert_eq!(state.page.total, 30);
    }

    #[test]
    fn progress_searches_only_when_none_is_running() {
        let progress = || Event::ScanProgress {
            root: "a".into(),
            found: 1,
        };
        let mut state = State::default();
        assert!(state.apply(progress()).search);
        state.asked = 1;
        assert!(!state.apply(progress()).search);
    }

    #[test]
    fn scans_in_a_row_are_summed_up() {
        let mut state = State::default();
        let report = ScanReport {
            added: 2,
            ..ScanReport::default()
        };
        state.apply(Event::ScanQueued);
        state.apply(Event::ScanQueued);
        state.apply(Event::ScanEnded(Ok(report.clone())));
        assert_eq!(state.scans, 1);
        state.apply(Event::ScanEnded(Ok(report)));
        assert_eq!(state.last_scan.as_ref().unwrap().added, 4);
        // The next round starts from zero.
        state.apply(Event::ScanQueued);
        assert!(state.last_scan.is_none());
    }

    #[test]
    fn messages_are_kept_once_and_not_forever() {
        let mut state = State::default();
        for n in 0..9 {
            state.apply(Event::Problem(format!("{n}")));
            state.apply(Event::Problem(format!("{n}")));
        }
        assert_eq!(state.problems, ["4", "5", "6", "7", "8"]);
    }
}
