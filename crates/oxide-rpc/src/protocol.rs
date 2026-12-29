//! Canonical `MainContext` & `ExtHostContext` proxy identifiers (`extHost.protocol.ts`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Main Thread RPC proxies hosted by OxideCode Workbench (invoked by extensions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u16)]
pub enum MainContextId {
    MainThreadCommands = 1,
    MainThreadConfiguration = 2,
    MainThreadDocuments = 3,
    MainThreadTextEditors = 4,
    MainThreadBulkEdits = 5,
    MainThreadDiagnostics = 6,
    MainThreadLanguageFeatures = 7,
    MainThreadMessageService = 8,
    MainThreadQuickOpen = 9,
    MainThreadStatusBar = 10,
    MainThreadOutputService = 11,
    MainThreadTreeViews = 12,
    MainThreadFileSystem = 13,
    MainThreadWorkspace = 14,
    MainThreadTerminalService = 15,
    MainThreadDebugService = 16,
    MainThreadScm = 17,
    MainThreadWebviews = 18,
    MainThreadSecretState = 19,
    MainThreadAuthentication = 20,
    MainThreadNotebooks = 21,
    MainThreadLanguageModels = 22,
    MainThreadChatAgents = 23,
    MainThreadMcp = 24,
    MainThreadTask = 25,
    MainThreadTesting = 26,
    MainThreadComments = 27,
    MainThreadNativeOps = 28,
}

impl MainContextId {
    pub fn as_proxy_name(self) -> &'static str {
        match self {
            Self::MainThreadCommands => "MainThreadCommands",
            Self::MainThreadConfiguration => "MainThreadConfiguration",
            Self::MainThreadDocuments => "MainThreadDocuments",
            Self::MainThreadTextEditors => "MainThreadTextEditors",
            Self::MainThreadBulkEdits => "MainThreadBulkEdits",
            Self::MainThreadDiagnostics => "MainThreadDiagnostics",
            Self::MainThreadLanguageFeatures => "MainThreadLanguageFeatures",
            Self::MainThreadMessageService => "MainThreadMessageService",
            Self::MainThreadQuickOpen => "MainThreadQuickOpen",
            Self::MainThreadStatusBar => "MainThreadStatusBar",
            Self::MainThreadOutputService => "MainThreadOutputService",
            Self::MainThreadTreeViews => "MainThreadTreeViews",
            Self::MainThreadFileSystem => "MainThreadFileSystem",
            Self::MainThreadWorkspace => "MainThreadWorkspace",
            Self::MainThreadTerminalService => "MainThreadTerminalService",
            Self::MainThreadDebugService => "MainThreadDebugService",
            Self::MainThreadScm => "MainThreadSCM",
            Self::MainThreadWebviews => "MainThreadWebviews",
            Self::MainThreadSecretState => "MainThreadSecretState",
            Self::MainThreadAuthentication => "MainThreadAuthentication",
            Self::MainThreadNotebooks => "MainThreadNotebook",
            Self::MainThreadLanguageModels => "MainThreadLanguageModels",
            Self::MainThreadChatAgents => "MainThreadChatAgents2",
            Self::MainThreadMcp => "MainThreadMcp",
            Self::MainThreadTask => "MainThreadTask",
            Self::MainThreadTesting => "MainThreadTesting",
            Self::MainThreadComments => "MainThreadComments",
            Self::MainThreadNativeOps => "MainThreadNativeOps",
        }
    }
}

/// Extension Host RPC proxies hosted inside `oxide-ext-host` (invoked by Workbench).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u16)]
pub enum ExtHostContextId {
    ExtHostExtensionService = 101,
    ExtHostCommands = 102,
    ExtHostConfiguration = 103,
    ExtHostDocumentsAndEditors = 104,
    ExtHostDocuments = 105,
    ExtHostLanguageFeatures = 106,
    ExtHostQuickOpen = 107,
    ExtHostTreeViews = 108,
    ExtHostFileSystem = 109,
    ExtHostWorkspace = 110,
    ExtHostTerminalService = 111,
    ExtHostDebugService = 112,
    ExtHostWebviews = 113,
    ExtHostSecretState = 114,
    ExtHostAuthentication = 115,
    ExtHostTask = 116,
    ExtHostScm = 117,
    ExtHostTesting = 118,
}

impl ExtHostContextId {
    pub fn as_proxy_name(self) -> &'static str {
        match self {
            Self::ExtHostExtensionService => "ExtHostExtensionService",
            Self::ExtHostCommands => "ExtHostCommands",
            Self::ExtHostConfiguration => "ExtHostConfiguration",
            Self::ExtHostDocumentsAndEditors => "ExtHostDocumentsAndEditors",
            Self::ExtHostDocuments => "ExtHostDocuments",
            Self::ExtHostLanguageFeatures => "ExtHostLanguageFeatures",
            Self::ExtHostQuickOpen => "ExtHostQuickOpen",
            Self::ExtHostTreeViews => "ExtHostTreeViews",
            Self::ExtHostFileSystem => "ExtHostFileSystem",
            Self::ExtHostWorkspace => "ExtHostWorkspace",
            Self::ExtHostTerminalService => "ExtHostTerminalService",
            Self::ExtHostDebugService => "ExtHostDebugService",
            Self::ExtHostWebviews => "ExtHostWebviews",
            Self::ExtHostSecretState => "ExtHostSecretState",
            Self::ExtHostAuthentication => "ExtHostAuthentication",
            Self::ExtHostTask => "ExtHostTask",
            Self::ExtHostScm => "ExtHostScm",
            Self::ExtHostTesting => "ExtHostTesting",
        }
    }
}

/// JSON payload inside `RequestJsonArgs` / `RequestJsonArgsWithCancellation` frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcRequestBody {
    pub rpc_id: u16,
    pub method: String,
    #[serde(default)]
    pub args: Vec<Value>,
}

/// Structured error returned inside `ReplyErrError` frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcErrorBody {
    pub name: String,
    pub message: String,
    #[serde(default)]
    pub code: Option<String>,
}
