# OxideCode Extension Host RPC Protocol Specification (`RPC_PROTOCOL_SPEC.md`)

> **Crate**: `crates/oxide-rpc`
> **Code-OSS Reference**: `src/vs/workbench/api/common/extHost.protocol.ts` and `src/vs/workbench/services/extensions/common/rpcProtocol.ts`

---

## 1. Design Philosophy

Visual Studio Code's greatest architectural asset for ecosystem compatibility is that **extensions never touch the workbench memory space directly**. Every interaction between `vscode.*` extension code and the IDE crosses an explicit, asynchronous RPC boundary composed of:
1. **`MainContext` (`MainThread*Shape`)**: RPC targets hosted inside OxideCode's Workbench process, invoked *by* extensions.
2. **`ExtHostContext` (`ExtHost*Shape`)**: RPC targets hosted inside `oxide-ext-host` (embedded V8 or Tier 4 N-API Sidecar), invoked *by* OxideCode's Workbench.

By implementing a wire-faithful Rust representation of this exact protocol in `oxide-rpc`, **both** our Rust-embedded JS runtime (`deno_core`) **and** our Tier 4 N-API Sidecar Worker plug into the exact same `MainThread*` handlers without duplicating workbench logic!

---

## 2. Binary Framing & Wire Format

Every IPC packet over Unix Domain Socket / Windows Named Pipe / In-Memory Channel uses a 13-byte big-endian header matching Code-OSS `ProtocolMessage` framing:

```text
 0               1               5               9              13
 +---------------+---------------+---------------+---------------+-------------------+
 | MessageType   | RequestId     | Ack / Meta    | PayloadLen    | Payload Bytes ... |
 | (u8)          | (u32 BE)      | (u32 BE)      | (u32 BE)      | (PayloadLen B)    |
 +---------------+---------------+---------------+---------------+-------------------+
```

### `RpcMessageType` Enum (Code-OSS Parity)

| Discriminant | Variant | Direction | Semantics |
| :---: | :--- | :--- | :--- |
| `1` | `RequestJsonArgs` | Bidirectional | RPC call `(rpc_id, method, json_args)` without cancellation |
| `2` | `RequestJsonArgsWithCancellation` | Bidirectional | RPC call carrying a cancellable `req_id` |
| `3` | `RequestMixedArgs` | Bidirectional | RPC call mixing JSON args + zero-copy binary `VSBuffer` payloads |
| `4` | `RequestMixedArgsWithCancellation` | Bidirectional | Cancellable mixed JSON + binary call |
| `5` | `Acknowledged` | Bidirectional | Flow-control ACK confirming receipt of `req_id` |
| `6` | `Cancel` | Bidirectional | Triggers `CancellationToken` for in-flight `req_id` |
| `7` | `ReplyOkEmpty` | Bidirectional | Successful RPC response with `undefined`/`null` payload |
| `8` | `ReplyOkBuffer` | Bidirectional | Successful RPC response carrying raw binary `VSBuffer` |
| `9` | `ReplyOkJson` | Bidirectional | Successful RPC response carrying UTF-8 JSON value |
| `10` | `ReplyErrError` | Bidirectional | Structured serialized error `{ name, message, stack, code }` |
| `11` | `ReplyErrEmpty` | Bidirectional | Empty rejection / cancelled response |

---

## 3. Canonical Proxy Identifiers (`MainContext` & `ExtHostContext`)

Every RPC request specifies a numeric `rpc_id` (assigned sequentially from the proxy registry, matching `ProxyIdentifier<T>` in `extHost.protocol.ts`) and a `$`-prefixed method name.

