use std::path::PathBuf;
use vault_core::{App, FolderId, Kind, Sort};

/// Everything the user can do. The view returns these; only `VaultApp` acts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Open the system's folder dialog.
    PickFolder,
    /// Watch this folder.
    AddFolder(PathBuf),
    /// Ask whether to stop watching this folder.
    AskRemoveFolder(FolderId),
    /// Yes, stop watching the folder that was asked about.
    ConfirmRemoveFolder,
    /// No, keep it.
    KeepFolder,
    /// Look for new and changed files in all folders.
    Rescan,
    /// Stop all scans.
    CancelScans,
    /// Search for this text.
    SetText(String),
    /// Show only this program's files, or all.
    SetApp(Option<App>),
    /// Show only this type, or all.
    SetKind(Option<Kind>),
    /// Change the order.
    SetSort(Sort),
    /// Remove the search text and all filters.
    ClearFilters,
    /// Hide the messages.
    DismissProblems,
}
