#![forbid(unsafe_code)]
//! `oxide-workbench`: Pure-Rust Workbench state machine & subsystem coordinator
//! mirroring `microsoft/vscode/src/vs/workbench` (ADR-0002).

pub mod a11y;
pub mod contrib;
pub mod diagnostics;
pub mod explorer;
pub mod layout;
pub mod notifications;
pub mod output;
pub mod quick_open;
pub mod rpc_handlers;
pub mod themes;
#[cfg(feature = "desktop-ui")]
pub mod ui;
pub mod workbench;

pub use a11y::{
    audit_workbench_accessibility, workbench_landmarks, AccessibilityAuditReport,
    AccessibleLandmark, AriaRole,
};
pub use contrib::ai_mcp::{
    AiMcpRegistry, ChatParticipantRecord, ChatTurnRecord, LanguageModelInfo, LanguageModelToolDef,
    McpServerDefinition,
};
pub use contrib::dap::{
    read_dap_message, write_dap_message, DapClient, DapError, DebugAdapterSpec, DebugManager,
    DebugSessionSnapshot, DebugSessionStatus, DebugThread, DebugVariable, LaunchConfiguration,
    SourceBreakpoint, StackFrame,
};
pub use contrib::git::{
    GitBranchInfo, GitChangeEntry, GitError, GitFileStatus, GitRepoStatus, GitScmService,
};
pub use contrib::git_pro::{
    BlameLineInfo, CommitDetail, CommitFileStat, CommitGraphRow, ContributorStat, FileBlameMap,
    GitGraphData, GitProService, GitRefBadge, GitRefKind, GitRemoteInfo, GitTagInfo,
    GitWorktreeInfo, GraphEdge, RefComparison, StashEntry, SwimlaneNode,
};
pub use contrib::lsp::{
    read_lsp_message, write_lsp_message, LspClient, LspCompletionItem, LspError, LspHover,
    LspLocation, LspManager, LspServerSpec,
};
pub use contrib::notebook::{
    NotebookCell, NotebookCellKind, NotebookCellOutput, NotebookControllerRecord, NotebookDocument,
    NotebookError, NotebookService,
};
pub use contrib::remote::{
    connect_remote_server, start_remote_server, RemoteError, RemoteServerConfig,
    RunningRemoteServer,
};
pub use contrib::search::{
    ReplaceSummary, SearchError, SearchMatch, SearchQuery, SearchResponse, WorkspaceSearchService,
};
pub use contrib::tasks::{TaskDefinition, TaskExecutionStatus, TaskRunRecord, TaskService};
pub use contrib::terminal::{
    default_shell_program, PtyHostService, TerminalCellSpan, TerminalColor, TerminalError,
    TerminalProcessInfo, TerminalScreenBuffer, TerminalSnapshot,
};
pub use contrib::testing::{
    CommentThreadRecord, CommentThreadStore, ReviewComment, ScmProviderRecord, ScmProviderStore,
    ScmResourceGroup, TestControllerRecord, TestControllerStore, TestItemRecord, TestRunState,
};
pub use contrib::watcher::{
    FileWatcherService, WatchEvent, WatchEventKind, WatcherConfig, WatcherError,
};
pub use contrib::webview::{
    build_vscode_theme_css, CustomEditorRegistration, WebviewPanelOptions, WebviewPanelRecord,
    WebviewPanelStore, WebviewResourcePolicy, WebviewSecurityError, ACQUIRE_VSCODE_API_JS,
    WEBVIEW_RESOURCE_SCHEME,
};
pub use diagnostics::{DiagnosticStore, WorkspaceDiagnostic};
pub use explorer::{ExplorerNode, ExplorerTreeModel};
pub use layout::{ActivityView, EditorGroup, EditorTab, PanelTab, WorkbenchLayout};
pub use notifications::{NotificationCenter, NotificationItem, NotificationSeverity};
pub use output::{
    LanguageFeatureKind, LanguageFeatureRegistry, LanguageProviderRegistration, OutputChannelStore,
    StatusBarEntry, StatusBarStore,
};
pub use quick_open::{fuzzy_score, QuickPickCategory, QuickPickItem, QuickPickModel};
pub use rpc_handlers::bind_main_thread_rpc;
pub use themes::{ColorTheme, ThemeRegistry};
pub use workbench::{detect_language_id, normalize_fs_path, OxideWorkbench, WorkbenchError};