### 3.1 Core `MainContext` Proxies (Extension Host -> OxideCode Workbench)
- `MainThreadCommands`: `$registerCommand`, `$unregisterCommand`, `$executeCommand`, `$getCommands`
- `MainThreadConfiguration`: `$updateConfigurationOption`, `$removeConfigurationOption`
- `MainThreadDocuments`: `$tryCreateDocument`, `$tryOpenDocument`, `$trySaveDocument`
- `MainThreadTextEditors`: `$tryApplyEdits`, `$trySetSelections`, `$tryRevealRange`, `$registerTextEditorDecorationType`, `$setDecorations`
- `MainThreadBulkEdits`: `$tryApplyWorkspaceEdit`
- `MainThreadDiagnostics`: `$changeMany`, `$clear`
- `MainThreadLanguageFeatures`: `$unregister`, `$registerDocumentSymbolProvider`, `$registerHoverProvider`, `$registerCompletionSupport`, `$registerDefinitionSupport`, `$registerCodeActionSupport`, `$registerDocumentFormattingSupport`, `$registerSemanticTokensProvider`, `$registerInlayHintsProvider`
- `MainThreadMessageService`: `$showMessage`
- `MainThreadQuickOpen`: `$show`, `$setItems`, `$createOrUpdate`, `$dispose`
- `MainThreadStatusBar`: `$setEntry`, `$dispose`
- `MainThreadOutputService`: `$register`, `$append`, `$clear`, `$reveal`
- `MainThreadTreeViews`: `$registerTreeViewDataProvider`, `$refresh`
- `MainThreadFileSystem`: `$registerFileSystemProvider`, `$unregisterProvider`, `$stat`, `$readdir`, `$readFile`, `$writeFile`, `$delete`, `$rename`
- `MainThreadWorkspace`: `$startFileSearch`, `$startTextSearch`, `$saveAll`, `$updateWorkspaceFolders`
- `MainThreadTerminalService`: `$createTerminal`, `$sendText`, `$dispose`
- `MainThreadDebugService`: `$registerDebugConfigurationProvider`, `$startDebugging`, `$registerBreakpoints`
- `MainThreadSCM`: `$registerSourceControl`, `$updateSourceControl`, `$registerGroups`
- `MainThreadWebviews` / `MainThreadWebviewPanels`: `$createWebviewPanel`, `$setHtml`, `$postMessage`
- `MainThreadSecretState`: `$getPassword`, `$setPassword`, `$deletePassword`
- `MainThreadAuthentication`: `$registerAuthenticationProvider`, `$getSession`
- `MainThreadLanguageModels` / `MainThreadChatAgents2` / `MainThreadMcp`: P2 AI & MCP integration proxies

### 3.2 Core `ExtHostContext` Proxies (OxideCode Workbench -> Extension Host)
- `ExtHostExtensionService`: `$activateByEvent`, `$activate`, `$deltaExtensions`, `$setRemoteEnvironment`
- `ExtHostCommands`: `$executeContributedCommand`
- `ExtHostConfiguration`: `$initializeConfiguration`, `$acceptConfigurationChanged`
- `ExtHostDocumentsAndEditors`: `$acceptDocumentsAndEditorsDelta`
- `ExtHostDocuments`: `$acceptModelChanged`, `$acceptDirtyStateChanged`, `$acceptModelSaved`
- `ExtHostLanguageFeatures`: `$provideHover`, `$provideCompletionItems`, `$provideDefinition`, `$provideCodeActions`, `$provideDocumentFormattingEdits`, `$provideDocumentSemanticTokens`
- `ExtHostQuickOpen`: `$onItemSelected`, `$onDidChangeValue`, `$onDidAccept`
- `ExtHostTreeViews`: `$getChildren`, `$hasResolve`
- `ExtHostFileSystem`: `$stat`, `$readdir`, `$readFile`, `$writeFile`, `$watch`
- `ExtHostWorkspace`: `$initializeWorkspace`, `$acceptWorkspaceData`
- `ExtHostTerminalService`: `$acceptTerminalOpened`, `$acceptTerminalProcessData`, `$acceptTerminalClosed`
- `ExtHostDebugService`: `$resolveDebugConfiguration`, `$acceptDAMessage`
- `ExtHostWebviews`: `$onMessage`, `$onDidChangeWebviewPanelViewState`

---

## 4. Object Marshaling Rules

1. **URI Marshaling**: Every `oxide_base::Uri` serializes as Code-OSS `UriComponents`:
   ```json
   { "$mid": 1, "scheme": "file", "authority": "", "path": "/workspace/src/main.rs", "query": "", "fragment": "", "external": "file:///workspace/src/main.rs" }
   ```
2. **Range / Position Marshaling**: Always 0-based line, 0-based **UTF-16 code unit** character (`{ "line": 10, "character": 4 }` for `vscode.Position` or 1-based `{ "startLineNumber": 11, "startColumn": 5, ... }` on Monaco internal DTOs — explicitly typed in `oxide-rpc::dto` to prevent 0-based vs 1-based confusion!).
3. **Cancellation & Backpressure**: Long-running provider calls MUST check their `CancellationToken`; when the user keeps typing, `MainThreadLanguageFeatures` sends `RpcMessageType::Cancel` for stale completion/hover requests so extensions abort wasted work immediately.
