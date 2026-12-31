//! Workbench `MainThread*` P0 RPC handler bindings (T043 / ADR-0008 / ADR-0014).
//!
//! Connects every P0 `MainContextId` proxy invoked by extensions inside `oxide-ext-host`
//! directly into live [`OxideWorkbench`] state using `Weak<OxideWorkbench>` (zero Arc cycles).

use crate::{
    ChatParticipantRecord, CommentThreadRecord, CustomEditorRegistration, LanguageFeatureKind,
    LanguageModelToolDef, LaunchConfiguration, McpServerDefinition, NotebookControllerRecord,
    NotificationSeverity, OxideWorkbench, ReviewComment, SearchQuery, StatusBarEntry, TestRunState,
    WebviewPanelOptions, WorkspaceDiagnostic, WorkspaceSearchService,
};
use oxide_base::Uri;
use oxide_editor::{DiagnosticSeverity, Position, Range, TextEdit};
use oxide_platform::{AuthenticationProviderInfo, ConfigScope, ContextValue};
use oxide_rpc::{MainContextId, RpcErrorBody};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Weak};

/// Registers all P0 `MainThread*` RPC proxies on `workbench.rpc_router`.
pub fn bind_main_thread_rpc(workbench: &Arc<OxideWorkbench>) {
    let weak = Arc::downgrade(workbench);
    let router = &workbench.rpc_router;

    // 1. MainThreadCommands
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadCommands as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    match method.as_str() {
                        "$registerCommand" => {
                            if let Some(id) = args.first().and_then(Value::as_str) {
                                if let Ok(mut cmds) = wb.ext_commands.write() {
                                    cmds.insert(id.to_string());
                                }
                            }
                            Ok(Value::Null)
                        }
                        "$unregisterCommand" => {
                            if let Some(id) = args.first().and_then(Value::as_str) {
                                if let Ok(mut cmds) = wb.ext_commands.write() {
                                    cmds.remove(id);
                                }
                            }
                            Ok(Value::Null)
                        }
                        "$executeCommand" => {
                            let cmd_id = args.first().and_then(Value::as_str).unwrap_or("");
                            let rest = if args.len() > 1 { &args[1..] } else { &[] };
                            if cmd_id == "setContext" {
                                if let Some(key) = rest.first().and_then(Value::as_str) {
                                    match rest.get(1) {
                                        Some(Value::Bool(b)) => {
                                            wb.context_keys.set(key, ContextValue::Bool(*b));
                                        }
                                        Some(Value::Number(n)) => {
                                            wb.context_keys.set(
                                                key,
                                                ContextValue::Number(n.as_f64().unwrap_or(0.0)),
                                            );
                                        }
                                        Some(Value::String(s)) => {
                                            wb.context_keys.set(key, ContextValue::Text(s.clone()));
                                        }
                                        Some(Value::Null) | None => {
                                            wb.context_keys.remove(key);
                                        }
                                        Some(other) => {
                                            wb.context_keys
                                                .set(key, ContextValue::Text(other.to_string()));
                                        }
                                    }
                                }
                                return Ok(Value::Null);
                            }
                            wb.commands.execute(cmd_id, rest).map_err(|e| RpcErrorBody {
                                name: "CommandError".into(),
                                message: e.to_string(),
                                code: None,
                            })
                        }
                        "$getCommands" => {
                            let mut list = wb.commands.list_ids();
                            if !list.iter().any(|c| c == "setContext") {
                                list.push("setContext".to_string());
                            }
                            if let Ok(ext_cmds) = wb.ext_commands.read() {
                                for c in ext_cmds.iter() {
                                    if !list.contains(c) {
                                        list.push(c.clone());
                                    }
                                }
                            }
                            list.sort();
                            Ok(json!(list))
                        }
                        _ => Ok(Value::Null),
                    }
                })
            }),
        );
    }

    // 2. MainThreadMessageService -> NotificationCenter
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadMessageService as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    if method == "$showMessage" {
                        if let Some(wb) = wb.upgrade() {
                            let sev = match args.first().and_then(Value::as_str) {
                                Some("error") => NotificationSeverity::Error,
                                Some("warning") => NotificationSeverity::Warning,
                                _ => NotificationSeverity::Info,
                            };
                            let msg = args
                                .get(1)
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            if let Ok(mut n) = wb.notifications.write() {
                                n.notify(sev, msg, Some("Extension".into()));
                            }
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 3. MainThreadStatusBar -> StatusBarStore
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadStatusBar as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    if method == "$setEntry" {
                        if let Some(val) = args.first() {
                            if let Ok(entry) = serde_json::from_value::<StatusBarEntry>(val.clone())
                            {
                                if let Ok(mut sb) = wb.status_bar.write() {
                                    sb.set_entry(entry);
                                }
                            }
                        }
                    } else if method == "$dispose" {
                        if let Some(id) = args.first().and_then(Value::as_str) {
                            if let Ok(mut sb) = wb.status_bar.write() {
                                sb.remove(id);
                            }
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 4. MainThreadOutputService -> OutputChannelStore
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadOutputService as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    let name = args.first().and_then(Value::as_str).unwrap_or("Extension");
                    if let Ok(mut out) = wb.output_channels.write() {
                        match method.as_str() {
                            "$register" => out.register(name),
                            "$append" => {
                                let text = args.get(1).and_then(Value::as_str).unwrap_or("");
                                out.append(name, text);
                            }
                            "$clear" => out.clear(name),
                            "$reveal" => out.reveal(name),
                            _ => {}
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 5. MainThreadDiagnostics -> DiagnosticStore
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadDiagnostics as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    let owner = args.first().and_then(Value::as_str).unwrap_or("default");
                    if method == "$clear" {
                        if let Ok(mut store) = wb.diagnostics.write() {
                            store.clear_owner(owner);
                        }
                        return Ok(Value::Null);
                    }
                    if method == "$changeMany" {
                        if let Some(entries) = args.get(1).and_then(Value::as_array) {
                            if let Ok(mut store) = wb.diagnostics.write() {
                                for pair in entries {
                                    let Some(arr) = pair.as_array() else {
                                        continue;
                                    };
                                    let Some(uri_str) = arr.first().and_then(Value::as_str) else {
                                        continue;
                                    };
                                    let Ok(uri) = Uri::parse(uri_str) else {
                                        continue;
                                    };
                                    let items = arr
                                        .get(1)
                                        .and_then(Value::as_array)
                                        .map(|raw_list| {
                                            raw_list
                                                .iter()
                                                .map(|d| parse_diagnostic(&uri, owner, d))
                                                .collect::<Vec<_>>()
                                        })
                                        .unwrap_or_default();
                                    store.set_for_owner(owner, &uri, items);
                                }
                            }
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 6. MainThreadConfiguration -> ConfigurationService
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadConfiguration as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    if method == "$updateConfigurationOption" {
                        if let Some(wb) = wb.upgrade() {
                            if let (Some(key), Some(val)) =
                                (args.first().and_then(Value::as_str), args.get(1))
                            {
                                wb.config
                                    .set(ConfigScope::Workspace, key.to_string(), val.clone());
                            }
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 7. MainThreadDocuments & MainThreadBulkEdits
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadDocuments as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    if method == "$tryOpenDocument" {
                        if let Some(uri_val) = args.first() {
                            if let Ok(uri) = serde_json::from_value::<Uri>(uri_val.clone()) {
                                if wb.document_snapshot(&uri).is_none() && uri.scheme() == "file" {
                                    let _ = wb.open_file_from_disk(&PathBuf::from(uri.fs_path()));
                                }
                                if let Some((text, lang, is_dirty, ver)) =
                                    wb.document_snapshot(&uri)
                                {
                                    return Ok(json!({
                                        "uri": uri.to_components(),
                                        "languageId": lang,
                                        "version": ver,
                                        "isDirty": is_dirty,
                                        "text": text,
                                    }));
                                }
                            }
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadBulkEdits as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(json!(false));
                    };
                    if method == "$tryApplyWorkspaceEdit" {
                        if let Some(entries) = args.first().and_then(Value::as_array) {
                            for entry in entries {
                                let Some(uri) = entry
                                    .get("uri")
                                    .and_then(|v| serde_json::from_value::<Uri>(v.clone()).ok())
                                else {
                                    continue;
                                };
                                let range = parse_range(entry.get("range"));
                                let new_text = entry
                                    .get("newText")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                wb.apply_document_edits(
                                    &uri,
                                    vec![TextEdit {
                                        range,
                                        text: new_text,
                                    }],
                                );
                            }
                            return Ok(json!(true));
                        }
                    }
                    Ok(json!(false))
                })
            }),
        );
    }

    // 8. MainThreadLanguageFeatures -> LanguageFeatureRegistry
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadLanguageFeatures as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    let handle = args.first().and_then(Value::as_u64).unwrap_or(0) as u32;
                    let selector = extract_selector(args.get(1));
                    if let Ok(mut reg) = wb.language_features.write() {
                        match method.as_str() {
                            "$registerHoverProvider" => {
                                reg.register(handle, LanguageFeatureKind::Hover, selector)
                            }
                            "$registerCompletionSupport" => {
                                reg.register(handle, LanguageFeatureKind::Completion, selector)
                            }
                            "$registerDefinitionSupport" => {
                                reg.register(handle, LanguageFeatureKind::Definition, selector)
                            }
                            "$registerDocumentFormattingSupport" => {
                                reg.register(handle, LanguageFeatureKind::Formatting, selector)
                            }
                            "$unregister" => reg.unregister(handle),
                            _ => {}
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 9. MainThreadQuickOpen & MainThreadTreeViews
    router.register_proxy(
        MainContextId::MainThreadQuickOpen as u16,
        Arc::new(|_m, _a, _t| Box::pin(async { Ok(Value::Null) })),
    );
    router.register_proxy(
        MainContextId::MainThreadTreeViews as u16,
        Arc::new(|_m, _a, _t| Box::pin(async { Ok(Value::Null) })),
    );

    // 10. MainThreadSecretState -> SecretStorageService (T050 keytar + T052 context.secrets)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadSecretState as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    let ns = args.first().and_then(Value::as_str).unwrap_or("default");
                    let key = args.get(1).and_then(Value::as_str).unwrap_or("");
                    match method.as_str() {
                        "$getPassword" => {
                            let val = wb.secrets.get(ns, key).map_err(secret_rpc_err)?;
                            Ok(val.map(Value::String).unwrap_or(Value::Null))
                        }
                        "$setPassword" => {
                            let secret = args.get(2).and_then(Value::as_str).unwrap_or("");
                            wb.secrets.store(ns, key, secret).map_err(secret_rpc_err)?;
                            Ok(Value::Null)
                        }
                        "$deletePassword" => {
                            let removed = wb.secrets.delete(ns, key).map_err(secret_rpc_err)?;
                            Ok(json!(removed))
                        }
                        "$findCredentials" => {
                            let creds = wb.secrets.list_namespace(ns).map_err(secret_rpc_err)?;
                            let out: Vec<Value> = creds
                                .into_iter()
                                .map(|(account, password)| json!({ "account": account, "password": password }))
                                .collect();
                            Ok(Value::Array(out))
                        }
                        _ => Ok(Value::Null),
                    }
                })
            }),
        );
    }

    // 11. MainThreadAuthentication -> AuthenticationService (T052)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadAuthentication as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    match method.as_str() {
                        "$registerAuthenticationProvider" => {
                            let id = args
                                .first()
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let label = args
                                .get(1)
                                .and_then(Value::as_str)
                                .unwrap_or(&id)
                                .to_string();
                            let multi = args.get(2).and_then(Value::as_bool).unwrap_or(false);
                            wb.auth.register_provider(AuthenticationProviderInfo {
                                id,
                                label,
                                supports_multiple_accounts: multi,
                            });
                            Ok(Value::Null)
                        }
                        "$unregisterAuthenticationProvider" => {
                            if let Some(id) = args.first().and_then(Value::as_str) {
                                wb.auth.unregister_provider(id);
                            }
                            Ok(Value::Null)
                        }
                        "$getSession" => {
                            let provider = args.first().and_then(Value::as_str).unwrap_or("");
                            let scopes: Vec<String> = args
                                .get(1)
                                .and_then(Value::as_array)
                                .map(|a| {
                                    a.iter()
                                        .filter_map(Value::as_str)
                                        .map(str::to_string)
                                        .collect()
                                })
                                .unwrap_or_default();
                            match wb.auth.get_session(provider, &scopes) {
                                Some(sess) => Ok(serde_json::to_value(sess).unwrap_or(Value::Null)),
                                None => Ok(Value::Null),
                            }
                        }
                        _ => Ok(Value::Null),
                    }
                })
            }),
        );
    }

    // 12. MainThreadDebugService -> DebugManager (T053)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadDebugService as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    match method.as_str() {
                        "$addBreakpoints" => {
                            if let Some(list) = args.first().and_then(Value::as_array) {
                                for bp in list {
                                    let Some(uri_str) = bp.get("uri").and_then(Value::as_str)
                                    else {
                                        continue;
                                    };
                                    let Ok(uri) = Uri::parse(uri_str) else {
                                        continue;
                                    };
                                    let line = bp.get("line").and_then(Value::as_u64).unwrap_or(0)
                                        as u32
                                        + 1;
                                    let cond = bp
                                        .get("condition")
                                        .and_then(Value::as_str)
                                        .map(str::to_string);
                                    wb.debug.add_breakpoint(uri, line, cond);
                                }
                            }
                            Ok(Value::Null)
                        }
                        "$removeBreakpoints" => {
                            if let Some(ids) = args.first().and_then(Value::as_array) {
                                for id in ids.iter().filter_map(Value::as_str) {
                                    wb.debug.remove_breakpoint(id);
                                }
                            }
                            Ok(Value::Null)
                        }
                        "$startDebugging" => {
                            if let Some(cfg_val) = args.get(1) {
                                let cfg = LaunchConfiguration {
                                    name: cfg_val
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("Debug")
                                        .to_string(),
                                    debug_type: cfg_val
                                        .get("type")
                                        .and_then(Value::as_str)
                                        .unwrap_or("lldb")
                                        .to_string(),
                                    request: cfg_val
                                        .get("request")
                                        .and_then(Value::as_str)
                                        .unwrap_or("launch")
                                        .to_string(),
                                    program: cfg_val
                                        .get("program")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string(),
                                    args: vec![],
                                    cwd: None,
                                };
                                let root = wb
                                    .workspace_root
                                    .read()
                                    .ok()
                                    .and_then(|g| g.clone())
                                    .unwrap_or_else(|| PathBuf::from("."));
                                let ok = wb.debug.start_session(&root, &cfg).await.is_ok();
                                return Ok(json!(ok));
                            }
                            Ok(json!(false))
                        }
                        "$stopDebugging" => {
                            wb.debug.stop_active_session().await;
                            Ok(Value::Null)
                        }
                        _ => Ok(Value::Null),
                    }
                })
            }),
        );
    }

    // 13. MainThreadTask -> TaskService (T054)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadTask as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    match method.as_str() {
                        "$registerTaskProvider" => {
                            let h = args.first().and_then(Value::as_u64).unwrap_or(0) as u32;
                            let t = args.get(1).and_then(Value::as_str).unwrap_or("shell");
                            wb.tasks.register_provider(h, t);
                            Ok(Value::Null)
                        }
                        "$unregisterTaskProvider" => {
                            let h = args.first().and_then(Value::as_u64).unwrap_or(0) as u32;
                            wb.tasks.unregister_provider(h);
                            Ok(Value::Null)
                        }
                        "$executeTask" => {
                            let spec = args.first().cloned().unwrap_or(Value::Null);
                            let name = spec
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("Extension Task")
                                .to_string();
                            let cmd = spec
                                .get("command")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let cwd = wb.workspace_root.read().ok().and_then(|g| g.clone());
                            let exec_id = wb.tasks.execute_shell_task(
                                name,
                                cmd,
                                cwd,
                                Arc::clone(&wb.output_channels),
                            );
                            Ok(json!(exec_id))
                        }
                        "$fetchTasks" => {
                            Ok(serde_json::to_value(wb.tasks.list_tasks()).unwrap_or(json!([])))
                        }
                        _ => Ok(Value::Null),
                    }
                })
            }),
        );
    }

    // 14. MainThreadScm -> ScmProviderStore (T054)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadScm as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    if let Ok(mut scm) = wb.scm_providers.write() {
                        match method.as_str() {
                            "$registerSourceControl" => {
                                let id = args
                                    .first()
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let label = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or(&id)
                                    .to_string();
                                let root = args.get(2).and_then(Value::as_str).map(str::to_string);
                                scm.register_provider(id, label, root);
                            }
                            "$unregisterSourceControl" => {
                                if let Some(id) = args.first().and_then(Value::as_str) {
                                    scm.unregister_provider(id);
                                }
                            }
                            "$registerResourceGroup" => {
                                let pid = args.first().and_then(Value::as_str).unwrap_or("");
                                let gid = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let lbl = args
                                    .get(2)
                                    .and_then(Value::as_str)
                                    .unwrap_or(&gid)
                                    .to_string();
                                scm.register_group(pid, gid, lbl);
                            }
                            "$updateResourceStates" => {
                                let pid = args.first().and_then(Value::as_str).unwrap_or("");
                                let gid = args.get(1).and_then(Value::as_str).unwrap_or("");
                                let uris: Vec<String> = args
                                    .get(2)
                                    .and_then(Value::as_array)
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(|v| v.get("uri").and_then(Value::as_str))
                                            .map(str::to_string)
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                scm.update_group_states(pid, gid, uris);
                            }
                            _ => {}
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 15. MainThreadTesting -> TestControllerStore (T054)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadTesting as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    if let Ok(mut testing) = wb.testing.write() {
                        match method.as_str() {
                            "$registerTestController" => {
                                let id = args
                                    .first()
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let label = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or(&id)
                                    .to_string();
                                testing.register_controller(id, label);
                            }
                            "$unregisterTestController" => {
                                if let Some(id) = args.first().and_then(Value::as_str) {
                                    testing.unregister_controller(id);
                                }
                            }
                            "$syncTestItems" => {
                                let cid = args.first().and_then(Value::as_str).unwrap_or("");
                                let items: Vec<(String, String, Option<String>)> = args
                                    .get(1)
                                    .and_then(Value::as_array)
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|v| {
                                                let id = v.get("id")?.as_str()?.to_string();
                                                let lbl = v.get("label")?.as_str()?.to_string();
                                                let uri = v
                                                    .get("uri")
                                                    .and_then(Value::as_str)
                                                    .map(str::to_string);
                                                Some((id, lbl, uri))
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                testing.sync_items(cid, items);
                            }
                            "$reportTestState" => {
                                let cid = args.first().and_then(Value::as_str).unwrap_or("");
                                let iid = args.get(1).and_then(Value::as_str).unwrap_or("");
                                let state =
                                    match args.get(2).and_then(Value::as_str).unwrap_or("idle") {
                                        "running" => TestRunState::Running,
                                        "passed" => TestRunState::Passed,
                                        "failed" => TestRunState::Failed(
                                            args.get(3)
                                                .and_then(Value::as_str)
                                                .unwrap_or("failed")
                                                .to_string(),
                                        ),
                                        "skipped" => TestRunState::Skipped,
                                        _ => TestRunState::Idle,
                                    };
                                testing.report_state(cid, iid, state);
                            }
                            _ => {}
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 16. MainThreadComments -> CommentThreadStore (T054)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadComments as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    if let Ok(mut comments) = wb.comments.write() {
                        match method.as_str() {
                            "$registerCommentController" => {
                                let id = args
                                    .first()
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let label = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or(&id)
                                    .to_string();
                                comments.register_controller(id, label);
                            }
                            "$createCommentThread" => {
                                let controller_id = args
                                    .first()
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let thread_id = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let uri = args
                                    .get(2)
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let line = args.get(3).and_then(Value::as_u64).unwrap_or(0) as u32;
                                let list: Vec<ReviewComment> = args
                                    .get(4)
                                    .and_then(Value::as_array)
                                    .map(|arr| {
                                        arr.iter()
                                            .map(|c| ReviewComment {
                                                author: c
                                                    .get("author")
                                                    .and_then(Value::as_str)
                                                    .unwrap_or("Extension")
                                                    .to_string(),
                                                body: c
                                                    .get("body")
                                                    .and_then(Value::as_str)
                                                    .unwrap_or("")
                                                    .to_string(),
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                comments.create_thread(CommentThreadRecord {
                                    controller_id,
                                    thread_id,
                                    uri,
                                    line,
                                    comments: list,
                                });
                            }
                            "$disposeCommentThread" => {
                                if let Some(tid) = args.first().and_then(Value::as_str) {
                                    comments.dispose_thread(tid);
                                }
                            }
                            _ => {}
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 17. MainThreadNativeOps -> Pure-Rust Ripgrep, PtyHost, and Watcher replacements (T050)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadNativeOps as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    match method.as_str() {
                        "$ripgrepSearch" => {
                            let root = args
                                .first()
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .map(PathBuf::from)
                                .or_else(|| wb.workspace_root.read().ok().and_then(|g| g.clone()))
                                .unwrap_or_else(|| PathBuf::from("."));
                            let pattern = args.get(1).and_then(Value::as_str).unwrap_or("");
                            let opts = args.get(2).cloned().unwrap_or(Value::Null);
                            let mut q = SearchQuery::literal(pattern.to_string());
                            q.case_sensitive = opts
                                .get("caseSensitive")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            q.use_regex = opts
                                .get("useRegex")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            let res = WorkspaceSearchService::search(&root, &q).map_err(|e| {
                                RpcErrorBody {
                                    name: "RipgrepError".into(),
                                    message: e.to_string(),
                                    code: None,
                                }
                            })?;
                            Ok(serde_json::to_value(res.matches).unwrap_or(json!([])))
                        }
                        "$ptySpawn" => {
                            let shell = args
                                .first()
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty());
                            let opts = args.get(2).cloned().unwrap_or(Value::Null);
                            let cols =
                                opts.get("cols").and_then(Value::as_u64).unwrap_or(80) as u16;
                            let rows =
                                opts.get("rows").and_then(Value::as_u64).unwrap_or(24) as u16;
                            let cwd = opts
                                .get("cwd")
                                .and_then(Value::as_str)
                                .map(PathBuf::from)
                                .or_else(|| wb.workspace_root.read().ok().and_then(|g| g.clone()))
                                .unwrap_or_else(|| PathBuf::from("."));
                            let id = wb
                                .pty
                                .spawn_terminal("ext-pty", shell, &cwd, rows, cols)
                                .map_err(|e| RpcErrorBody {
                                    name: "PtyError".into(),
                                    message: e.to_string(),
                                    code: None,
                                })?;
                            Ok(json!(id))
                        }
                        "$ptyWrite" => {
                            let id = args.first().and_then(Value::as_u64).unwrap_or(0);
                            let data = args.get(1).and_then(Value::as_str).unwrap_or("");
                            let _ = wb.pty.write_input(id, data.as_bytes());
                            Ok(Value::Null)
                        }
                        "$ptyResize" => {
                            let id = args.first().and_then(Value::as_u64).unwrap_or(0);
                            let rows = args.get(1).and_then(Value::as_u64).unwrap_or(24) as u16;
                            let cols = args.get(2).and_then(Value::as_u64).unwrap_or(80) as u16;
                            let _ = wb.pty.resize(id, rows, cols);
                            Ok(Value::Null)
                        }
                        "$ptyKill" => {
                            let id = args.first().and_then(Value::as_u64).unwrap_or(0);
                            let _ = wb.pty.close_terminal(id);
                            Ok(Value::Null)
                        }
                        "$ptySnapshot" => {
                            let id = args.first().and_then(Value::as_u64).unwrap_or(0);
                            let snap = wb.pty.snapshot(id).ok();
                            Ok(serde_json::to_value(snap).unwrap_or(Value::Null))
                        }
                        "$watcherSubscribe" => Ok(json!(1)),
                        "$watcherUnsubscribe" => Ok(Value::Null),
                        _ => Ok(Value::Null),
                    }
                })
            }),
        );
    }

    // 18. MainThreadWebviews -> WebviewPanelStore & CustomEditorRegistration (T060-T061)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadWebviews as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    if let Ok(mut wv) = wb.webviews.write() {
                        match method.as_str() {
                            "$createWebviewPanel" => {
                                let handle = args
                                    .first()
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let view_type = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let title = args
                                    .get(2)
                                    .and_then(Value::as_str)
                                    .unwrap_or("Webview")
                                    .to_string();
                                let opts = args
                                    .get(3)
                                    .and_then(|v| {
                                        serde_json::from_value::<WebviewPanelOptions>(v.clone())
                                            .ok()
                                    })
                                    .unwrap_or_default();
                                wv.create_panel(handle, view_type, title, opts);
                            }
                            "$setHtml" => {
                                let h = args.first().and_then(Value::as_str).unwrap_or("");
                                let html = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                wv.set_html(h, html);
                            }
                            "$setWebviewOptions" => {
                                let h = args.first().and_then(Value::as_str).unwrap_or("");
                                let opts = args
                                    .get(1)
                                    .and_then(|v| {
                                        serde_json::from_value::<WebviewPanelOptions>(v.clone())
                                            .ok()
                                    })
                                    .unwrap_or_default();
                                wv.set_options(h, opts);
                            }
                            "$registerWebviewViewProvider" => {
                                if let Some(view_id) = args.first().and_then(Value::as_str) {
                                    wv.register_view_provider(view_id.to_string());
                                }
                            }
                            "$setTitle" => {
                                let h = args.first().and_then(Value::as_str).unwrap_or("");
                                let t = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                wv.set_title(h, t);
                            }
                            "$postMessage" => {
                                let h = args.first().and_then(Value::as_str).unwrap_or("");
                                let msg = args.get(1).cloned().unwrap_or(Value::Null);
                                wv.post_message_to_webview(h, msg);
                            }
                            "$disposeWebview" => {
                                if let Some(h) = args.first().and_then(Value::as_str) {
                                    wv.dispose_panel(h);
                                }
                            }
                            "$registerCustomEditor" => {
                                let view_type = args
                                    .first()
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let display_name = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or(&view_type)
                                    .to_string();
                                let patterns = args
                                    .get(2)
                                    .and_then(Value::as_array)
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(Value::as_str)
                                            .map(str::to_string)
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                let multi = args.get(3).and_then(Value::as_bool).unwrap_or(false);
                                wv.register_custom_editor(CustomEditorRegistration {
                                    view_type,
                                    display_name,
                                    filename_patterns: patterns,
                                    supports_multiple_editors: multi,
                                });
                            }
                            _ => {}
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 19. MainThreadNotebooks -> NotebookService (T062)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadNotebooks as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    if let Ok(mut nb) = wb.notebooks.write() {
                        match method.as_str() {
                            "$registerController" => {
                                let id = args
                                    .first()
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let notebook_type = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or("jupyter-notebook")
                                    .to_string();
                                let label = args
                                    .get(2)
                                    .and_then(Value::as_str)
                                    .unwrap_or(&id)
                                    .to_string();
                                let langs = args
                                    .get(3)
                                    .and_then(Value::as_array)
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(Value::as_str)
                                            .map(str::to_string)
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                nb.register_controller(NotebookControllerRecord {
                                    id,
                                    notebook_type,
                                    label,
                                    supported_languages: langs,
                                });
                            }
                            "$unregisterController" => {
                                if let Some(id) = args.first().and_then(Value::as_str) {
                                    nb.unregister_controller(id);
                                }
                            }
                            _ => {}
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }

    // 20. MainThreadLanguageModels, MainThreadChatAgents & MainThreadMcp -> AiMcpRegistry (T063)
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadLanguageModels as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    match method.as_str() {
                        "$selectModels" => {
                            let vendor = args.first().and_then(Value::as_str);
                            let family = args.get(1).and_then(Value::as_str);
                            let list = wb
                                .ai_mcp
                                .read()
                                .map(|r| r.select_models(vendor, family))
                                .unwrap_or_default();
                            Ok(serde_json::to_value(list).unwrap_or(json!([])))
                        }
                        "$registerTool" => {
                            let name = args
                                .first()
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let display_name = args
                                .get(1)
                                .and_then(Value::as_str)
                                .unwrap_or(&name)
                                .to_string();
                            let description = args
                                .get(2)
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let input_schema = args.get(3).cloned().unwrap_or(json!({}));
                            if let Ok(mut reg) = wb.ai_mcp.write() {
                                reg.register_tool(LanguageModelToolDef {
                                    name,
                                    display_name,
                                    description,
                                    input_schema,
                                });
                            }
                            Ok(Value::Null)
                        }
                        "$unregisterTool" => {
                            if let Some(name) = args.first().and_then(Value::as_str) {
                                if let Ok(mut reg) = wb.ai_mcp.write() {
                                    reg.unregister_tool(name);
                                }
                            }
                            Ok(Value::Null)
                        }
                        _ => Ok(Value::Null),
                    }
                })
            }),
        );
    }
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadChatAgents as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    if let Ok(mut reg) = wb.ai_mcp.write() {
                        match method.as_str() {
                            "$registerParticipant" => {
                                let id = args
                                    .first()
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let name = args
                                    .get(1)
                                    .and_then(Value::as_str)
                                    .unwrap_or(&id)
                                    .to_string();
                                let description = args
                                    .get(2)
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let commands = args
                                    .get(3)
                                    .and_then(Value::as_array)
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(Value::as_str)
                                            .map(str::to_string)
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                reg.register_chat_participant(ChatParticipantRecord {
                                    id,
                                    name,
                                    description,
                                    commands,
                                });
                            }
                            "$unregisterParticipant" => {
                                if let Some(id) = args.first().and_then(Value::as_str) {
                                    reg.unregister_chat_participant(id);
                                }
                            }
                            _ => {}
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }
    {
        let wb = Weak::clone(&weak);
        router.register_proxy(
            MainContextId::MainThreadMcp as u16,
            Arc::new(move |method, args, _tok| {
                let wb = Weak::clone(&wb);
                Box::pin(async move {
                    let Some(wb) = wb.upgrade() else {
                        return Ok(Value::Null);
                    };
                    if let Ok(mut reg) = wb.ai_mcp.write() {
                        match method.as_str() {
                            "$registerServer" => {
                                if let Some(val) = args.first() {
                                    if let Ok(def) =
                                        serde_json::from_value::<McpServerDefinition>(val.clone())
                                    {
                                        reg.register_mcp_server(def);
                                    }
                                }
                            }
                            "$unregisterServer" => {
                                if let Some(id) = args.first().and_then(Value::as_str) {
                                    reg.unregister_mcp_server(id);
                                }
                            }
                            _ => {}
                        }
                    }
                    Ok(Value::Null)
                })
            }),
        );
    }
}

