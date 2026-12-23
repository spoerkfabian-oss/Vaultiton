//! Tables and their migrations. A released migration is never edited; changes
//! are appended.

use crate::Error;
use rusqlite::{Connection, TransactionBehavior};

/// SQL that is true for an asset the user added something to.
pub(crate) const ANNOTATED: &str = "(favorite <> 0 OR note <> '' \
     OR EXISTS (SELECT 1 FROM asset_tags WHERE asset_id = assets.id))";

const MIGRATIONS: &[&str] = &["
    CREATE TABLE folders (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        root TEXT NOT NULL UNIQUE,
        detector_version INTEGER NOT NULL
    );
    CREATE TABLE assets (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
        rel_path TEXT NOT NULL,
        name TEXT NOT NULL,
        app TEXT NOT NULL,
        kind TEXT NOT NULL,
        format TEXT NOT NULL,
        title TEXT NOT NULL,
        category TEXT NOT NULL,
        size INTEGER NOT NULL,
        modified_ms INTEGER NOT NULL,
        favorite INTEGER NOT NULL DEFAULT 0,
        note TEXT NOT NULL DEFAULT '',
        missing INTEGER NOT NULL DEFAULT 0,
        search_text TEXT NOT NULL DEFAULT '',
        UNIQUE (folder_id, rel_path)
    );
    CREATE INDEX assets_by_name ON assets (name COLLATE NOCASE);
    CREATE INDEX assets_by_date ON assets (modified_ms);
    CREATE TABLE tags (
        id INTEGER PRIMARY KEY,
        key TEXT NOT NULL UNIQUE,
        name TEXT NOT NULL
    );
    CREATE TABLE asset_tags (
        asset_id INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
        tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
        PRIMARY KEY (asset_id, tag_id)
    ) WITHOUT ROWID;
    CREATE INDEX asset_tags_by_tag ON asset_tags (tag_id);
    CREATE VIRTUAL TABLE assets_fts USING fts5 (
        search_text, content = 'assets', content_rowid = 'id', tokenize = 'trigram'
    );
    CREATE TRIGGER assets_added AFTER INSERT ON assets BEGIN
        INSERT INTO assets_fts (rowid, search_text) VALUES (new.id, new.search_text);
    END;
    CREATE TRIGGER assets_removed AFTER DELETE ON assets BEGIN
        INSERT INTO assets_fts (assets_fts, rowid, search_text)
            VALUES ('delete', old.id, old.search_text);
    END;
    CREATE TRIGGER assets_changed AFTER UPDATE OF search_text ON assets BEGIN
        INSERT INTO assets_fts (assets_fts, rowid, search_text)
            VALUES ('delete', old.id, old.search_text);
        INSERT INTO assets_fts (rowid, search_text) VALUES (new.id, new.search_text);
    END;
"];

/// Brings the database up to date, or refuses one from a newer program.
pub(crate) fn migrate(db: &mut Connection) -> Result<(), Error> {
    // Taken first, so that two programs starting at once cannot both migrate.
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = tx.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))?;
    let done = usize::try_from(version)
        .ok()
        .filter(|done| *done <= MIGRATIONS.len())
        .ok_or(Error::NewerDatabase)?;
    for step in &MIGRATIONS[done..] {
        tx.execute_batch(step)?;
    }
    if done < MIGRATIONS.len() {
        tx.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
    }
    tx.commit()?;
    Ok(())
}
