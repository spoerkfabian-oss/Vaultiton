use std::path::PathBuf;

/// Everything that can go wrong in the index. The messages are shown to the user.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// SQLite reported a problem.
    #[error("The archive's database reported a problem: {0}")]
    Database(#[from] rusqlite::Error),
    /// The folder for the database could not be created.
    #[error("Cannot create the data folder {}: {source}", path.display())]
    DataFolder {
        /// The folder that could not be created.
        path: PathBuf,
        /// The reason given by the system.
        source: std::io::Error,
    },
    /// The database was written by a newer version of the program.
    #[error("This archive was last used by a newer version of Vaultiton. Please update Vaultiton.")]
    NewerDatabase,
    /// The path is not a folder, or it cannot be opened.
    #[error("{} is not a folder that can be opened.", .0.display())]
    NotAFolder(PathBuf),
    /// The path contains characters that are not valid text.
    #[error("The name of {} contains characters that are not valid text. Please rename it.", .0.display())]
    PathNotText(PathBuf),
    /// The folder is already covered by a watched folder.
    #[error("{} is already in the archive through {}.", path.display(), by.display())]
    AlreadyWatched {
        /// The folder that was to be added.
        path: PathBuf,
        /// The watched folder that covers it.
        by: PathBuf,
    },
    /// The folder is not reachable right now. Nothing was changed in the index.
    #[error("{} cannot be reached. Is the drive connected? Your archive was kept as it was.", .0.display())]
    Unreachable(PathBuf),
    /// The folder is no longer part of the archive.
    #[error("This folder is no longer in the archive.")]
    NotWatched,
    /// A tag without any visible character.
    #[error("A tag needs a name.")]
    EmptyTag,
}

impl Error {
    /// True if a search was stopped through its interrupt handle.
    pub fn is_interrupted(&self) -> bool {
        matches!(self, Self::Database(error)
            if error.sqlite_error_code() == Some(rusqlite::ErrorCode::OperationInterrupted))
    }
}
