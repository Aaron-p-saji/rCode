#![forbid(unsafe_code)]
//! `oxide-workbench`: Pure-Rust Workbench state machine & subsystem coordinator
//! mirroring `microsoft/vscode/src/vs/workbench` (ADR-0002).

pub mod contrib;
pub mod layout;
pub mod themes;
pub mod workbench;

pub use contrib::git::{GitChangeEntry, GitError, GitFileStatus, GitRepoStatus, GitScmService};
pub use contrib::search::{
    ReplaceSummary, SearchError, SearchMatch, SearchQuery, SearchResponse, WorkspaceSearchService,
};
pub use contrib::terminal::{
    default_shell_program, PtyHostService, TerminalError, TerminalScreenBuffer, TerminalSnapshot,
};
pub use contrib::watcher::{
    FileWatcherService, WatchEvent, WatchEventKind, WatcherConfig, WatcherError,
};
pub use layout::{ActivityView, EditorGroup, EditorTab, PanelTab, WorkbenchLayout};
pub use themes::{ColorTheme, ThemeRegistry};
pub use workbench::{OxideWorkbench, WorkbenchError};
