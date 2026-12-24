//! Compares a watched folder with the index. Only ever reads the folder.

use crate::detect::{self, Content, Locator};
use crate::library::rebuild_search_text;
use crate::model::{App, AssetId, FolderId, Kind};
use crate::schema::ANNOTATED;
use crate::{Error, Library};
use rusqlite::{OptionalExtension, params};
use std::collections::HashMap;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

/// Files written per transaction. Small, so that other writers wait only briefly.
const BATCH: usize = 500;

/// What a scan did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanReport {
    /// Files that are listed now, new or known.
    pub found: u64,
    /// New files.
    pub added: u64,
    /// Known files that changed, moved to another program or came back.
    pub changed: u64,
    /// Files that are gone.
    pub removed: u64,
    /// Files and folders that could not be read.
    pub unreadable: u64,
    /// True if the scan was cancelled. What it found until then is kept.
    pub cancelled: bool,
}

/// What the index knew about a file before the scan.
struct Known {
    id: AssetId,
    rel_path: String,
    size: i64,
    modified_ms: i64,
    app: App,
    kind: Kind,
    format: String,
    missing: bool,
}

struct Found {
    /// Set for a file the index already knows.
    id: Option<AssetId>,
    rel_path: String,
    app: App,
    kind: Kind,
    size: i64,
    modified_ms: i64,
    /// `None` keeps what the index already has.
    content: Option<Content>,
}

/// Hidden folders and package folders are not part of anyone's sound library.
fn is_skipped_name(name: &str) -> bool {
    name.starts_with('.') || name == "node_modules"
}

