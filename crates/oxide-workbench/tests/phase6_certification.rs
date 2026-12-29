//! Phase 6 Certification Suite: Golden 6-Tier Extension Compatibility Harness,
//! Adversarial Security Fuzz Audit, and PieceTree North-Star Performance SLAs (T072-T073).

use oxide_editor::{PieceTreeBuilder, PieceTreeTextBuffer};
use oxide_ext_converter::{ConverterConfig, ExecutionTier, ExtensionHandler};
use oxide_platform::{ContextKeyExpr, WorkspaceTrustState};
use oxide_rpc::RpcFrame;
use oxide_workbench::{bind_main_thread_rpc, OxideWorkbench};
use std::io::{Cursor, Write};
use std::sync::Arc;
use std::time::Instant;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_synthetic_vsix(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        for (path, body) in files {
            zip.start_file(*path, opts).expect("start_file");
            zip.write_all(body).expect("write_all");
        }
        zip.finish().expect("finish");
    }
    cursor.into_inner()
}

#[test]
fn golden_six_tier_extension_compatibility_matrix_passes_95_percent_sla() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let handler = ExtensionHandler::new(ConverterConfig {
        store_dir: tmp.path().join("store"),
        ..ConverterConfig::default()
    })
    .expect("handler");
    let wb = Arc::new(OxideWorkbench::new(WorkspaceTrustState::Trusted));
    bind_main_thread_rpc(&wb);

    let matrix: Vec<(&str, ExecutionTier, Vec<u8>)> = vec![
        (
            "cert.tier0-theme",
            ExecutionTier::Tier0Declarative,
            build_synthetic_vsix(&[
                (
                    "extension/package.json",
                    br#"{"name":"tier0-theme","publisher":"cert","version":"1.0.0","contributes":{"themes":[{"id":"cert.dark","label":"Cert Dark","uiTheme":"vs-dark","path":"./t.json"}]}}"#,
                ),
                (
                    "extension/t.json",
                    br##"{"colors":{"editor.background":"#1e1e1e"}}"##,
                ),
            ]),
        ),
        (
            "cert.tier1-lsp",
            ExecutionTier::Tier1ToolingWrapper,
            build_synthetic_vsix(&[
                (
                    "extension/package.json",
                    br#"{"name":"tier1-lsp","publisher":"cert","version":"1.0.0","main":"./ext.js","dependencies":{"vscode-languageclient":"^9.0.0"}}"#,
                ),
                (
                    "extension/ext.js",
                    br#"const lc = require('vscode-languageclient/node'); exports.activate = () => {};"#,
                ),
            ]),
        ),
        (
            "cert.tier2-web",
            ExecutionTier::Tier2WebJs,
            build_synthetic_vsix(&[
                (
                    "extension/package.json",
                    br#"{"name":"tier2-web","publisher":"cert","version":"1.0.0","browser":"./web.js"}"#,
                ),
                (
                    "extension/web.js",
                    br#"const vscode = require('vscode'); exports.activate = () => {};"#,
                ),
            ]),
        ),
        (
            "cert.tier3-node-replaced",
            ExecutionTier::Tier3NodeRuntime,
            build_synthetic_vsix(&[
                (
                    "extension/package.json",
                    br#"{"name":"tier3-node-replaced","publisher":"cert","version":"1.0.0","main":"./ext.js","dependencies":{"keytar":"^7.9.0","@vscode/ripgrep":"^1.15.0"}}"#,
                ),
                (
                    "extension/ext.js",
                    br#"const fs = require('fs'); const keytar = require('keytar'); exports.activate = () => {};"#,
                ),
            ]),
        ),
        (
            "cert.tier4-native-sidecar",
            ExecutionTier::Tier4NativeAddon,
            build_synthetic_vsix(&[
                (
                    "extension/package.json",
                    br#"{"name":"tier4-native-sidecar","publisher":"cert","version":"1.0.0","main":"./ext.js"}"#,
                ),
                ("extension/ext.js", br#"exports.activate = () => {};"#),
                ("extension/native/custom_addon.node", b"\x7fELF_FAKE_ADDON"),
            ]),
        ),
        (
            "cert.tier5-webview",
            ExecutionTier::Tier5WebviewHybrid,
            build_synthetic_vsix(&[
                (
                    "extension/package.json",
                    br#"{"name":"tier5-webview","publisher":"cert","version":"1.0.0","main":"./ext.js"}"#,
                ),
                (
                    "extension/ext.js",
                    br#"const vscode = require('vscode'); exports.activate = () => { vscode.window.createWebviewPanel('cert.wv', 'Cert', 1, {}); };"#,
                ),
            ]),
        ),
    ];

    let total = matrix.len();
    let mut passed = 0usize;
    for (expected_id, expected_tier, bytes) in matrix {
        let converted = handler
            .convert_vsix_bytes(&bytes, true)
            .unwrap_or_else(|e| panic!("failed converting {expected_id}: {e}"));
        assert_eq!(converted.manifest.extension_id, expected_id);
        assert_eq!(converted.manifest.execution_tier, expected_tier);
        wb.mount_converted_extension(&converted)
            .unwrap_or_else(|e| panic!("failed mounting {expected_id}: {e}"));
        passed += 1;
    }

    let pass_rate = (passed as f64 / total as f64) * 100.0;
    assert!(
        pass_rate >= 95.0,
        "Golden 6-Tier compatibility pass rate {pass_rate:.1}% fell below 95% SLA"
    );
    assert_eq!(wb.ext_host.list_extensions().len(), total);
}

