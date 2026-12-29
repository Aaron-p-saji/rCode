//! Workbench `MainThread*` P0 RPC handler bindings (T043 / ADR-0008 / ADR-0014).
//!
//! Connects every P0 `MainContextId` proxy invoked by extensions inside `oxide-ext-host`
//! directly into live [`OxideWorkbench`] state using `Weak<OxideWorkbench>` (zero Arc cycles).

use crate::{
    LanguageFeatureKind, NotificationSeverity, OxideWorkbench, StatusBarEntry, WorkspaceDiagnostic,
};
use oxide_base::Uri;
use oxide_editor::{DiagnosticSeverity, Position, Range, TextEdit};
use oxide_platform::ConfigScope;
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
                            wb.commands.execute(cmd_id, rest).map_err(|e| RpcErrorBody {
                                name: "CommandError".into(),
                                message: e.to_string(),
                                code: None,
                            })
                        }
                        "$getCommands" => {
                            let mut list = wb.commands.list_ids();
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
        for ext in &installed {
            let id = &ext.manifest.extension_id;
            wb.ext_host
                .activate_extension(id, "*")
                .await
                .unwrap_or_else(|e| panic!("Real extension '{id}' failed to activate: {e}"));
        }
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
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
            "Activated {} real extensions | commands={} | statusBar={} | outputChannels={:?}",
            installed.len(),
            cmds.len(),
            sb.len(),
            out
        );
        wb.ext_host.js_host().shutdown().await;
    }
}
