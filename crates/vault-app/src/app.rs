use crate::action::Action;
use crate::state::State;
use crate::view;
use crate::workers::{Command, Event, Workers};
use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;
use vault_core::Query;

/// Asks the user for a folder. Runs on its own thread, so it may wait.
pub type Picker = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

/// The program: carries out actions and passes news on.
pub struct VaultApp {
    state: State,
    workers: Workers,
    picker: Picker,
}

impl VaultApp {
    /// Opens the index at `index` in the background.
    pub fn new(ctx: &egui::Context, index: PathBuf, picker: Picker) -> Self {
        view::set_style(ctx);
        let ctx = ctx.clone();
        Self {
            state: State::default(),
            workers: Workers::start(index, move || ctx.request_repaint()),
            picker,
        }
    }

    /// Draws the window and does what the user asked for.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        while let Ok(event) = self.workers.events.try_recv() {
            self.apply(event);
        }
        for action in view::show(ui, &self.state) {
            self.execute(action);
        }
    }

    /// Waits until all work is done. For remote control and tests; the window
    /// itself must never wait.
    pub fn wait_until_idle(&mut self) {
        while self.state.is_busy() {
            match self.workers.events.recv() {
                Ok(event) => self.apply(event),
                Err(_) => return,
            }
        }
    }

    /// Carries out an action. The only place where anything is changed.
    pub fn execute(&mut self, action: Action) {
        let query = self.state.query.clone();
        match action {
            Action::PickFolder => self.pick_folder(),
            Action::AddFolder(path) => self.command(Command::AddFolder(path)),
            Action::AskRemoveFolder(id) => self.state.removing = Some(id),
            Action::ConfirmRemoveFolder => {
                if let Some(id) = self.state.removing.take() {
                    self.command(Command::RemoveFolder(id));
                }
            }
            Action::KeepFolder => self.state.removing = None,
            Action::Rescan => self.command(Command::Rescan),
            Action::CancelScans => self.command(Command::CancelScans),
            Action::SetText(text) => self.state.query.text = text,
            Action::SetApp(app) => self.state.query.app = app,
            Action::SetKind(kind) => self.state.query.kind = kind,
            Action::SetSort(sort) => self.state.query.sort = sort,
            Action::ClearFilters => {
                self.state.query = Query {
                    sort: query.sort,
                    ..Query::default()
                };
            }
            Action::DismissProblems => self.state.problems.clear(),
        }
        if self.state.query != query {
            self.search();
        }
    }

    fn apply(&mut self, event: Event) {
        let follow_up = self.state.apply(event);
        if follow_up.search {
            self.search();
        }
        if let Some(path) = follow_up.add {
            self.execute(Action::AddFolder(path));
        }
    }

    fn command(&mut self, command: Command) {
        self.state.commands += 1;
        self.workers.command(command);
    }

    fn search(&mut self) {
        self.state.asked += 1;
        self.workers
            .search(self.state.asked, self.state.query.clone());
    }

    fn pick_folder(&mut self) {
        if self.state.picking {
            return;
        }
        self.state.picking = true;
        let (picker, reporter) = (self.picker.clone(), self.workers.reporter.clone());
        std::thread::spawn(move || reporter.send(Event::Picked(picker())));
    }
}

impl eframe::App for VaultApp {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
}
