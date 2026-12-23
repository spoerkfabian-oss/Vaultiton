//! What the user adds to files: favourites, notes and tags. All of it is stored
//! in the index, never in the files.

use crate::library::rebuild_search_text;
use crate::model::AssetId;
use crate::{Error, Library};
use rusqlite::params;

/// Everything the user added to one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Annotations {
    /// Marked as a favourite.
    pub favorite: bool,
    /// Free text.
    pub note: String,
    /// Tags, by name.
    pub tags: Vec<String>,
}

impl Library {
    /// Marks files as favourites, or takes the mark away.
    pub fn set_favorite(&mut self, assets: &[AssetId], favorite: bool) -> Result<(), Error> {
        let tx = self.write()?;
        let mut gone = 0;
        for id in assets {
            let changed = tx
                .prepare_cached("UPDATE assets SET favorite = ?1 WHERE id = ?2")?
                .execute(params![favorite, id])?;
            gone += usize::from(changed == 0);
        }
        tx.commit()?;
        none_gone(gone)
    }

    /// Replaces the note of a file. An empty text removes it.
    pub fn set_note(&mut self, asset: AssetId, note: &str) -> Result<(), Error> {
        let tx = self.write()?;
        let changed = tx.execute(
            "UPDATE assets SET note = ?1 WHERE id = ?2",
            params![note.trim(), asset],
        )?;
        if changed > 0 {
            rebuild_search_text(&tx, asset)?;
        }
        tx.commit()?;
        none_gone(usize::from(changed == 0))
    }

    /// Gives files a tag. Files that already have it stay as they are.
    pub fn add_tag(&mut self, assets: &[AssetId], tag: &str) -> Result<(), Error> {
        let tag = tag.split_whitespace().collect::<Vec<_>>().join(" ");
        if tag.is_empty() {
            return Err(Error::EmptyTag);
        }
        let tx = self.write()?;
        let key = tag_key(&tag);
        tx.execute(
            "INSERT OR IGNORE INTO tags (key, name) VALUES (?1, ?2)",
            [&key, &tag],
        )?;
        let mut gone = 0;
        for id in assets {
            let known = tx
                .prepare_cached("SELECT 1 FROM assets WHERE id = ?1")?
                .exists([id])?;
            if !known {
                gone += 1;
                continue;
            }
            let changed = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO asset_tags (asset_id, tag_id)
                     SELECT ?1, id FROM tags WHERE key = ?2",
                )?
                .execute(params![id, key])?;
            if changed > 0 {
                rebuild_search_text(&tx, *id)?;
            }
        }
        drop_unused_tags(&tx)?;
        tx.commit()?;
        none_gone(gone)
    }

    /// Takes a tag away from files.
    pub fn remove_tag(&mut self, assets: &[AssetId], tag: &str) -> Result<(), Error> {
        let tx = self.write()?;
        for id in assets {
            let changed = tx
                .prepare_cached(
                    "DELETE FROM asset_tags WHERE asset_id = ?1
                     AND tag_id = (SELECT id FROM tags WHERE key = ?2)",
                )?
                .execute(params![id, tag_key(tag)])?;
            if changed > 0 {
                rebuild_search_text(&tx, *id)?;
            }
        }
        drop_unused_tags(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// Everything the user added to a file. Empty for an unknown file.
    pub fn annotations(&self, asset: AssetId) -> Result<Annotations, Error> {
        let mut found = Annotations::default();
        self.db
            .prepare("SELECT favorite, note FROM assets WHERE id = ?1")?
            .query_map([asset], |row| {
                found.favorite = row.get(0)?;
                found.note = row.get(1)?;
                Ok(())
            })?
            .collect::<Result<(), _>>()?;
        found.tags = self
            .db
            .prepare(
                "SELECT name FROM tags JOIN asset_tags ON tag_id = tags.id
                 WHERE asset_id = ?1 ORDER BY key",
            )?
            .query_map([asset], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(found)
    }
}

/// Tags that differ only in case are the same. SQLite itself would see that only
/// for the letters A to Z.
pub(crate) fn tag_key(tag: &str) -> String {
    tag.to_lowercase()
}

fn none_gone(gone: usize) -> Result<(), Error> {
    match gone {
        0 => Ok(()),
        gone => Err(Error::FilesGone(gone)),
    }
}

fn drop_unused_tags(tx: &rusqlite::Transaction<'_>) -> Result<(), Error> {
    tx.execute(
        "DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM asset_tags)",
        [],
    )?;
    Ok(())
}
