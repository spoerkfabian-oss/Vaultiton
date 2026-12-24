//! The index as a whole, on temporary folders.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;
use vault_core::{App, AssetId, Error, FolderId, Kind, Library, Query, ScanReport, Sort};

struct Setup {
    dir: TempDir,
    library: Library,
}

impl Setup {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("data/index.db")).unwrap();
        fs::create_dir(dir.path().join("files")).unwrap();
        Self { dir, library }
    }

    fn files(&self) -> PathBuf {
        self.dir.path().join("files")
    }

    fn write(&self, path: &str, content: &str) -> PathBuf {
        let path = self.files().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn watch(&mut self) -> FolderId {
        let files = self.files();
        self.library.add_folder(&files).unwrap().id
    }

    fn scan(&mut self, folder: FolderId) -> ScanReport {
        self.library
            .scan(folder, &AtomicBool::new(false), |_| {})
            .unwrap()
    }

    fn names(&self, query: &Query) -> Vec<String> {
        let page = self.library.search(query, 100).unwrap();
        assert_eq!(page.total, page.assets.len() as u64);
        page.assets.into_iter().map(|asset| asset.name).collect()
    }

    fn find(&self, text: &str) -> Vec<String> {
        self.names(&words(text))
    }

    fn id(&self, name: &str) -> AssetId {
        self.library.search(&words(name), 1).unwrap().assets[0].id
    }
}

fn words(text: &str) -> Query {
    Query {
        text: text.into(),
        ..Query::default()
    }
}

/// Every path below a folder with its content and time.
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let time = fs::metadata(&path).unwrap().modified().unwrap();
        let content = if path.is_dir() {
            all.extend(snapshot(&path));
            Vec::new()
        } else {
            fs::read(&path).unwrap()
        };
        all.insert(path, (content, time));
    }
    all
}

#[test]
fn folders_survive_a_restart() {
    let mut s = Setup::new();
    s.write("a.wav", "");
    let id = s.watch();
    s.scan(id);
    drop(s.library);
    let library = Library::open(&s.dir.path().join("data/index.db")).unwrap();
    let folders = library.folders().unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!((folders[0].id, folders[0].files), (id, 1));
    assert_eq!(folders[0].root, s.dir.path().join("files"));
}

#[test]
fn a_newer_database_is_refused_and_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("index.db");
    let db = rusqlite::Connection::open(&file).unwrap();
    db.pragma_update(None, "user_version", 999).unwrap();
    drop(db);
    let before = fs::read(&file).unwrap();
    assert!(matches!(Library::open(&file), Err(Error::NewerDatabase)));
    assert_eq!(fs::read(&file).unwrap(), before);
}

#[test]
fn only_reachable_folders_can_be_added_and_only_once() {
    let mut s = Setup::new();
    let song = s.write("Sounds/kick.wav", "");
    let id = s.watch();
    for path in [s.files(), s.files().join("Sounds"), s.files().join("./")] {
        let result = s.library.add_folder(&path);
        assert!(
            matches!(result, Err(Error::AlreadyWatched { .. })),
            "{path:?}"
        );
    }
    for path in [song, s.files().join("none")] {
        let result = s.library.add_folder(&path);
        assert!(matches!(result, Err(Error::NotAFolder(_))));
    }
    // A similar name is not "inside".
    fs::create_dir(s.dir.path().join("files 2")).unwrap();
    s.library.add_folder(&s.dir.path().join("files 2")).unwrap();
    // The scanner skips hidden folders, so they can be added on their own.
    s.write(".hidden/a.wav", "");
    let hidden = s.library.add_folder(&s.files().join(".hidden")).unwrap();
    assert!(hidden.absorbed.is_empty());
    assert_eq!(s.scan(hidden.id).added, 1);
    assert_eq!(s.scan(id).added, 1);
}

