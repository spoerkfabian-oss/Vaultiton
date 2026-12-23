use super::*;
use crate::workers::{Event, LIST_LIMIT};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use vault_core::{Library, Query};

/// A state with real files behind it.
fn filled(files: &[&str]) -> State {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Sounds");
    std::fs::create_dir(&root).unwrap();
    for file in files {
        std::fs::write(root.join(file), "").unwrap();
    }
    let mut library = Library::open(&dir.path().join("index.db")).unwrap();
    let id = library.add_folder(&root).unwrap().id;
    library.scan(id, &AtomicBool::new(false), |_| {}).unwrap();
    State {
        folders: Some(library.folders().unwrap()),
        page: library.search(&Query::default(), 100).unwrap(),
        ..State::default()
    }
}

type Window<'a> = Harness<'a, (State, Vec<Action>)>;

fn window<'a>(state: State) -> Window<'a> {
    let mut window = Harness::builder()
        .with_size(vec2(1000.0, 600.0))
        .with_context_setup(set_style)
        .build_ui_state(
            |ui, (state, actions): &mut (State, Vec<Action>)| actions.extend(show(ui, state)),
            (state, Vec::new()),
        );
    window.run_steps(3);
    window
}

/// Clicks something and returns what the window wants done.
fn click(window: &mut Window<'_>, label: &str) -> Vec<Action> {
    window.get_by_label(label).click();
    window.run_steps(3);
    std::mem::take(&mut window.state_mut().1)
}

#[test]
fn an_empty_archive_offers_to_add_a_folder() {
    let mut window = window(State {
        folders: Some(Vec::new()),
        ..State::default()
    });
    window.get_by_label("Your archive is empty");
    assert_eq!(click(&mut window, "Add folder …"), [Action::PickFolder]);
}

#[test]
fn files_are_listed_and_buttons_filter_them() {
    let mut window = window(filled(&["kick.wav", "clip.mid"]));
    window.get_by_label("kick.wav");
    window.get_by_label("2 files");
    let buttons = [("Ambiton", App::Ambiton), ("Musiton", App::Musiton)];
    for (label, app) in buttons {
        assert_eq!(click(&mut window, label), [Action::SetApp(Some(app))]);
    }
    assert_eq!(click(&mut window, "All"), [Action::SetApp(None)]);
    assert_eq!(click(&mut window, "Rescan"), [Action::Rescan]);
}

#[test]
fn menus_choose_type_and_order() {
    let mut window = window(filled(&["kick.wav"]));
    for (menu, entry, action) in [
        ("File type", "Prefab", Action::SetKind(Some(Kind::Prefab))),
        ("Order", "Newest first", Action::SetSort(Sort::Newest)),
    ] {
        assert_eq!(click(&mut window, menu), []);
        assert_eq!(click(&mut window, entry), [action]);
    }
}

#[test]
fn typing_searches() {
    let mut window = window(filled(&["kick.wav"]));
    window.get_by_label("Search").focus();
    window.run_steps(2);
    window.get_by_label("Search").type_text("ki");
    window.run_steps(2);
    assert_eq!(window.state().1, [Action::SetText("ki".into())]);
}

#[test]
fn removing_a_folder_asks_first() {
    let state = filled(&["kick.wav"]);
    let id = state.folders.as_ref().unwrap()[0].id;
    let mut window = window(state);
    let ask = Action::AskRemoveFolder(id);
    assert_eq!(click(&mut window, "Remove Sounds"), [ask]);

    let state = &mut window.state_mut().0;
    state.removing = Some(id);
    state.folders.as_mut().unwrap()[0].annotated = 1200;
    window.run_steps(3);
    window.get_by_label("1,200 files with your favourites, tags or notes: these will be lost.");
    assert_eq!(click(&mut window, "Keep"), [Action::KeepFolder]);
    let confirm = Action::ConfirmRemoveFolder;
    assert_eq!(click(&mut window, "Remove"), [confirm]);
}

#[test]
fn a_running_scan_can_be_cancelled() {
    let mut state = filled(&["kick.wav"]);
    state.apply(Event::ScanQueued);
    state.apply(Event::ScanProgress {
        root: PathBuf::from("Loops"),
        found: 12_345,
    });
    let mut window = window(state);
    window.get_by_label("Scanning Loops: 12,345 files");
    assert_eq!(click(&mut window, "Cancel"), [Action::CancelScans]);
}

#[test]
fn nothing_found_offers_a_way_back() {
    let mut state = filled(&[]);
    state.query.text = "xyz".into();
    let mut window = window(state);
    let clear = click(&mut window, "Clear search and filters");
    assert_eq!(clear, [Action::ClearFilters]);
}

#[test]
fn problems_are_shown_until_dismissed() {
    let mut state = filled(&["kick.wav"]);
    state.apply(Event::Problem("The drive is gone.".into()));
    let mut window = window(state);
    window.get_by_label("The drive is gone.");
    assert_eq!(click(&mut window, "Dismiss"), [Action::DismissProblems]);
}

#[test]
fn only_visible_rows_are_drawn() {
    let names: Vec<String> = (0..100).map(|n| format!("{n:03}.wav")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let window = window(filled(&names));
    window.get_by_label("000.wav");
    assert!(window.query_by_label("099.wav").is_none());
}

#[test]
fn numbers_are_readable() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(999), "999");
    assert_eq!(grouped(1_234_567), "1,234,567");
    assert_eq!(size_text(0), "0 B");
    assert_eq!(size_text(999), "999 B");
    assert_eq!(size_text(1_500), "1.5 KB");
    assert_eq!(size_text(250_000_000), "250 MB");
    assert_eq!(size_text(5_000_000_000_000), "5.0 TB");
    assert_eq!(count_text(1, 1), "1 file");
    let limited = count_text(LIST_LIMIT as usize, 123_456);
    assert_eq!(
        limited,
        "First 10,000 of 123,456 files. Search to see fewer."
    );
    assert_eq!(date_text(i64::MAX), "");
}