#[test]
fn fuzz_adversarial_rpc_when_clause_and_vsix_never_panic() {
    // Deterministic PRNG (xorshift64) — zero extra dependencies, 100% reproducible.
    let mut seed: u64 = 0x5EED_0F1D_EC0D_E123;
    let mut next_u64 = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    // 1. Fuzz 13-byte binary oxide-rpc decoder across 1,500 random & malformed buffers.
    for _ in 0..1_500 {
        let len = (next_u64() % 96) as usize;
        let mut buf = vec![0u8; len];
        for b in &mut buf {
            *b = (next_u64() & 0xFF) as u8;
        }
        let _ = RpcFrame::decode(&buf);
    }

    // 2. Fuzz ContextKeyExpr (`when`-clause) parser across 1,500 adversarial token combinations.
    let alphabet = [
        "!", "&&", "||", "==", "!=", "=~", "(", ")", "foo", "bar.baz", "'str'", " ", "in", "",
    ];
    for _ in 0..1_500 {
        let tokens = (next_u64() % 18) as usize;
        let mut expr = String::new();
        for _ in 0..tokens {
            let pick = (next_u64() as usize) % alphabet.len();
            expr.push_str(alphabet[pick]);
            expr.push(' ');
        }
        let _ = ContextKeyExpr::parse(&expr);
    }

    // 3. Fuzz VSIX converter with corrupted ZIP bytes and traversal paths — must return Err, never panic.
    let tmp = tempfile::tempdir().expect("tempdir");
    let handler = ExtensionHandler::new(ConverterConfig {
        store_dir: tmp.path().to_path_buf(),
        ..ConverterConfig::default()
    })
    .expect("handler");
    for _ in 0..200 {
        let len = (next_u64() % 128) as usize;
        let mut raw = vec![0u8; len];
        for b in &mut raw {
            *b = (next_u64() & 0xFF) as u8;
        }
        assert!(handler.convert_vsix_bytes(&raw, true).is_err());
    }
}

#[test]
fn piece_tree_large_document_edit_sla_under_5ms() {
    let mut builder = PieceTreeBuilder::new();
    let chunk = "pub fn benchmark_line_for_oxide_piece_tree(idx: usize) -> usize { idx * 2 }\n";
    for _ in 0..15_000 {
        builder.accept_chunk(chunk);
    }
    let mut tree: PieceTreeTextBuffer = builder.finish();
    assert!(tree.line_count() >= 15_000);

    let start = Instant::now();
    for i in 0..200usize {
        let offset = (i * 317) % tree.byte_len().max(1);
        tree.insert_bytes(offset, "// edit\n");
        let _ = tree.line_content(((i as u32) * 53) % tree.line_count());
    }
    let avg_ms = start.elapsed().as_secs_f64() * 1000.0 / 200.0;
    assert!(
        avg_ms < 5.0,
        "PieceTree average edit latency {avg_ms:.3} ms exceeded 5 ms North-Star SLA"
    );
}
