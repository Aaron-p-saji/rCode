#![forbid(unsafe_code)]
//! `oxide-workbench`: Pure-Rust Workbench state machine & subsystem coordinator
//! mirroring `microsoft/vscode/src/vs/workbench` (ADR-0002).

pub mod contrib;
pub mod explorer;
pub mod layout;
pub mod notifications;
pub mod quick_open;
pub mod themes;
#[cfg(feature = "desktop-ui")]
pub mod ui;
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
pub use explorer::{ExplorerNode, ExplorerTreeModel};
pub use layout::{ActivityView, EditorGroup, EditorTab, PanelTab, WorkbenchLayout};
pub use notifications::{NotificationCenter, NotificationItem, NotificationSeverity};
pub use quick_open::{fuzzy_score, QuickPickCategory, QuickPickItem, QuickPickModel};
pub use themes::{ColorTheme, ThemeRegistry};
pub use workbench::{detect_language_id, OxideWorkbench, WorkbenchError};
