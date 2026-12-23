//! Finds files in the index.

use crate::annotate::tag_key;
use crate::model::{App, AssetId, Kind};
use crate::{Error, Library};
use rusqlite::params_from_iter;
use rusqlite::types::Value;
use std::path::PathBuf;

/// The trigram index only knows pieces of this many characters.
const TRIGRAM: usize = 3;

/// More words than anyone types. SQLite limits the length of a condition.
const MAX_WORDS: usize = 32;

/// What to look for. The default finds everything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Words that must all appear, in any order and any case, in the name, folder,
    /// tags, note or JSON details. Parts of words count.
    pub text: String,
    /// Only files of this program.
    pub app: Option<App>,
    /// Only files of this type.
    pub kind: Option<Kind>,
    /// Only favourites.
    pub favorites: bool,
    /// Only files with this tag.
    pub tag: Option<String>,
    /// Order of the results.
    pub sort: Sort,
}

/// Order of search results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// By file name.
    #[default]
    Name,
    /// Last changed first.
    Newest,
}

/// One file in a search result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    /// Its id.
    pub id: AssetId,
    /// Where it is.
    pub path: PathBuf,
    /// File name.
    pub name: String,
    /// Watched folder and the way from there, such as `Sounds/Drums`.
    pub folder: String,
    /// The program it belongs to.
    pub app: App,
    /// What it is.
    pub kind: Kind,
    /// Name found inside the file; often empty.
    pub title: String,
    /// Category found inside the file; often empty.
    pub category: String,
    /// Bytes.
    pub size: u64,
    /// Last change, in milliseconds since 1970 (UTC).
    pub modified_ms: i64,
}

/// The first files that match, and how many there are in total.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchPage {
    /// At most as many as were asked for.
    pub assets: Vec<Asset>,
    /// All matching files.
    pub total: u64,
}

impl Library {
    /// Finds files. Missing files are left out.
    pub fn search(&self, query: &Query, limit: u32) -> Result<SearchPage, Error> {
        let (condition, mut values) = conditions(query);
        // One transaction, so that both answers describe the same state.
        let tx = self.db.unchecked_transaction()?;
        let total: i64 = tx
            .prepare_cached(&format!("SELECT COUNT(*) FROM assets WHERE {condition}"))?
            .query_row(params_from_iter(&values), |row| row.get(0))?;

        let order = match query.sort {
            Sort::Name => "name COLLATE NOCASE, assets.id",
            Sort::Newest => "modified_ms DESC, assets.id DESC",
        };
        values.push(Value::from(limit));
        let assets = tx
            .prepare_cached(&format!(
                "SELECT assets.id, root, rel_path, name, app, kind, title, category, size,
                        modified_ms
                 FROM assets JOIN folders ON folders.id = folder_id
                 WHERE {condition} ORDER BY {order} LIMIT ?"
            ))?
            .query_map(params_from_iter(&values), asset)?
            .collect::<Result<_, _>>()?;
        Ok(SearchPage {
            assets,
            total: total.unsigned_abs(),
        })
    }
}

fn asset(row: &rusqlite::Row<'_>) -> rusqlite::Result<Asset> {
    let root = PathBuf::from(row.get::<_, String>(1)?);
    let rel_path: String = row.get(2)?;
    let mut folder = root
        .file_name()
        .map_or_else(|| root.to_string_lossy(), |name| name.to_string_lossy())
        .into_owned();
    if let Some((inside, _)) = rel_path.rsplit_once('/') {
        folder = format!("{folder}/{inside}");
    }
    let mut path = root;
    path.extend(rel_path.split('/'));
    Ok(Asset {
        id: row.get(0)?,
        path,
        name: row.get(3)?,
        folder,
        app: row.get(4)?,
        kind: row.get(5)?,
        title: row.get(6)?,
        category: row.get(7)?,
        size: row.get::<_, i64>(8)?.unsigned_abs(),
        modified_ms: row.get(9)?,
    })
}

/// Translates a query into an SQL condition and the values for its `?`.
fn conditions(query: &Query) -> (String, Vec<Value>) {
    let mut sql = vec!["missing = 0"];
    let mut values = Vec::new();

    let text = query.text.to_lowercase();
    let (long, short): (Vec<&str>, Vec<&str>) = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .take(MAX_WORDS)
        .partition(|word| word.chars().count() >= TRIGRAM);
    if !long.is_empty() {
        sql.push("assets.id IN (SELECT rowid FROM assets_fts WHERE assets_fts MATCH ?)");
        // Quoted, so that nothing the user types is read as search syntax.
        let words: Vec<_> = long
            .iter()
            .map(|word| format!("\"{}\"", word.replace('"', "\"\"")))
            .collect();
        values.push(Value::from(words.join(" AND ")));
    }
    for word in short {
        sql.push("instr(search_text, ?) > 0");
        values.push(Value::from(word.to_owned()));
    }
    if let Some(app) = query.app {
        sql.push("app = ?");
        values.push(Value::from(app.key().to_owned()));
    }
    if let Some(kind) = query.kind {
        sql.push("kind = ?");
        values.push(Value::from(kind.key().to_owned()));
    }
    if query.favorites {
        sql.push("favorite <> 0");
    }
    if let Some(tag) = &query.tag {
        sql.push(
            "assets.id IN (SELECT asset_id FROM asset_tags
                           JOIN tags ON tags.id = tag_id WHERE tags.key = ?)",
        );
        values.push(Value::from(tag_key(tag)));
    }
    (sql.join(" AND "), values)
}