impl Library {
    /// Brings the index up to date with a watched folder. `progress` is called
    /// with the number of files found so far.
    ///
    /// Files that are gone leave the index, unless the user tagged or marked them:
    /// those are only hidden and return with the file.
    pub fn scan(
        &mut self,
        folder: FolderId,
        cancel: &AtomicBool,
        mut progress: impl FnMut(u64),
    ) -> Result<ScanReport, Error> {
        let (root, detector): (String, i64) = self
            .db
            .query_row(
                "SELECT root, detector_version FROM folders WHERE id = ?1",
                [folder],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or(Error::NotWatched)?;
        let root = PathBuf::from(root);
        let mut known = self.known_files(folder)?;
        // An unplugged drive can leave an empty folder behind.
        let is_empty = match std::fs::read_dir(&root) {
            Ok(mut entries) => entries.next().is_none(),
            Err(_) => return Err(Error::Unreachable(root)),
        };
        if is_empty && known.values().any(|file| !file.missing) {
            return Err(Error::Unreachable(root));
        }

        let rules_changed = detector != detect::VERSION;
        let mut report = ScanReport::default();
        let mut locator = Locator::default();
        let mut batch = Vec::new();
        // False once something could not be read that the next scan should retry.
        let mut complete = true;
        let mut unreadable = Vec::new();
        let mut walk = WalkDir::new(&root).into_iter();
        while let Some(entry) = walk.next() {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    report.unreadable += 1;
                    complete = false;
                    unreadable.push(error.path().unwrap_or(&root).to_owned());
                    continue;
                }
            };
            if entry.file_type().is_dir() {
                if entry.depth() > 0 && is_skipped_folder(entry.path(), &mut locator) {
                    walk.skip_current_dir();
                }
                continue;
            }
            let Some(kind) = entry.file_name().to_str().and_then(detect::kind_of) else {
                continue;
            };
            if !entry.file_type().is_file() {
                continue;
            }
            let Some(rel_path) = relative(&root, entry.path()) else {
                report.unreadable += 1;
                continue;
            };
            let Ok(metadata) = entry.metadata() else {
                report.unreadable += 1;
                complete = false;
                unreadable.push(entry.path().to_owned());
                continue;
            };

            report.found += 1;
            progress(report.found);
            let before = known.remove(&path_key(&rel_path));
            let place = entry.path().parent().map_or(App::Other, |f| locator.app(f));
            let file = examine(
                rel_path,
                entry.path(),
                &metadata,
                kind,
                place,
                before.as_ref(),
                rules_changed,
            );
            match (&before, file) {
                (_, Ok(None)) => {}
                // Stays as it was; the next scan tries again.
                (_, Err(_)) => {
                    report.unreadable += 1;
                    complete = false;
                }
                (Some(_), Ok(Some(file))) => {
                    report.changed += 1;
                    batch.push(file);
                }
                (None, Ok(Some(file))) => {
                    report.added += 1;
                    batch.push(file);
                }
            }
            if batch.len() >= BATCH {
                self.store(folder, &mut batch)?;
            }
        }
        self.store(folder, &mut batch)?;
        if !report.cancelled {
            let gone = known
                .into_values()
                .filter(|file| {
                    let path = root.join(&file.rel_path);
                    !unreadable.iter().any(|bad| path.starts_with(bad))
                })
                .collect::<Vec<_>>();
            report.removed = self.forget(&gone)?;
            if complete {
                self.db.execute(
                    "UPDATE folders SET detector_version = ?1 WHERE id = ?2",
                    params![detect::VERSION, folder],
                )?;
            }
        }
        Ok(report)
    }

    fn known_files(&self, folder: FolderId) -> Result<HashMap<String, Known>, Error> {
        let mut query = self.db.prepare(
            "SELECT rel_path, id, size, modified_ms, app, kind, format, missing
             FROM assets WHERE folder_id = ?1",
        )?;
        let rows = query.query_map([folder], |row| {
            let rel_path: String = row.get(0)?;
            Ok((
                path_key(&rel_path),
                Known {
                    rel_path,
                    id: row.get(1)?,
                    size: row.get(2)?,
                    modified_ms: row.get(3)?,
                    app: row.get(4)?,
                    kind: row.get(5)?,
                    format: row.get(6)?,
                    missing: row.get(7)?,
                },
            ))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn store(&mut self, folder: FolderId, batch: &mut Vec<Found>) -> Result<(), Error> {
        if batch.is_empty() {
            return Ok(());
        }
        let tx = self.write()?;
        // It may have been removed since the scan started.
        if !tx
            .prepare_cached("SELECT 1 FROM folders WHERE id = ?1")?
            .exists([folder])?
        {
            return Err(Error::NotWatched);
        }
        for file in batch.drain(..) {
            let name = file.rel_path.rsplit('/').next().unwrap_or_default();
            let content = file.content.as_ref();
            // Never INSERT OR REPLACE: that would delete the row and its tags.
            if let Some(id) = file.id {
                // Its spelling may have changed; then it is still the same file.
                tx.prepare_cached(
                    "UPDATE OR IGNORE assets SET rel_path = ?1, name = ?2
                     WHERE id = ?3 AND rel_path <> ?1",
                )?
                .execute(params![file.rel_path, name, id])?;
            }
            let id: AssetId = tx
                .prepare_cached(
                    "INSERT INTO assets (folder_id, rel_path, name, app, kind, size,
                                         modified_ms, format, title, category)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
                             ifnull(?8, ''), ifnull(?9, ''), ifnull(?10, ''))
                     ON CONFLICT (folder_id, rel_path) DO UPDATE SET
                         app = excluded.app, kind = excluded.kind, size = excluded.size,
                         modified_ms = excluded.modified_ms, missing = 0,
                         format = ifnull(?8, format), title = ifnull(?9, title),
                         category = ifnull(?10, category)
                     RETURNING id",
                )?
                .query_row(
                    params![
                        folder,
                        file.rel_path,
                        name,
                        file.app,
                        file.kind,
                        file.size,
                        file.modified_ms,
                        content.map(|c| &c.format),
                        content.map(|c| &c.title),
                        content.map(|c| &c.category),
                    ],
                    |row| row.get(0),
                )?;
            rebuild_search_text(&tx, id)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Hides or deletes files that are gone. Returns how many of them were not
    /// known to be missing before.
    fn forget(&mut self, gone: &[Known]) -> Result<u64, Error> {
        for some in gone.chunks(BATCH) {
            let tx = self.write()?;
            for file in some {
                // Decided here and not from the state at the start of the scan:
                // the user may have tagged the file in the meantime.
                let hidden = tx
                    .prepare_cached(&format!(
                        "UPDATE assets SET missing = 1 WHERE id = ?1 AND {ANNOTATED}"
                    ))?
                    .execute([file.id])?;
                if hidden == 0 {
                    tx.prepare_cached("DELETE FROM assets WHERE id = ?1")?
                        .execute([file.id])?;
                }
            }
            tx.commit()?;
        }
        Ok(gone.iter().filter(|file| !file.missing).count() as u64)
    }
}

/// Decides whether a file has to be written to the index, and with what. An error
/// means that its content cannot be read now.
fn examine(
    rel_path: String,
    path: &Path,
    metadata: &Metadata,
    kind: Kind,
    place: App,
    before: Option<&Known>,
    rules_changed: bool,
) -> std::io::Result<Option<Found>> {
    let size = i64::try_from(metadata.len()).unwrap_or(i64::MAX);
    let modified_ms = modified_ms(metadata);
    // A file in the cloud cannot be read again, so it keeps its details.
    let keep = !rules_changed || is_in_the_cloud(metadata);
    let same = before.filter(|b| keep && b.size == size && b.modified_ms == modified_ms);
    let content = match same {
        Some(_) => None,
        None if detect::has_content(kind) && !is_in_the_cloud(metadata) => {
            Some(detect::read_content(path, metadata.len())?)
        }
        None => Some(Content::default()),
    };
    let format = match (&content, same) {
        (Some(content), _) => content.format.as_str(),
        (None, Some(before)) => before.format.as_str(),
        (None, None) => "",
    };
    let (app, kind) = detect::classify(kind, format, place);
    if same.is_some_and(|b| b.rel_path == rel_path && b.app == app && b.kind == kind && !b.missing)
    {
        return Ok(None);
    }
    Ok(Some(Found {
        id: before.map(|b| b.id),
        rel_path,
        app,
        kind,
        size,
        modified_ms,
        content,
    }))
}

/// True for folders below a watched one that a scan does not enter.
pub(crate) fn is_skipped_folder(path: &Path, locator: &mut Locator) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    is_skipped_name(&name)
        // Marks build output such as Cargo's `target`.
        || path.join("CACHEDIR.TAG").exists()
        // Copies and caches that Musiton keeps beside a song.
        || (matches!(&*name, "autosave" | "peaks")
            && path.parent().is_some_and(|song| locator.is_song(song)))
}

/// The path below `root` with `/` between its parts, or `None` if it is not text.
fn relative(root: &Path, path: &Path) -> Option<String> {
    let parts: Vec<&str> = path
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect::<Option<_>>()?;
    Some(parts.join("/"))
}

/// What two spellings of the same file have in common. Windows ignores case.
fn path_key(rel_path: &str) -> String {
    if cfg!(windows) {
        rel_path.to_lowercase()
    } else {
        rel_path.to_owned()
    }
}

fn modified_ms(metadata: &Metadata) -> i64 {
    let Ok(time) = metadata.modified() else {
        return 0;
    };
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_millis()).unwrap_or(i64::MAX),
        Err(before) => i64::try_from(before.duration().as_millis()).map_or(i64::MIN, |ms| -ms),
    }
}

/// True if opening the file would download it, as with OneDrive placeholders.
#[cfg(windows)]
fn is_in_the_cloud(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    metadata.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
fn is_in_the_cloud(_: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Otherwise its tags would stay with a second entry under the old spelling.
    #[test]
    fn a_new_spelling_stays_the_same_file_even_when_the_rules_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Kick.wav");
        std::fs::write(&path, "").unwrap();
        let metadata = path.metadata().unwrap();
        let before = Known {
            id: AssetId(7),
            rel_path: "kick.wav".into(),
            size: 0,
            modified_ms: modified_ms(&metadata),
            app: App::Other,
            kind: Kind::Audio,
            format: String::new(),
            missing: false,
        };
        let look = |name: &str, rules_changed| {
            let (kind, place) = (Kind::Audio, App::Other);
            let before = Some(&before);
            examine(
                name.into(),
                &path,
                &metadata,
                kind,
                place,
                before,
                rules_changed,
            )
            .unwrap()
            .map(|found| found.id)
        };
        assert_eq!(look("kick.wav", false), None);
        assert_eq!(look("Kick.wav", false), Some(Some(AssetId(7))));
        assert_eq!(look("Kick.wav", true), Some(Some(AssetId(7))));
    }
}