fn secret_rpc_err(err: oxide_platform::SecretError) -> RpcErrorBody {
    RpcErrorBody {
        name: "SecretStorageError".into(),
        message: err.to_string(),
        code: None,
    }
}

fn extract_selector(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(obj)) => obj
            .get("language")
            .and_then(Value::as_str)
            .unwrap_or("*")
            .to_string(),
        _ => "*".to_string(),
    }
}

fn parse_range(val: Option<&Value>) -> Range {
    let Some(obj) = val.and_then(Value::as_object) else {
        return Range::new(Position::new(0, 0), Position::new(0, 0));
    };
    let s_line = obj
        .get("start")
        .and_then(|s| s.get("line"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let s_char = obj
        .get("start")
        .and_then(|s| s.get("character"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let e_line = obj
        .get("end")
        .and_then(|s| s.get("line"))
        .and_then(Value::as_u64)
        .unwrap_or(s_line as u64) as u32;
    let e_char = obj
        .get("end")
        .and_then(|s| s.get("character"))
        .and_then(Value::as_u64)
        .unwrap_or(s_char as u64) as u32;
    Range::new(Position::new(s_line, s_char), Position::new(e_line, e_char))
}

fn parse_diagnostic(uri: &Uri, owner: &str, d: &Value) -> WorkspaceDiagnostic {
    let range = parse_range(d.get("range"));
    let severity = match d.get("severity").and_then(Value::as_u64).unwrap_or(0) {
        0 => DiagnosticSeverity::Error,
        1 => DiagnosticSeverity::Warning,
        2 => DiagnosticSeverity::Information,
        _ => DiagnosticSeverity::Hint,
    };
    WorkspaceDiagnostic {
        uri: uri.clone(),
        line: range.start.line,
        start_char: range.start.character,
        end_line: range.end.line,
        end_char: range.end.character,
        message: d
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        severity,
        source: d
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or(owner)
            .to_string(),
        code: d.get("code").and_then(Value::as_str).map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxide_base::CancellationToken;
    use oxide_ext_converter::{ConverterConfig, ExtensionHandler};
    use oxide_platform::WorkspaceTrustState;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[tokio::test]
    async fn full_vsix_tier3_js_extension_drives_live_workbench_stores() {
        if std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }

        let tmp = tempfile::tempdir().expect("tempdir");
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().to_path_buf(),
            ..ConverterConfig::default()
        })
        .expect("handler");

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("extension/package.json", opts).expect("pkg");
            zip.write_all(
                br#"{
                "name": "oxide-probe",
                "publisher": "qa",
                "version": "1.0.0",
                "main": "./extension.js",
                "contributes": {
                    "commands": [{ "command": "qa.runProbe", "title": "QA: Run Probe" }]
                }
            }"#,
            )
            .expect("write pkg");

            zip.start_file("extension/extension.js", opts).expect("js");
            zip.write_all(
                br##"
                const fs = require('fs');
                const vscode = require('vscode');
                exports.activate = (ctx) => {
                    const out = vscode.window.createOutputChannel('QA Probe');
                    out.appendLine('Probe activated (fs=' + typeof fs.readFileSync + ')');
                    const sb = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 100);
                    sb.text = '$(check) QA Ready';
                    sb.show();
                    const diags = vscode.languages.createDiagnosticCollection('qa-probe');
                    diags.set(vscode.Uri.file('/workspace/app.rs'), [
                        new vscode.Diagnostic(new vscode.Range(3, 0, 3, 8), 'Unused symbol', vscode.DiagnosticSeverity.Warning)
                    ]);
                    ctx.subscriptions.push(
                        vscode.commands.registerCommand('qa.runProbe', async () => {
                            await vscode.window.showInformationMessage('Probe executed cleanly!');
                            return 'PROBE_OK';
                        })
                    );
                };
                "##,
            )
            .expect("write js");
            zip.finish().expect("finish");
        }

        let converted = handler
            .convert_vsix_bytes(&cursor.into_inner(), true)
            .expect("convert");

        let wb = Arc::new(OxideWorkbench::new(WorkspaceTrustState::Trusted));
        bind_main_thread_rpc(&wb);
        wb.mount_converted_extension(&converted).expect("mount");

        let res = wb
            .ext_host
            .execute_extension_command("qa.runProbe", vec![], CancellationToken::none())
            .await
            .expect("execute js command");
        assert_eq!(res, json!("PROBE_OK"));

        // Allow fire-and-forget MainThread RPC notifications to flush cleanly.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        assert!(wb
            .notifications
            .read()
            .expect("notifs")
            .active()
            .iter()
            .any(|n| n.message.contains("Probe executed cleanly!")));
        assert_eq!(wb.status_bar.read().expect("sb").list().len(), 1);
        assert!(wb
            .output_channels
            .read()
            .expect("out")
            .content("QA Probe")
            .contains("Probe activated"));
        assert_eq!(wb.diagnostics.read().expect("diags").counts(), (0, 1));

        wb.ext_host.js_host().shutdown().await;
    }

    #[tokio::test]
    async fn real_installed_store_extensions_activate_cleanly_when_present() {
        let store = std::path::PathBuf::from("../../.oxide-store/extensions");
        if !store.is_dir()
            || std::process::Command::new("node")
                .arg("--version")
                .output()
                .is_err()
        {
            return;
        }
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: store,
            ..ConverterConfig::default()
        })
        .expect("handler");
        let wb = Arc::new(OxideWorkbench::new(WorkspaceTrustState::Trusted));
        bind_main_thread_rpc(&wb);

        let installed = handler.list_installed().expect("list");
        for ext in &installed {
            wb.mount_converted_extension(ext).expect("mount");
        }
        let ws_uri = Uri::file(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        wb.ext_host
            .initialize_workspace_folder(&ws_uri, "rust-vscode")
            .await;

        for ext in &installed {
            let id = &ext.manifest.extension_id;
            wb.ext_host
                .activate_extension(id, "*")
                .await
                .unwrap_or_else(|e| panic!("Real extension '{id}' failed to activate: {e}"));
        }
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        let providers = wb.webviews.read().expect("wv").list_view_providers();
        for view_id in &providers {
            let handle = format!("wvview.{view_id}");
            let ok = wb
                .ext_host
                .resolve_webview_view(view_id, &handle, view_id)
                .await
                .unwrap_or_else(|e| panic!("Real webviewView '{view_id}' failed to resolve: {e}"));
            assert!(ok, "expected webviewView '{view_id}' to resolve");
        }
        if !providers.is_empty() {
            // Wait up to 8s for real Antigravity server startup + `asExternalUri` -> `jetski-frame` transition
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            loop {
                let ready = wb
                    .webviews
                    .read()
                    .expect("wv")
                    .find_panel_by_view_type("antigravity.panel")
                    .is_some_and(|p| p.html.contains("jetski-frame"));
                if ready || std::time::Instant::now() >= deadline {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            }
        }
        let panels = wb.webviews.read().expect("wv").list_panels();
        let cmds: Vec<String> = wb
            .ext_commands
            .read()
            .expect("cmds")
            .iter()
            .cloned()
            .collect();
        let sb = wb.status_bar.read().expect("sb").list();
        let out = wb.output_channels.read().expect("out").channel_names();
        eprintln!(
            "Activated {} real extensions | commands={} | statusBar={} | webviewProviders={:?} | resolvedPanels={} | outputChannels={:?}",
            installed.len(),
            cmds.len(),
            sb.len(),
            providers,
            panels.len(),
            out
        );
        for p in &panels {
            eprintln!(
                "  WebView '{}' (viewType={}) html_len={} html_version={} has_jetski_iframe={}",
                p.handle,
                p.view_type,
                p.html.len(),
                p.html_version,
                p.html.contains("jetski-frame")
            );
            if p.view_type == "antigravity.panel" {
                assert!(
                    p.html.contains("jetski-frame"),
                    "Expected Antigravity panel to transition past loading screen into real jetski-frame iframe!"
                );
            }
        }
        wb.ext_host.js_host().shutdown().await;
    }

    #[tokio::test]
    async fn phase4_p1_apis_and_native_ops_drive_live_workbench_e2e() {
        if std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }

        let tmp = tempfile::tempdir().expect("tempdir");
        let ws_dir = tmp.path().join("workspace");
        std::fs::create_dir_all(&ws_dir).expect("mkdir ws");
        std::fs::write(ws_dir.join("hello.rs"), "pub fn oxide_needle() {}\n").expect("write ws");

        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().join("store"),
            ..ConverterConfig::default()
        })
        .expect("handler");

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("extension/package.json", opts).expect("pkg");
            zip.write_all(
                br#"{
                "name": "p4-suite",
                "publisher": "qa",
                "version": "1.0.0",
                "main": "./extension.js",
                "contributes": {
                    "commands": [{ "command": "qa.runPhase4", "title": "QA: Phase 4" }]
                }
            }"#,
            )
            .expect("write pkg");
            zip.start_file("extension/extension.js", opts).expect("js");
            zip.write_all(
                br##"
                const vscode = require('vscode');
                const keytar = require('keytar');
                const rg = require('@vscode/ripgrep');
                exports.activate = (ctx) => {
                    ctx.subscriptions.push(
                        vscode.commands.registerCommand('qa.runPhase4', async (wsRoot) => {
                            await ctx.secrets.store('apiKey', 'aead-secret-42');
                            const gotSecret = await ctx.secrets.get('apiKey');
                            await keytar.setPassword('git-cred', 'bot', 'ghp_999');
                            const creds = await keytar.findCredentials('git-cred');
                            const hits = await rg.search(wsRoot, 'oxide_needle', {});

                            const bp = new vscode.SourceBreakpoint(
                                new vscode.Location(vscode.Uri.file(wsRoot + '/hello.rs'), new vscode.Position(0, 0))
                            );
                            vscode.debug.addBreakpoints([bp]);

                            const sc = vscode.scm.createSourceControl('gitlens-mock', 'GitLens Mock');
                            const grp = sc.createResourceGroup('changes', 'Changes');
                            grp.resourceStates = [{ resourceUri: vscode.Uri.file(wsRoot + '/hello.rs') }];

                            const tc = vscode.tests.createTestController('rust-tests', 'Rust Tests');
                            const item = tc.createTestItem('t1', 'test_alpha', vscode.Uri.file(wsRoot + '/hello.rs'));
                            tc.items.add(item);
                            const run = tc.createTestRun({ name: 'CI' });
                            run.passed(item);

                            const cc = vscode.comments.createCommentController('pr-review', 'PR Review');
                            cc.createCommentThread(
                                vscode.Uri.file(wsRoot + '/hello.rs'),
                                new vscode.Range(0, 0, 0, 10),
                                [{ author: { name: 'Reviewer' }, body: 'Looks clean!' }]
                            );

                            await vscode.tasks.executeTask(
                                new vscode.Task(
                                    { type: 'shell' },
                                    vscode.TaskScope.Workspace,
                                    'P4 Echo',
                                    'qa',
                                    new vscode.ShellExecution('echo p4-rpc-task')
                                )
                            );
                            return { gotSecret, credsCount: creds.length, hitsCount: hits.length };
                        })
                    );
                };
                "##,
            )
            .expect("write js");
            zip.finish().expect("finish");
        }

        let converted = handler
            .convert_vsix_bytes(&cursor.into_inner(), true)
            .expect("convert");
        let wb = Arc::new(OxideWorkbench::new(WorkspaceTrustState::Trusted));
        wb.open_workspace_folder(&ws_dir);
        bind_main_thread_rpc(&wb);
        wb.mount_converted_extension(&converted).expect("mount");

        let res = wb
            .ext_host
            .execute_extension_command(
                "qa.runPhase4",
                vec![json!(ws_dir.display().to_string())],
                CancellationToken::none(),
            )
            .await
            .expect("exec p4");

        assert_eq!(res["gotSecret"], "aead-secret-42");
        assert_eq!(res["credsCount"], 1);
        assert_eq!(res["hitsCount"], 1);

        tokio::time::sleep(std::time::Duration::from_millis(120)).await;

        assert_eq!(
            wb.secrets
                .get("qa.p4-suite", "apiKey")
                .expect("secret")
                .as_deref(),
            Some("aead-secret-42")
        );
        assert_eq!(wb.debug.list_breakpoints().len(), 1);
        assert_eq!(
            wb.scm_providers.read().expect("scm").list_providers().len(),
            1
        );
        assert_eq!(wb.testing.read().expect("tests").summary(), (1, 1, 0, 0));
        assert_eq!(
            wb.comments.read().expect("comments").list_threads().len(),
            1
        );
        assert!(!wb.tasks.list_runs().is_empty());

        wb.ext_host.js_host().shutdown().await;
    }

    #[tokio::test]
    async fn phase5_webviews_notebooks_and_ai_mcp_drive_live_workbench_e2e() {
        if std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }

        let tmp = tempfile::tempdir().expect("tempdir");
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().join("store"),
            ..ConverterConfig::default()
        })
        .expect("handler");

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("extension/package.json", opts).expect("pkg");
            zip.write_all(
                br#"{
                "name": "p5-suite",
                "publisher": "qa",
                "version": "1.0.0",
                "main": "./extension.js",
                "contributes": {
                    "commands": [{ "command": "qa.runPhase5", "title": "QA: Phase 5" }]
                }
            }"#,
            )
            .expect("write pkg");
            zip.start_file("extension/extension.js", opts).expect("js");
            zip.write_all(
                br##"
                const vscode = require('vscode');
                exports.activate = (ctx) => {
                    ctx.subscriptions.push(
                        vscode.commands.registerCommand('qa.runPhase5', async () => {
                            const panel = vscode.window.createWebviewPanel('oxide.diagram', 'DrawIO', 1, { enableScripts: true });
                            panel.webview.html = '<div id="canvas">Diagram</div>';
                            await panel.webview.postMessage({ action: 'render' });
                            vscode.window.registerCustomEditorProvider('oxide.drawio', {});
                            vscode.notebooks.createNotebookController('py-kernel', 'jupyter-notebook', 'Python 3');
                            vscode.lm.registerTool('repo_grep', { displayName: 'Repo Grep', description: 'Search code' });
                            vscode.chat.createChatParticipant('oxide.assistant', () => {});
                            vscode.mcp.registerMcpServerDefinitionProvider('local-mcp', {
                                provideMcpServerDefinitions: () => [{ id: 'mcp.docs', label: 'Docs MCP', command: 'mcp-docs', args: ['--stdio'] }]
                            });
                            return 'PHASE5_OK';
                        })
                    );
                };
                "##,
            )
            .expect("write js");
            zip.finish().expect("finish");
        }

        let converted = handler
            .convert_vsix_bytes(&cursor.into_inner(), true)
            .expect("convert");
        let wb = Arc::new(OxideWorkbench::new(WorkspaceTrustState::Trusted));
        bind_main_thread_rpc(&wb);
        wb.mount_converted_extension(&converted).expect("mount");

        let res = wb
            .ext_host
            .execute_extension_command("qa.runPhase5", vec![], CancellationToken::none())
            .await
            .expect("exec p5");
        assert_eq!(res, json!("PHASE5_OK"));

        tokio::time::sleep(std::time::Duration::from_millis(80)).await;

        {
            let wv = wb.webviews.read().expect("wv");
            assert_eq!(wv.list_panels().len(), 1);
            assert!(wv.list_panels()[0].html.contains("Diagram"));
            assert_eq!(wv.list_custom_editors().len(), 1);
            assert_eq!(wb.notebooks.read().expect("nb").list_controllers().len(), 1);
            let ai = wb.ai_mcp.read().expect("ai");
            assert_eq!(ai.list_tools().len(), 1);
            assert_eq!(ai.list_chat_participants().len(), 1);
            assert_eq!(ai.list_mcp_servers().len(), 1);
        }

        wb.ext_host.js_host().shutdown().await;
    }

    #[tokio::test]
    async fn webview_view_provider_resolves_html_and_exchanges_bidirectional_messages() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().join("store"),
            ..ConverterConfig::default()
        })
        .expect("handler");

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("extension/package.json", opts).expect("pkg");
            zip.write_all(
                br#"{
                "name": "agent-wv",
                "publisher": "qa",
                "version": "1.0.0",
                "main": "./extension.js",
                "contributes": {
                    "viewsContainers": {
                        "activitybar": [{ "id": "qa-agent", "title": "QA Agent", "icon": "icon.svg" }]
                    },
                    "views": {
                        "qa-agent": [{ "id": "qa.agentView", "name": "QA Agent", "type": "webview" }]
                    }
                }
            }"#,
            )
            .expect("write pkg");
            zip.start_file("extension/extension.js", opts).expect("js");
            zip.write_all(
                br##"
                const vscode = require('vscode');
                exports.activate = (ctx) => {
                    ctx.subscriptions.push(
                        vscode.window.registerWebviewViewProvider('qa.agentView', {
                            resolveWebviewView(webviewView) {
                                webviewView.webview.options = { enableScripts: true };
                                webviewView.webview.html = '<!DOCTYPE html><html><body><div id="agent">Live Agent UI</div></body></html>';
                                webviewView.webview.onDidReceiveMessage((msg) => {
                                    webviewView.webview.postMessage({ echo: msg.prompt || 'none' });
                                });
                            }
                        })
                    );
                };
                "##,
            )
            .expect("write js");
            zip.finish().expect("finish");
        }

        let converted = handler
            .convert_vsix_bytes(&cursor.into_inner(), true)
            .expect("convert");
        let wb = Arc::new(OxideWorkbench::new(WorkspaceTrustState::Trusted));
        bind_main_thread_rpc(&wb);
        wb.mount_converted_extension(&converted).expect("mount");

        let resolved = wb
            .ext_host
            .resolve_webview_view("qa.agentView", "wvview.qa.agentView", "QA Agent")
            .await
            .expect("resolve webview view");
        assert!(resolved);
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;

        {
            let wv = wb.webviews.read().expect("wv");
            let panel = wv
                .find_panel_by_view_type("qa.agentView")
                .expect("panel created");
            assert!(panel.html.contains("Live Agent UI"));
            assert!(panel.html_version >= 1);
        }

        wb.ext_host
            .post_message_to_webview("wvview.qa.agentView", json!({ "prompt": "hello-rust" }))
            .await
            .expect("post message");
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;

        {
            let mut wv = wb.webviews.write().expect("wv write");
            let replies = wv.drain_host_to_webview_messages("wvview.qa.agentView");
            assert_eq!(replies.len(), 1);
            assert_eq!(replies[0]["echo"], json!("hello-rust"));
        }

        wb.ext_host.js_host().shutdown().await;
    }
}
