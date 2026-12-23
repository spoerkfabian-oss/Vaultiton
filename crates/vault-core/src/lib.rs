//! Data model, scanner, index and search of Vaultiton. Knows nothing about the UI.
//!
//! Files in watched folders are only ever read. Everything the user adds (tags,
//! favourites, notes) lives in the SQLite index.

mod annotate;
mod detect;
mod error;
mod library;
mod model;
mod scan;
mod schema;
mod search;

pub use annotate::Annotations;
pub use error::Error;
pub use library::{Added, Library};
pub use model::{App, AssetId, Folder, FolderId, Kind};
pub use rusqlite::InterruptHandle;
pub use scan::ScanReport;
pub use search::{Asset, Query, SearchPage, Sort};
