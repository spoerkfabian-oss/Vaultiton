use crate::detect::Locator;
use crate::model::{AssetId, Folder, FolderId};
use crate::schema::{self, ANNOTATED};
use crate::{Error, detect, scan};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// How long one connection waits for another one's write. Most take milliseconds,
/// but taking over a folder with 100,000 files takes seconds.
const BUSY_TIMEOUT: Duration = Duration::from_secs(120);

/// A connection to the index. Each thread opens its own.
pub struct Library {
    pub(crate) db: Connection,
}

/// Result of adding a folder.
#[derive(Debug, PartialEq, Eq)]
pub struct Added {
    /// The new folder.
    pub id: FolderId,
    /// Watched folders inside it, which are now part of it.
    pub absorbed: Vec<FolderId>,
}

impl Library {
    /// Opens the index for reading and writing. Creates it if needed.
    pub fn open(file: &Path) -> Result<Self, Error> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|source| Error::DataFolder {
                path: folder.to_owned(),
                source,
            })?;
        }
        let mut db = connect(file)?;
        // Checked before anything is written: a newer database stays untouched.
        schema::migrate(&mut db)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        Ok(Self { db })
    }

    /// Opens an index that [`Library::open`] has prepared, for searching only.
    pub fn open_reader(file: &Path) -> Result<Self, Error> {
        let db = connect(file)?;
        db.pragma_update(None, "query_only", true)?;
        Ok(Self { db })
    }

    /// All watched folders, by path.
    pub fn folders(&self) -> Result<Vec<Folder>, Error> {
        let sql = format!(
            "SELECT folders.id, root, COUNT(assets.id) FILTER (WHERE missing = 0),
                    COUNT(assets.id) FILTER (WHERE {ANNOTATED})
             FROM folders LEFT JOIN assets ON folder_id = folders.id
             GROUP BY folders.id ORDER BY root COLLATE NOCASE"
        );
        let mut query = self.db.prepare(&sql)?;
        let rows = query.query_map([], |row| {
            Ok(Folder {
                id: row.get(0)?,
                root: PathBuf::from(row.get::<_, String>(1)?),
                files: row.get::<_, i64>(2)?.unsigned_abs(),
                annotated: row.get::<_, i64>(3)?.unsigned_abs(),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Watches a folder. Watched folders inside it become part of it and keep
    /// their tags, favourites and notes.
    pub fn add_folder(&mut self, path: &Path) -> Result<Added, Error> {
        let root: PathBuf = absolute(path)
            .map_err(|_| Error::NotAFolder(path.to_owned()))?
            .components()
            .collect();
        if !root.is_dir() {
            return Err(Error::NotAFolder(root));
        }
        let text = root
            .to_str()
            .ok_or_else(|| Error::PathNotText(root.clone()))?;

        let tx = self.write()?;
        let watched: Vec<(FolderId, String, i64)> = tx
            .prepare("SELECT id, root, detector_version FROM folders")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let mut inside = Vec::new();
        // The oldest rules that any file in the new folder was recognised with.
        let mut detector = detect::VERSION;
        for (id, other, version) in watched {
            let other = PathBuf::from(other);
            if reaches(&other, &root).is_some() {
                return Err(Error::AlreadyWatched {
                    path: root,
                    by: other,
                });
            }
            if let Some(prefix) = reaches(&root, &other) {
                inside.push((id, prefix));
                detector = detector.min(version);
            }
        }

        tx.execute(
            "INSERT INTO folders (root, detector_version) VALUES (?1, ?2)",
            params![text, detector],
        )?;
        let id = FolderId(tx.last_insert_rowid());
        for (child, prefix) in &inside {
            let moved: Vec<AssetId> = tx
                .prepare(
                    "UPDATE assets SET folder_id = ?1, rel_path = ?2 || '/' || rel_path
                     WHERE folder_id = ?3 RETURNING id",
                )?
                .query_map(params![id, prefix, child], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            for asset in moved {
                rebuild_search_text(&tx, asset)?;
            }
            tx.execute("DELETE FROM folders WHERE id = ?1", [child])?;
        }
        tx.commit()?;
        Ok(Added {
            id,
            absorbed: inside.into_iter().map(|(id, _)| id).collect(),
        })
    }

    /// Stops watching a folder. Its files stay on disk; their entries, tags,
    /// favourites and notes leave the index, so ask the user first.
    pub fn remove_folder(&mut self, id: FolderId) -> Result<(), Error> {
        self.db.execute("DELETE FROM folders WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Starts a write. Taking the lock at once avoids failing halfway through.
    pub(crate) fn write(&mut self) -> Result<Transaction<'_>, Error> {
        Ok(self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }
}

fn connect(file: &Path) -> Result<Connection, Error> {
    let db = Connection::open(file)?;
    db.busy_timeout(BUSY_TIMEOUT)?;
    db.pragma_update(None, "foreign_keys", true)?;
    db.set_prepared_statement_cache_capacity(64);
    Ok(db)
}

/// If a scan of `root` reaches `path`: the way there, with `/` between the parts
/// and empty for `root` itself. Links and folders the scanner skips are not
/// entered, so those can be watched on their own.
fn reaches(root: &Path, path: &Path) -> Option<String> {
    let mut rest = path.components();
    for part in root.components() {
        if !same_part(part, rest.next()?) {
            return None;
        }
    }
    let parts: Vec<&str> = rest
        .map(|part| part.as_os_str().to_str())
        .collect::<Option<_>>()?;
    let mut locator = Locator::default();
    let mut folder = root.to_owned();
    for part in &parts {
        folder.push(part);
        if folder.is_symlink() || scan::is_skipped_folder(&folder, &mut locator) {
            return None;
        }
    }
    Some(parts.join("/"))
}

/// Only paths with `..` are looked up on disk: that would also replace links and
/// Windows drive letters.
fn absolute(path: &Path) -> std::io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    if absolute.components().any(|c| c == Component::ParentDir) {
        return absolute.canonicalize();
    }
    Ok(absolute)
}

/// Windows ignores case in paths.
fn same_part(a: Component<'_>, b: Component<'_>) -> bool {
    if cfg!(windows) {
        a.as_os_str().to_string_lossy().to_lowercase()
            == b.as_os_str().to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Derives the text that searches look at. Must run in the same transaction as
/// every change to one of its sources.
pub(crate) fn rebuild_search_text(tx: &Transaction<'_>, id: AssetId) -> Result<(), Error> {
    let text = tx
        .prepare_cached(
            "SELECT root, rel_path, title, category, note,
                    (SELECT group_concat(name, char(10)) FROM asset_tags
                     JOIN tags ON tags.id = tag_id WHERE asset_id = assets.id)
             FROM assets JOIN folders ON folders.id = folder_id WHERE assets.id = ?1",
        )?
        .query_row([id], |row| {
            let root: String = row.get(0)?;
            let folder = Path::new(&root)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let mut parts = vec![folder];
            for column in 1..=4 {
                parts.push(row.get(column)?);
            }
            parts.push(row.get::<_, Option<String>>(5)?.unwrap_or_default());
            // Search words never contain a line break, so none matches across parts.
            Ok(parts.join("\n").to_lowercase())
        })?;
    tx.prepare_cached("UPDATE assets SET search_text = ?1 WHERE id = ?2")?
        .execute(params![text, id])?;
    Ok(())
}