#[test]
fn a_parent_folder_takes_over_with_all_annotations() {
    let mut s = Setup::new();
    s.write("Drums/808/kick.wav", "");
    s.write("top.wav", "");
    let drums = s.library.add_folder(&s.files().join("Drums")).unwrap().id;
    s.scan(drums);
    let kick = s.id("kick");
    s.library.set_note(kick, "very deep").unwrap();
    s.library.add_tag(&[kick], "low end").unwrap();

    let files = s.files();
    let added = s.library.add_folder(&files).unwrap();
    assert_eq!(added.absorbed, [drums]);
    // Found under its new folder even before the scan.
    assert_eq!(s.find("files deep"), ["kick.wav"]);
    let report = s.scan(added.id);
    assert_eq!((report.added, report.changed, report.removed), (1, 0, 0));
    assert_eq!(s.id("kick"), kick);
    assert_eq!(s.library.annotations(kick).unwrap().tags, ["low end"]);
    let page = s.library.search(&words("kick"), 1).unwrap();
    assert_eq!(page.assets[0].path, files.join("Drums/808/kick.wav"));
    assert_eq!(page.assets[0].folder, "files/Drums/808");
    assert_eq!(s.library.folders().unwrap().len(), 1);
}

#[test]
fn a_removed_folder_leaves_nothing_behind() {
    let mut s = Setup::new();
    s.write("kick.wav", "");
    let id = s.watch();
    s.scan(id);
    let kick = s.id("kick");
    s.library.set_favorite(&[kick], true).unwrap();
    assert_eq!(s.library.folders().unwrap()[0].annotated, 1);
    s.library.remove_folder(id).unwrap();
    assert!(s.find("").is_empty() && s.find("kick").is_empty());
    assert!(s.files().join("kick.wav").exists());
    let scan = s.library.scan(id, &AtomicBool::new(false), |_| {});
    assert!(matches!(scan, Err(Error::NotWatched)));
    // The same folder starts afresh, with ids that were never used.
    let again = s.watch();
    assert_ne!(again, id);
    s.scan(again);
    assert_ne!(s.id("kick"), kick);
    assert!(!s.library.annotations(s.id("kick")).unwrap().favorite);
}

#[test]
fn a_scan_finds_new_changed_and_deleted_files() {
    let mut s = Setup::new();
    s.write("a.wav", "1");
    let preset = s.write(
        "b.json",
        r#"{"format": "ambiton-preset", "variant": "Metal"}"#,
    );
    s.write("readme.txt", "not listed");
    let id = s.watch();
    let report = s.scan(id);
    assert_eq!((report.found, report.added), (2, 2));
    assert_eq!(s.find("metal"), ["b.json"]);

    let nothing_new = ScanReport {
        found: 2,
        ..ScanReport::default()
    };
    assert_eq!(s.scan(id), nothing_new);

    // Same size, other time.
    fs::write(
        &preset,
        r#"{"format": "ambiton-preset", "variant": "Glass"}"#,
    )
    .unwrap();
    let later = SystemTime::now() + Duration::from_secs(60);
    let file = fs::File::options().write(true).open(&preset).unwrap();
    file.set_modified(later).unwrap();
    fs::remove_file(s.files().join("a.wav")).unwrap();
    let report = s.scan(id);
    assert_eq!((report.added, report.changed, report.removed), (0, 1, 1));
    assert_eq!(s.find("glass"), ["b.json"]);
    assert!(s.find("metal").is_empty() && s.find("a.wav").is_empty());
}

