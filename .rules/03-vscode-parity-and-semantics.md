# Rule 03 — VS Code Parity & Semantics

To guarantee real-world VS Code extensions work without modification, OxideCode MUST preserve VS Code's observable semantics at every API boundary.

## 1. Coordinates & Encodings
- **Internal buffer**: UTF-8 byte offsets + line/column index in `oxide-editor`.
- **External `vscode.Position` & LSP coordinates**: 0-based line, 0-based **UTF-16 code unit** character offset.
- **Line Endings**: Preserve `\n` (LF) and `\r\n` (CRLF) per document accurately; match VS Code's `EndOfLine` enum (`LF = 1`, `CRLF = 2`).
- **Range semantics**: Half-open `[start, end)` where `start <= end`; `Selection` preserves `anchor` and `active` directionality (`isReversed`).

## 2. URIs & Virtual File Systems
- `oxide_base::Uri` MUST preserve exact `scheme`, `authority`, `path`, `query`, `fragment` components and serialize to VS Code's exact `UriComponents` JSON shape (`$mid: 1`, `scheme`, `authority`, `path`, `query`, `fragment`, `external`).
- Windows drive letters MUST normalize lowercase (`file:///c%3A/...` externally, `c:/...` in `fsPath` / `path` parity) matching `vs/base/common/uri.ts`.
- Never assume `file://` is the only scheme: support `untitled:`, `vscode-vfs:`, `git:`, `output:`, `vscode-notebook-cell:`, and custom extension `FileSystemProvider` schemes.

## 3. Contribution Points & Context Keys
- Every VS Code `package.json` `contributes` key MUST be parsed by `oxide-ext-converter` into typed AST structures (preserving unknown/proposed fields in an `extra` map instead of rejecting the manifest).
- Context-key `when` clauses (e.g., `editorTextFocus && !editorReadonly && resourceLangId == rust`) MUST follow VS Code's `ContextKeyExpr` precedence (`!`, `==`/`!=`/`=~`, `&&`, `||`) and regex matching semantics.
- Activation events MUST support both explicit `activationEvents` AND implicit activation introduced in VS Code 1.74+ (deriving `onCommand:*`, `onView:*`, `onLanguage:*`, `onCustomEditor:*`, `onAuthenticationRequest:*` directly from `contributes`).

## 4. Disposables & Cancellation
- Every registration across commands, providers, listeners, file watchers, and terminals MUST return a `Disposable` handle that cleanly releases resources and removes RPC registrations on drop/dispose.
- Every async provider call (`$provideCompletionItems`, `$provideHover`, `$provideDefinition`, etc.) MUST carry a `CancellationToken` wired to RPC `$cancel` frames.