#[test]
fn scanning_never_changes_a_file() {
    let mut s = Setup::new();
    s.write("Energy/Energy.musiton", "(version: 1)");
    s.write("Energy/audio/take.wav", "RIFF");
    s.write("broken.json", "{");
    s.write("rock.umat", r#"{"version": 1}"#);
    s.write("kick.wav", "RIFF");
    let before = snapshot(&s.files());
    let id = s.watch();
    s.scan(id);
    let kick = s.id("kick");
    s.library.set_favorite(&[kick], true).unwrap();
    s.library.set_note(kick, "note").unwrap();
    s.library.add_tag(&[kick], "tag").unwrap();
    s.scan(id);
    s.library.remove_folder(id).unwrap();
    assert_eq!(snapshot(&s.files()), before);
}

#[test]
fn copies_caches_and_hidden_folders_are_skipped() {
    let mut s = Setup::new();
    s.write("Energy/Energy.musiton", "");
    s.write("Energy/autosave/Energy.musiton", "");
    s.write("Energy/peaks/a.json", "");
    s.write("target/CACHEDIR.TAG", "");
    s.write("target/a.json", "");
    s.write(".git/a.json", "");
    s.write("node_modules/a.json", "");
    // Only skipped beside a song.
    s.write("peaks/mountain.png", "");
    let id = s.watch();
    s.scan(id);
    assert_eq!(s.find(""), ["Energy.musiton", "mountain.png"]);
}

#[test]
fn annotated_files_come_back_with_everything() {
    let mut s = Setup::new();
    let kick = s.write("kick.wav", "1");
    s.write("other.wav", "1");
    let id = s.watch();
    s.scan(id);
    let asset = s.id("kick");
    s.library.set_favorite(&[asset], true).unwrap();
    s.library.set_note(asset, "for the intro").unwrap();
    s.library.add_tag(&[asset], "Drum").unwrap();
    let mine = s.library.annotations(asset).unwrap();

    let time = fs::metadata(&kick).unwrap().modified().unwrap();
    fs::remove_file(&kick).unwrap();
    assert_eq!(s.scan(id).removed, 1);
    assert_eq!(s.scan(id).removed, 0);
    assert_eq!(s.find(""), ["other.wav"]);
    assert_eq!(s.library.folders().unwrap()[0].annotated, 1);

    // Exactly the same file: size and time alone would say "nothing changed".
    s.write("kick.wav", "1");
    let file = fs::File::options().write(true).open(&kick).unwrap();
    file.set_modified(time).unwrap();
    assert_eq!(s.scan(id).changed, 1);
    assert_eq!(s.find("intro drum"), ["kick.wav"]);
    assert_eq!(s.library.annotations(asset).unwrap(), mine);
}

#[test]
fn nothing_is_forgotten_when_the_scan_did_not_see_everything() {
    let mut s = Setup::new();
    s.write("a.wav", "");
    s.write("b.wav", "");
    let id = s.watch();
    s.scan(id);

    fs::remove_file(s.files().join("a.wav")).unwrap();
    let report = s.library.scan(id, &AtomicBool::new(true), |_| {}).unwrap();
    assert!(report.cancelled);
    assert_eq!(s.find("").len(), 2);

    // An unplugged drive: first an empty folder, then none at all.
    fs::remove_file(s.files().join("b.wav")).unwrap();
    let scan = |s: &mut Setup| s.library.scan(id, &AtomicBool::new(false), |_| {});
    assert!(matches!(scan(&mut s), Err(Error::Unreachable(_))));
    fs::remove_dir(s.files()).unwrap();
    assert!(matches!(scan(&mut s), Err(Error::Unreachable(_))));
    assert_eq!(s.find("").len(), 2);
}

#[test]
fn a_cancelled_scan_keeps_what_it_found() {
    let mut s = Setup::new();
    for n in 0..5 {
        s.write(&format!("{n}.wav"), "");
    }
    let id = s.watch();
    let cancel = AtomicBool::new(false);
    let report = s
        .library
        .scan(id, &cancel, |found| {
            cancel.store(found == 3, Ordering::Relaxed)
        })
        .unwrap();
    assert!(report.cancelled);
    assert_eq!(s.find("").len(), 3);
    assert_eq!(s.scan(id).added, 2);
}

#[cfg(unix)]
#[test]
fn an_unreadable_subfolder_keeps_its_entries() {
    use std::os::unix::fs::PermissionsExt;
    let mut s = Setup::new();
    s.write("private/a.wav", "");
    s.write("b.wav", "");
    let id = s.watch();
    s.scan(id);
    let private = s.files().join("private");
    fs::set_permissions(&private, fs::Permissions::from_mode(0o000)).unwrap();
    // The administrator can read everything; then there is nothing to test.
    if fs::read_dir(&private).is_err() {
        let report = s.scan(id);
        assert_eq!((report.unreadable, report.removed), (1, 0));
        assert_eq!(s.find("").len(), 2);
    }
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn a_new_project_file_moves_unchanged_files_to_ungine() {
    let mut s = Setup::new();
    s.write("Game/rock.png", "");
    s.write("Game/data.json", r#"{"name": "Level one"}"#);
    let id = s.watch();
    s.scan(id);
    let ungine = Query {
        app: Some(App::Ungine),
        ..Query::default()
    };
    assert!(s.names(&ungine).is_empty());
    s.write("Game/Game.ungineproj", "");
    assert_eq!(s.scan(id).changed, 2);
    assert_eq!(s.names(&ungine), ["data.json", "rock.png"]);
    // Details read earlier are still there.
    assert_eq!(s.find("level"), ["data.json"]);
}

#[test]
fn search_takes_words_literally_in_any_case_and_order() {
    let mut s = Setup::new();
    for name in [
        "Übergang Größe.wav",
        "100% \"loud\".wav",
        "a_b.wav",
        "axb.wav",
        "Drums/Deep Kick 01.wav",
    ] {
        // Windows does not allow quotes in names.
        if cfg!(windows) && name.contains('"') {
            continue;
        }
        s.write(name, "");
    }
    let id = s.watch();
    s.scan(id);
    assert_eq!(s.find("kick DEEP"), ["Deep Kick 01.wav"]);
    assert_eq!(s.find("drums ick"), ["Deep Kick 01.wav"]);
    assert_eq!(s.find("übergang"), ["Übergang Größe.wav"]);
    assert_eq!(s.find("ÜB"), ["Übergang Größe.wav"]);
    assert_eq!(s.find("01"), ["Deep Kick 01.wav"]);
    assert_eq!(s.find("a_"), ["a_b.wav"]);
    assert_eq!(s.find("a_b"), ["a_b.wav"]);
    #[cfg(unix)]
    for text in ["0%", "100%", "\"loud\"", "\"l"] {
        assert_eq!(s.find(text), ["100% \"loud\".wav"], "{text}");
    }
    // Neither control characters nor endless input are an error.
    assert_eq!(s.find("deep\0kick"), ["Deep Kick 01.wav"]);
    assert_eq!(s.find(&"de ".repeat(5000)), ["Deep Kick 01.wav"]);
    for text in [
        "kick NOT deep",
        "\"",
        "*",
        "kick OR axb",
        "name:kick",
        "ickdeep",
    ] {
        let found = s.find(text);
        assert!(!found.contains(&"Deep Kick 01.wav".into()), "{text}");
    }
}

#[test]
fn filters_combine_and_results_are_limited() {
    let mut s = Setup::new();
    s.write("Ambiton/hit.wav", "");
    s.write("Ambiton/hit.json", r#"{"format": "ambiton-preset"}"#);
    s.write("Musiton/hit.wav", "");
    s.write("Musiton/Zoo.mid", "");
    let id = s.watch();
    s.scan(id);
    let ambiton = Query {
        app: Some(App::Ambiton),
        ..words("hit")
    };
    assert_eq!(s.names(&ambiton), ["hit.json", "hit.wav"]);
    let sounds = Query {
        kind: Some(Kind::Audio),
        ..ambiton
    };
    assert_eq!(s.names(&sounds), ["hit.wav"]);

    let zoo = s.id("zoo");
    s.library.set_favorite(&[zoo], true).unwrap();
    s.library.add_tag(&[zoo], "Animals").unwrap();
    let favorites = Query {
        favorites: true,
        tag: Some("animals".into()),
        ..Query::default()
    };
    assert_eq!(s.names(&favorites), ["Zoo.mid"]);

    let page = s.library.search(&Query::default(), 2).unwrap();
    assert_eq!((page.assets.len(), page.total), (2, 4));
}

#[test]
fn results_are_sorted() {
    let mut s = Setup::new();
    for (name, age) in [("b.wav", 1), ("A.wav", 3), ("c.wav", 2)] {
        let file = fs::File::create(s.files().join(name)).unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1000 - age);
        file.set_modified(time).unwrap();
    }
    let id = s.watch();
    s.scan(id);
    assert_eq!(s.find(""), ["A.wav", "b.wav", "c.wav"]);
    let newest = Query {
        sort: Sort::Newest,
        ..Query::default()
    };
    assert_eq!(s.names(&newest), ["b.wav", "c.wav", "A.wav"]);
}

#[test]
fn tags_and_notes_are_searchable_until_removed() {
    let mut s = Setup::new();
    s.write("a.wav", "");
    s.write("b.wav", "");
    let id = s.watch();
    s.scan(id);
    let both = [s.id("a.wav"), s.id("b.wav")];
    s.library.add_tag(&both, "  Sci  Fi ").unwrap();
    s.library.add_tag(&both, "sci fi").unwrap();
    assert_eq!(s.library.annotations(both[0]).unwrap().tags, ["Sci Fi"]);
    assert!(matches!(
        s.library.add_tag(&both, " "),
        Err(Error::EmptyTag)
    ));
    s.library.set_note(both[1], "Laser\nblast").unwrap();
    assert_eq!(s.find("sci"), ["a.wav", "b.wav"]);
    assert_eq!(s.find("blast"), ["b.wav"]);
    // A rescan that touches the file must not lose them.
    s.write("b.wav", "longer");
    assert_eq!(s.scan(id).changed, 1);
    assert_eq!(s.find("blast sci"), ["b.wav"]);
    s.library.add_tag(&both, "Übung").unwrap();
    s.library.add_tag(&both, "übung").unwrap();
    let tags = s.library.annotations(both[0]).unwrap().tags;
    assert_eq!(tags, ["Sci Fi", "Übung"]);
    let exercise = Query {
        tag: Some("ÜBUNG".into()),
        ..Query::default()
    };
    assert_eq!(s.names(&exercise).len(), 2);
    s.library.remove_tag(&both, "ÜBUNG").unwrap();
    assert!(s.names(&exercise).is_empty());
    s.library.remove_tag(&both, "Sci Fi").unwrap();
    s.library.set_note(both[1], "").unwrap();
    assert!(s.find("sci").is_empty() && s.find("blast").is_empty());
}

#[test]
fn a_reader_sees_changes_but_cannot_write() {
    let mut s = Setup::new();
    s.write("a.wav", "");
    let mut reader = Library::open_reader(&s.dir.path().join("data/index.db")).unwrap();
    let id = s.watch();
    s.scan(id);
    assert_eq!(reader.search(&Query::default(), 9).unwrap().total, 1);
    assert!(reader.remove_folder(id).is_err());
}

#[test]
fn a_parent_never_takes_over_what_its_scan_would_skip() {
    let mut s = Setup::new();
    s.write("target/CACHEDIR.TAG", "");
    s.write("target/a.wav", "");
    s.write("Energy/Energy.musiton", "");
    s.write("Energy/autosave/Energy.musiton", "");
    let mut apart = vec!["target", "Energy/autosave"];
    // Making a link on Windows needs special rights.
    apart.extend(cfg!(unix).then_some("link"));
    #[cfg(unix)]
    {
        fs::create_dir(s.dir.path().join("elsewhere")).unwrap();
        fs::write(s.dir.path().join("elsewhere/linked.wav"), "").unwrap();
        std::os::unix::fs::symlink("../elsewhere", s.files().join("link")).unwrap();
    }
    let mut ids = Vec::new();
    for path in &apart {
        let id = s.library.add_folder(&s.files().join(path)).unwrap().id;
        assert_eq!(s.scan(id).added, 1, "{path}");
        ids.push(id);
    }
    let files = s.files();
    let parent = s.library.add_folder(&files).unwrap();
    assert!(parent.absorbed.is_empty());
    s.scan(parent.id);
    for id in ids {
        assert_eq!(s.scan(id).found, 1);
    }
    assert_eq!(s.find("").len(), apart.len() + 1);
}

#[test]
fn a_way_with_dots_is_the_same_folder() {
    let mut s = Setup::new();
    s.write("Drums/kick.wav", "");
    s.watch();
    let detour = s.files().join("Drums").join("..");
    let result = s.library.add_folder(&detour);
    assert!(matches!(result, Err(Error::AlreadyWatched { .. })));
}

#[test]
fn annotating_a_deleted_file_is_an_error() {
    let mut s = Setup::new();
    let gone = s.write("gone.wav", "");
    s.write("here.wav", "");
    let id = s.watch();
    s.scan(id);
    let both = [s.id("gone"), s.id("here")];
    fs::remove_file(gone).unwrap();
    s.scan(id);
    let is_gone = |result| assert!(matches!(result, Err(Error::FilesGone(1))));
    is_gone(s.library.set_note(both[0], "text"));
    is_gone(s.library.set_favorite(&both, true));
    is_gone(s.library.add_tag(&both, "tag"));
    // The other file got everything.
    let here = s.library.annotations(both[1]).unwrap();
    assert!(here.favorite && here.tags == ["tag"]);
}

#[test]
fn new_rules_are_tried_again_on_files_that_could_not_be_read() {
    let mut s = Setup::new();
    s.write("a.json", r#"{"name": "Pad"}"#);
    let id = s.watch();
    s.scan(id);
    let index = s.dir.path().join("data/index.db");
    let version = |set: Option<i64>| -> i64 {
        let db = rusqlite::Connection::open(&index).unwrap();
        if let Some(version) = set {
            db.execute("UPDATE folders SET detector_version = ?1", [version])
                .unwrap();
        }
        db.query_row("SELECT detector_version FROM folders", [], |row| row.get(0))
            .unwrap()
    };
    let current = version(None);
    version(Some(0));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = s.files().join("a.json");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        // The administrator can read everything; then there is nothing to test.
        if fs::read(&file).is_err() {
            assert_eq!(s.scan(id).unreadable, 1);
            assert_eq!(version(None), 0);
            assert_eq!(s.find("pad"), ["a.json"]);
        }
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert_eq!(s.scan(id).found, 1);
    assert_eq!(version(None), current);
}

#[cfg(windows)]
#[test]
fn a_new_spelling_keeps_the_annotations() {
    let mut s = Setup::new();
    let old = s.write("kick.wav", "");
    let id = s.watch();
    s.scan(id);
    let kick = s.id("kick");
    s.library.add_tag(&[kick], "deep").unwrap();
    fs::rename(old, s.files().join("Kick.wav")).unwrap();
    let report = s.scan(id);
    assert_eq!((report.added, report.changed, report.removed), (0, 1, 0));
    assert_eq!(s.find("deep"), ["Kick.wav"]);
    assert_eq!(s.id("kick"), kick);
}

#[test]
fn two_connections_write_at_the_same_time() {
    let mut s = Setup::new();
    for n in 0..1500 {
        s.write(&format!("{n}.wav"), "");
    }
    s.write("mine.wav", "");
    let id = s.watch();
    s.scan(id);
    let mine = s.id("mine");
    for n in 0..1500 {
        s.write(&format!("{n}.wav"), "changed");
    }
    let mut other = Library::open(&s.dir.path().join("data/index.db")).unwrap();
    let writer = std::thread::spawn(move || {
        for n in 0..100 {
            other.add_tag(&[mine], &format!("tag {n}")).unwrap();
        }
    });
    assert_eq!(s.scan(id).changed, 1500);
    writer.join().unwrap();
    assert_eq!(s.library.annotations(mine).unwrap().tags.len(), 100);
    assert_eq!(s.find("mine tag 99"), ["mine.wav"]);
}

/// Run with `cargo test --release -p vault-core -- --ignored --nocapture`.
#[test]
#[ignore = "measurement"]
fn speed_with_100_000_files() {
    let mut s = Setup::new();
    for n in 0..100_000 {
        s.write(&format!("Pack {}/Sound {n} deep.wav", n % 500), "");
    }
    let id = s.watch();
    let measure = |what: &str, work: &mut dyn FnMut()| {
        let start = std::time::Instant::now();
        work();
        println!("{what}: {:?}", start.elapsed());
    };
    measure("first scan", &mut || {
        s.scan(id);
    });
    measure("rescan", &mut || {
        s.scan(id);
    });
    for text in ["", "77", "4242", "deep sound"] {
        measure(&format!("search {text:?}"), &mut || {
            s.library.search(&words(text), 10_000).unwrap();
        });
    }
}
