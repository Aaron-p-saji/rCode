//! Built-In Native Markdown (`.md`) & MDX (`.mdx`) Live Preview / Reader Engine (`T135`).
//!
//! Mirrors VS Code's `extensions/markdown-language-features/` with full MDX support:
//! - YAML Frontmatter metadata pills (`--- ... ---`)
//! - MDX `import` / `export` collapsible header bar & JSX `<Component prop="...">...</Component>` cards
//! - Headings `H1`–`H6` with clickable Table of Contents (TOC)
//! - Inline `**bold**`, `*italic*`, `~~strikethrough~~`, `` `code` ``, `[link](url)`, `![alt](src)`
//! - Fenced code blocks with language badge and one-click Copy button
//! - GFM Tables, Interactive Task List Checkboxes (`- [x]` / `- [ ]`), Blockquotes & GitHub Callouts
//!   (`[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`), Lists & Horizontal Rules.

use crate::ui::icons::{icon_button, inline_icon, Codicon};
use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, Layout, Margin, Rect, RichText, ScrollArea, Stroke,
    Ui,
};
use std::path::{Path, PathBuf};

/// Display mode for `.md` / `.mdx` documents inside the Editor Area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MarkdownPreviewMode {
    #[default]
    Source,
    SideBySide,
    Preview,
}

/// Interactive actions returned from [`render_markdown_preview`] back to `OxideDesktopApp`.
#[derive(Debug, Default)]
pub struct MarkdownPreviewOutcome {
    pub set_mode: Option<MarkdownPreviewMode>,
    pub toggle_task_line: Option<usize>,
    pub open_local_file: Option<PathBuf>,
    pub copy_text: Option<String>,
    pub notify_info: Option<String>,
}

/// GitHub-flavored callout alert kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

/// Parsed block element inside a Markdown or MDX document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownBlock {
    Frontmatter(Vec<(String, String)>),
    MdxStatement(String),
    MdxComponent {
        tag: String,
        attrs: String,
        body: Vec<MarkdownBlock>,
    },
    Heading {
        level: u8,
        text: String,
    },
    Paragraph(String),
    CodeBlock {
        lang: String,
        code: String,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    TaskItem {
        line_idx: usize,
        checked: bool,
        text: String,
    },
    ListItem {
        bullet: String,
        indent: usize,
        text: String,
    },
    Blockquote {
        alert: Option<AlertKind>,
        lines: Vec<String>,
    },
    HorizontalRule,
}

/// Inline formatted span inside paragraphs, headings, table cells, and lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineSpan {
    Plain(String),
    Bold(String),
    Italic(String),
    BoldItalic(String),
    Strike(String),
    Code(String),
    Link { label: String, target: String },
    Image { alt: String, src: String },
}

/// Parses a Markdown or MDX source buffer into structured [`MarkdownBlock`]s.
pub fn parse_markdown_mdx(src: &str, is_mdx: bool) -> Vec<MarkdownBlock> {
    let lines: Vec<&str> = src.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0usize;

    // 1. Optional YAML frontmatter at top of file (`--- ... ---`)
    if lines.first().map(|l| l.trim()) == Some("---") {
        let mut j = 1;
        let mut kv = Vec::new();
        let mut closed = false;
        while j < lines.len() {
            let trimmed = lines[j].trim();
            if trimmed == "---" || trimmed == "..." {
                closed = true;
                j += 1;
                break;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                kv.push((
                    k.trim().to_string(),
                    v.trim().trim_matches('"').trim_matches('\'').to_string(),
                ));
            }
            j += 1;
        }
        if closed && !kv.is_empty() {
            blocks.push(MarkdownBlock::Frontmatter(kv));
            i = j;
        }
    }

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // 2. Fenced Code Block (``` or ~~~)
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fence = if trimmed.starts_with("```") {
                "```"
            } else {
                "~~~"
            };
            let lang = trimmed[3..].trim().to_string();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with(fence) {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(MarkdownBlock::CodeBlock {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        // 3. MDX `import` / `export` top-level statements
        if is_mdx
            && (trimmed.starts_with("import ")
                || trimmed.starts_with("export const ")
                || trimmed.starts_with("export default ")
                || trimmed.starts_with("export function "))
        {
            blocks.push(MarkdownBlock::MdxStatement(trimmed.to_string()));
            i += 1;
            continue;
        }

        // 4. MDX JSX Component block (`<Component props... />` or `<Component>...</Component>`)
        if is_mdx && is_jsx_component_start(trimmed) {
            if let Some((tag, attrs, self_closing, inline_body)) = parse_jsx_open_tag(trimmed) {
                i += 1;
                if self_closing {
                    blocks.push(MarkdownBlock::MdxComponent {
                        tag,
                        attrs,
                        body: Vec::new(),
                    });
                    continue;
                }
                if let Some(ib) = inline_body {
                    let inner = parse_markdown_mdx(&ib, true);
                    blocks.push(MarkdownBlock::MdxComponent {
                        tag,
                        attrs,
                        body: inner,
                    });
                    continue;
                }
                let close_marker = format!("</{tag}>");
                let mut inner_lines = Vec::new();
                while i < lines.len() && !lines[i].trim().contains(&close_marker) {
                    inner_lines.push(lines[i]);
                    i += 1;
                }
                if i < lines.len() {
                    i += 1;
                }
                let body = parse_markdown_mdx(&inner_lines.join("\n"), true);
                blocks.push(MarkdownBlock::MdxComponent { tag, attrs, body });
                continue;
            }
        }

        // 5. Horizontal Rule (`---`, `***`, `___`)
        if is_horizontal_rule(trimmed) {
            blocks.push(MarkdownBlock::HorizontalRule);
            i += 1;
            continue;
        }

        // 6. ATX Headings (`#` .. `######`)
        if let Some((level, text)) = parse_heading(trimmed) {
            blocks.push(MarkdownBlock::Heading { level, text });
            i += 1;
            continue;
        }

        // 7. GFM Table (`| h1 | h2 |` followed by `| --- | --- |`)
        if trimmed.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1].trim()) {
            let headers = split_table_row(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let row_t = lines[i].trim();
                if row_t.is_empty() || !row_t.contains('|') {
                    break;
                }
                rows.push(split_table_row(row_t));
                i += 1;
            }
            blocks.push(MarkdownBlock::Table { headers, rows });
            continue;
        }

        // 8. Blockquotes & GitHub Callouts (`> [!NOTE]`, `> ...`)
        if trimmed.starts_with('>') {
            let mut quote_lines = Vec::new();
            let mut alert = None;
            let mut first = true;
            while i < lines.len() && lines[i].trim().starts_with('>') {
                let content = lines[i]
                    .trim()
                    .trim_start_matches('>')
                    .trim_start()
                    .to_string();
                if first {
                    first = false;
                    if let Some(kind) = parse_alert_marker(&content) {
                        alert = Some(kind);
                        i += 1;
                        continue;
                    }
                }
                quote_lines.push(content);
                i += 1;
            }
            blocks.push(MarkdownBlock::Blockquote {
                alert,
                lines: quote_lines,
            });
            continue;
        }

        // 9. Interactive Task List item (`- [x] ...` / `- [ ] ...`)
        if let Some((checked, body)) = parse_task_item(trimmed) {
            blocks.push(MarkdownBlock::TaskItem {
                line_idx: i,
                checked,
                text: body,
            });
            i += 1;
            continue;
        }

        // 10. Unordered or Ordered List item
        if let Some((bullet, text)) = parse_list_item(trimmed) {
            let indent = line.chars().take_while(|c| *c == ' ' || *c == '\t').count() / 2;
            blocks.push(MarkdownBlock::ListItem {
                bullet,
                indent,
                text,
            });
            i += 1;
            continue;
        }

        // 11. Paragraph (merge consecutive plain lines)
        let mut para = Vec::new();
        while i < lines.len() {
            let t = lines[i].trim();
            if t.is_empty()
                || t.starts_with('#')
                || t.starts_with("```")
                || t.starts_with("~~~")
                || t.starts_with('>')
                || is_horizontal_rule(t)
                || parse_task_item(t).is_some()
                || parse_list_item(t).is_some()
                || (is_mdx && is_jsx_component_start(t))
            {
                break;
            }
            para.push(t);
            i += 1;
        }
        if !para.is_empty() {
            blocks.push(MarkdownBlock::Paragraph(para.join(" ")));
        }
    }

    blocks
}

/// Parses inline Markdown formatting (`**bold**`, `*italic*`, `` `code` ``, `~~strike~~`, `[link](url)`, `![img](src)`).
pub fn parse_inline_spans(input: &str) -> Vec<InlineSpan> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let mut plain_start = 0usize;

    let flush_plain = |out: &mut Vec<InlineSpan>, start: usize, end: usize| {
        if end > start {
            out.push(InlineSpan::Plain(input[start..end].to_string()));
        }
    };

    while i < bytes.len() {
        // Inline code: `...`
        if bytes[i] == b'`' {
            if let Some(rel_end) = input[i + 1..].find('`') {
                flush_plain(&mut out, plain_start, i);
                out.push(InlineSpan::Code(input[i + 1..i + 1 + rel_end].to_string()));
                i += rel_end + 2;
                plain_start = i;
                continue;
            }
        }
        // Image: ![alt](src)
        if bytes[i] == b'!' && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            if let Some((alt, src, consumed)) = parse_bracket_paren(&input[i + 1..]) {
                flush_plain(&mut out, plain_start, i);
                out.push(InlineSpan::Image { alt, src });
                i += 1 + consumed;
                plain_start = i;
                continue;
            }
        }
        // Link: [label](target)
        if bytes[i] == b'[' {
            if let Some((label, target, consumed)) = parse_bracket_paren(&input[i..]) {
                flush_plain(&mut out, plain_start, i);
                out.push(InlineSpan::Link { label, target });
                i += consumed;
                plain_start = i;
                continue;
            }
        }
        // Bold+Italic: ***...***
        if input[i..].starts_with("***") {
            if let Some(rel) = input[i + 3..].find("***") {
                flush_plain(&mut out, plain_start, i);
                out.push(InlineSpan::BoldItalic(
                    input[i + 3..i + 3 + rel].to_string(),
                ));
                i += rel + 6;
                plain_start = i;
                continue;
            }
        }
        // Bold: **...**
        if input[i..].starts_with("**") {
            if let Some(rel) = input[i + 2..].find("**") {
                flush_plain(&mut out, plain_start, i);
                out.push(InlineSpan::Bold(input[i + 2..i + 2 + rel].to_string()));
                i += rel + 4;
                plain_start = i;
                continue;
            }
        }
        // Strikethrough: ~~...~~
        if input[i..].starts_with("~~") {
            if let Some(rel) = input[i + 2..].find("~~") {
                flush_plain(&mut out, plain_start, i);
                out.push(InlineSpan::Strike(input[i + 2..i + 2 + rel].to_string()));
                i += rel + 4;
                plain_start = i;
                continue;
            }
        }
        // Italic: *...*
        if bytes[i] == b'*' && !input[i..].starts_with("**") {
            if let Some(rel) = input[i + 1..].find('*') {
                if rel > 0 {
                    flush_plain(&mut out, plain_start, i);
                    out.push(InlineSpan::Italic(input[i + 1..i + 1 + rel].to_string()));
                    i += rel + 2;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Advance one UTF-8 char
        let ch_len = input[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        i += ch_len;
    }

    flush_plain(&mut out, plain_start, bytes.len());
    out
}

/// Toggles a GFM task checkbox (`- [ ]` <-> `- [x]`) at 0-based `line_idx` inside Markdown source.
pub fn toggle_markdown_task_checkbox(src: &str, line_idx: usize) -> String {
    let had_trailing_nl = src.ends_with('\n');
    let mut lines: Vec<String> = src.lines().map(ToString::to_string).collect();
    if let Some(line) = lines.get_mut(line_idx) {
        if line.contains("[ ]") {
            *line = line.replacen("[ ]", "[x]", 1);
        } else if line.contains("[x]") {
            *line = line.replacen("[x]", "[ ]", 1);
        } else if line.contains("[X]") {
            *line = line.replacen("[X]", "[ ]", 1);
        }
    }
    let mut out = lines.join("\n");
    if had_trailing_nl {
        out.push('\n');
    }
    out
}

/// Renders the full native Markdown / MDX live preview panel with toolbar, optional TOC,
/// GFM tables, interactive task checkboxes, GitHub alerts, code copy buttons, and MDX cards.
#[allow(clippy::too_many_arguments)]
pub fn render_markdown_preview(
    ui: &mut Ui,
    source: &str,
    file_path: Option<&Path>,
    mode: MarkdownPreviewMode,
    show_toc: &mut bool,
    palette: &ResolvedUiPalette,
) -> MarkdownPreviewOutcome {
    let mut out = MarkdownPreviewOutcome::default();
    let is_mdx = file_path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mdx"));
    let doc_name = file_path
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("Preview");
    let blocks = parse_markdown_mdx(source, is_mdx);

    // Top Preview Toolbar (matching VS Code Markdown Preview header)
    egui::Frame::new()
        .fill(palette.tab_inactive_bg)
        .inner_margin(Margin::symmetric(12, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                inline_icon(ui, Codicon::Book, 13.5, palette.link_fg);
                ui.label(
                    RichText::new(format!(
                        "{} Preview: {doc_name}",
                        if is_mdx { "MDX" } else { "Markdown" }
                    ))
                    .size(12.0)
                    .strong()
                    .color(Color32::WHITE),
                );
                if is_mdx {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(0x4E, 0x34, 0x16))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("MDX")
                                    .size(9.5)
                                    .strong()
                                    .color(Color32::from_rgb(0xF9, 0xAC, 0x00)),
                            );
                        });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    if icon_button(
                        ui,
                        Codicon::CloseX,
                        20.0,
                        12.0,
                        "Return to Source Editor",
                        palette.muted_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
                        out.set_mode = Some(MarkdownPreviewMode::Source);
                    }
                    let split_lbl = if mode == MarkdownPreviewMode::SideBySide {
                        "Full Preview"
                    } else {
                        "Split Editor"
                    };
                    if ui.small_button(split_lbl).clicked() {
                        out.set_mode = Some(if mode == MarkdownPreviewMode::SideBySide {
                            MarkdownPreviewMode::Preview
                        } else {
                            MarkdownPreviewMode::SideBySide
                        });
                    }
                    let toc_lbl = if *show_toc { "Hide TOC" } else { "TOC" };
                    if ui.small_button(toc_lbl).clicked() {
                        *show_toc = !*show_toc;
                    }
                });
            });
        });

    let headings: Vec<(u8, String)> = blocks
        .iter()
        .filter_map(|b| match b {
            MarkdownBlock::Heading { level, text } => Some((*level, text.clone())),
            _ => None,
        })
        .collect();

    ScrollArea::vertical()
        .id_salt(("oxide_md_preview_scroll", doc_name))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let max_content_w = ui.available_width().min(840.0);
            let side_pad = ((ui.available_width() - max_content_w) * 0.5).max(20.0) as i8;

            egui::Frame::new()
                .fill(palette.editor_bg)
                .inner_margin(Margin {
                    left: side_pad,
                    right: side_pad,
                    top: 16,
                    bottom: 28,
                })
                .show(ui, |ui| {
                    ui.set_min_width(max_content_w - 40.0);

                    // Optional Table of Contents card
                    if *show_toc && !headings.is_empty() {
                        egui::Frame::new()
                            .fill(palette.card_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(
                                    RichText::new("TABLE OF CONTENTS")
                                        .size(10.5)
                                        .strong()
                                        .color(palette.muted_fg),
                                );
                                ui.add_space(4.0);
                                for (lvl, text) in &headings {
                                    let indent = (lvl.saturating_sub(1) as f32) * 12.0;
                                    ui.horizontal(|ui| {
                                        ui.add_space(indent);
                                        ui.label(
                                            RichText::new(format!("• {text}"))
                                                .size(11.5)
                                                .color(palette.link_fg),
                                        );
                                    });
                                }
                            });
                        ui.add_space(12.0);
                    }

                    // Group consecutive MDX import/export statements cleanly at top
                    let mdx_stmts: Vec<&str> = blocks
                        .iter()
                        .filter_map(|b| match b {
                            MarkdownBlock::MdxStatement(s) => Some(s.as_str()),
                            _ => None,
                        })
                        .collect();
                    if !mdx_stmts.is_empty() {
                        egui::CollapsingHeader::new(
                            RichText::new(format!("MDX Imports / Exports ({})", mdx_stmts.len()))
                                .size(11.0)
                                .color(Color32::from_rgb(0xF9, 0xAC, 0x00)),
                        )
                        .id_salt(("oxide_mdx_imports", doc_name))
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::Frame::new()
                                .fill(palette.card_bg)
                                .corner_radius(CornerRadius::same(3))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    for s in &mdx_stmts {
                                        ui.label(
                                            RichText::new(*s)
                                                .monospace()
                                                .size(11.0)
                                                .color(palette.muted_fg),
                                        );
                                    }
                                });
                        });
                        ui.add_space(8.0);
                    }

                    for (idx, block) in blocks.iter().enumerate() {
                        render_block(ui, block, idx, file_path, palette, &mut out);
                    }
                });
        });

    out
}

fn render_block(
    ui: &mut Ui,
    block: &MarkdownBlock,
    idx: usize,
    file_path: Option<&Path>,
    palette: &ResolvedUiPalette,
    out: &mut MarkdownPreviewOutcome,
) {
    match block {
        MarkdownBlock::MdxStatement(_) => {}
        MarkdownBlock::Frontmatter(kv) => {
            egui::Frame::new()
                .fill(palette.card_bg)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(10.0, 4.0);
                        for (k, v) in kv {
                            ui.label(
                                RichText::new(format!("{k}:"))
                                    .size(11.0)
                                    .strong()
                                    .color(palette.muted_fg),
                            );
                            ui.label(RichText::new(v).size(11.0).color(palette.editor_fg));
                        }
                    });
                });
            ui.add_space(12.0);
        }
        MarkdownBlock::MdxComponent { tag, attrs, body } => {
            egui::Frame::new()
                .fill(palette.card_bg)
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xE4, 0x5B, 0x32)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("<{tag}>"))
                                .monospace()
                                .size(11.5)
                                .strong()
                                .color(Color32::from_rgb(0xE4, 0x5B, 0x32)),
                        );
                        if !attrs.is_empty() {
                            ui.label(
                                RichText::new(attrs)
                                    .monospace()
                                    .size(10.5)
                                    .color(palette.muted_fg),
                            );
                        }
                    });
                    if !body.is_empty() {
                        ui.add_space(6.0);
                        for (ci, child) in body.iter().enumerate() {
                            render_block(ui, child, idx * 100 + ci + 1, file_path, palette, out);
                        }
                    }
                });
            ui.add_space(10.0);
        }
        MarkdownBlock::Heading { level, text } => {
            let size = match level {
                1 => 24.0,
                2 => 19.5,
                3 => 16.0,
                4 => 14.0,
                _ => 13.0,
            };
            ui.add_space(if *level <= 2 { 10.0 } else { 6.0 });
            ui.label(
                RichText::new(text)
                    .size(size)
                    .strong()
                    .color(Color32::WHITE),
            );
            if *level <= 2 {
                ui.add_space(3.0);
                let r = ui.available_rect_before_wrap();
                ui.painter().line_segment(
                    [pos2(r.min.x, r.min.y), pos2(r.max.x, r.min.y)],
                    Stroke::new(1.0_f32, palette.border),
                );
            }
            ui.add_space(6.0);
        }
        MarkdownBlock::Paragraph(text) => {
            render_inline_rich_text(ui, text, 13.5, file_path, palette, out);
            ui.add_space(8.0);
        }
        MarkdownBlock::CodeBlock { lang, code } => {
            egui::Frame::new()
                .fill(palette.sidebar_bg)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(0))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    egui::Frame::new()
                        .fill(palette.card_bg)
                        .inner_margin(Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let badge = if lang.is_empty() {
                                    "code"
                                } else {
                                    lang.as_str()
                                };
                                ui.label(
                                    RichText::new(badge)
                                        .monospace()
                                        .size(10.5)
                                        .color(palette.muted_fg),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Copy").clicked() {
                                        out.copy_text = Some(code.clone());
                                        out.notify_info = Some("Copied code block.".into());
                                    }
                                });
                            });
                        });
                    egui::Frame::new()
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ScrollArea::horizontal()
                                .id_salt(("oxide_md_code", idx))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(code)
                                            .monospace()
                                            .size(12.0)
                                            .color(palette.editor_fg),
                                    );
                                });
                        });
                });
            ui.add_space(10.0);
        }
        MarkdownBlock::Table { headers, rows } => {
            egui::Frame::new()
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::same(4))
                .show(ui, |ui| {
                    egui::Grid::new(("oxide_md_table", idx))
                        .striped(true)
                        .spacing(vec2(14.0, 6.0))
                        .show(ui, |ui| {
                            for h in headers {
                                ui.label(
                                    RichText::new(h).size(12.0).strong().color(Color32::WHITE),
                                );
                            }
                            ui.end_row();
                            for row in rows {
                                for cell in row {
                                    render_inline_rich_text(
                                        ui, cell, 12.0, file_path, palette, out,
                                    );
                                }
                                ui.end_row();
                            }
                        });
                });
            ui.add_space(10.0);
        }
        MarkdownBlock::TaskItem {
            line_idx,
            checked,
            text,
        } => {
            let mut val = *checked;
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                if ui.checkbox(&mut val, "").changed() {
                    out.toggle_task_line = Some(*line_idx);
                }
                render_inline_rich_text(ui, text, 13.0, file_path, palette, out);
            });
            ui.add_space(3.0);
        }
        MarkdownBlock::ListItem {
            bullet,
            indent,
            text,
        } => {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(10.0 + (*indent as f32) * 14.0);
                ui.label(
                    RichText::new(bullet)
                        .size(13.0)
                        .strong()
                        .color(palette.link_fg),
                );
                render_inline_rich_text(ui, text, 13.0, file_path, palette, out);
            });
            ui.add_space(3.0);
        }
        MarkdownBlock::Blockquote { alert, lines } => {
            let (bar_col, title) = match alert {
                Some(AlertKind::Note) => (Color32::from_rgb(0x37, 0x94, 0xFF), Some("NOTE")),
                Some(AlertKind::Tip) => (Color32::from_rgb(0x4E, 0xC9, 0xB0), Some("TIP")),
                Some(AlertKind::Important) => {
                    (Color32::from_rgb(0xB1, 0x80, 0xD7), Some("IMPORTANT"))
                }
                Some(AlertKind::Warning) => (Color32::from_rgb(0xCC, 0xA7, 0x00), Some("WARNING")),
                Some(AlertKind::Caution) => (Color32::from_rgb(0xF1, 0x4C, 0x4C), Some("CAUTION")),
                None => (palette.accent, None),
            };
            let resp = egui::Frame::new()
                .fill(palette.card_bg)
                .inner_margin(Margin {
                    left: 14,
                    right: 10,
                    top: 6,
                    bottom: 6,
                })
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if let Some(lbl) = title {
                        ui.label(RichText::new(lbl).size(11.0).strong().color(bar_col));
                        ui.add_space(2.0);
                    }
                    for l in lines {
                        render_inline_rich_text(ui, l, 12.5, file_path, palette, out);
                    }
                })
                .response;
            let bar =
                Rect::from_min_max(resp.rect.min, pos2(resp.rect.min.x + 3.5, resp.rect.max.y));
            ui.painter().rect_filled(bar, CornerRadius::ZERO, bar_col);
            ui.add_space(8.0);
        }
        MarkdownBlock::HorizontalRule => {
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
        }
    }
}

fn render_inline_rich_text(
    ui: &mut Ui,
    text: &str,
    size: f32,
    file_path: Option<&Path>,
    palette: &ResolvedUiPalette,
    out: &mut MarkdownPreviewOutcome,
) {
    let spans = parse_inline_spans(text);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        for span in spans {
            match span {
                InlineSpan::Plain(s) => {
                    ui.label(RichText::new(s).size(size).color(palette.editor_fg));
                }
                InlineSpan::Bold(s) => {
                    ui.label(RichText::new(s).size(size).strong().color(Color32::WHITE));
                }
                InlineSpan::Italic(s) => {
                    ui.label(
                        RichText::new(s)
                            .size(size)
                            .italics()
                            .color(palette.editor_fg),
                    );
                }
                InlineSpan::BoldItalic(s) => {
                    ui.label(
                        RichText::new(s)
                            .size(size)
                            .strong()
                            .italics()
                            .color(Color32::WHITE),
                    );
                }
                InlineSpan::Strike(s) => {
                    ui.label(
                        RichText::new(s)
                            .size(size)
                            .strikethrough()
                            .color(palette.muted_fg),
                    );
                }
                InlineSpan::Code(s) => {
                    egui::Frame::new()
                        .fill(palette.card_bg)
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(4, 1))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(s)
                                    .monospace()
                                    .size((size - 1.0).max(10.5))
                                    .color(Color32::from_rgb(0xCE, 0x91, 0x78)),
                            );
                        });
                }
                InlineSpan::Link { label, target } => {
                    let resp = ui
                        .selectable_label(
                            false,
                            RichText::new(&label)
                                .size(size)
                                .underline()
                                .color(palette.link_fg),
                        )
                        .on_hover_text(&target);
                    if resp.clicked() {
                        if let Some(local) = resolve_local_markdown_link(&target, file_path) {
                            out.open_local_file = Some(local);
                        } else {
                            out.copy_text = Some(target.clone());
                            out.notify_info = Some(format!("Copied link URL: {target}"));
                        }
                    }
                }
                InlineSpan::Image { alt, src } => {
                    egui::Frame::new()
                        .fill(palette.card_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "[Image: {}]",
                                    if alt.is_empty() { &src } else { &alt }
                                ))
                                .size(11.0)
                                .color(palette.muted_fg),
                            )
                            .on_hover_text(src);
                        });
                }
            }
        }
    });
}

fn resolve_local_markdown_link(target: &str, current_file: Option<&Path>) -> Option<PathBuf> {
    let clean = target.split('#').next().unwrap_or(target).trim();
    if clean.is_empty()
        || clean.starts_with("http://")
        || clean.starts_with("https://")
        || clean.starts_with("mailto:")
    {
        return None;
    }
    if let Some(stripped) = clean.strip_prefix("file:///") {
        let decoded = stripped.replace("%20", " ");
        let p = PathBuf::from(decoded);
        if p.exists() {
            return Some(p);
        }
    }
    if let Some(dir) = current_file.and_then(|p| p.parent()) {
        let joined = dir.join(clean.replace("%20", " "));
        if joined.exists() {
            return Some(joined);
        }
    }
    None
}

fn parse_heading(trimmed: &str) -> Option<(u8, String)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
        Some((hashes as u8, trimmed[hashes + 1..].trim().to_string()))
    } else {
        None
    }
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    if trimmed.len() < 3 {
        return false;
    }
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3
        && (compact.chars().all(|c| c == '-')
            || compact.chars().all(|c| c == '*')
            || compact.chars().all(|c| c == '_'))
}

fn is_table_separator(trimmed: &str) -> bool {
    trimmed.contains('|')
        && trimmed.contains('-')
        && trimmed
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_row(trimmed: &str) -> Vec<String> {
    trimmed
        .trim_matches('|')
        .split('|')
        .map(|s| s.trim().to_string())
        .collect()
}

fn parse_alert_marker(content: &str) -> Option<AlertKind> {
    match content.trim().to_ascii_uppercase().as_str() {
        "[!NOTE]" => Some(AlertKind::Note),
        "[!TIP]" => Some(AlertKind::Tip),
        "[!IMPORTANT]" => Some(AlertKind::Important),
        "[!WARNING]" => Some(AlertKind::Warning),
        "[!CAUTION]" => Some(AlertKind::Caution),
        _ => None,
    }
}

fn parse_task_item(trimmed: &str) -> Option<(bool, String)> {
    let rest = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))?;
    if let Some(body) = rest.strip_prefix("[ ] ") {
        Some((false, body.to_string()))
    } else {
        rest.strip_prefix("[x] ")
            .or_else(|| rest.strip_prefix("[X] "))
            .map(|body| (true, body.to_string()))
    }
}

fn parse_list_item(trimmed: &str) -> Option<(String, String)> {
    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
    {
        return Some(("• ".to_string(), rest.to_string()));
    }
    let digits_len = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len > 0 && trimmed[digits_len..].starts_with(". ") {
        let num = &trimmed[..digits_len];
        let rest = &trimmed[digits_len + 2..];
        return Some((format!("{num}. "), rest.to_string()));
    }
    None
}

fn is_jsx_component_start(trimmed: &str) -> bool {
    let mut chars = trimmed.chars();
    matches!(chars.next(), Some('<')) && chars.next().is_some_and(|c| c.is_ascii_uppercase())
}

fn parse_jsx_open_tag(trimmed: &str) -> Option<(String, String, bool, Option<String>)> {
    let after_lt = trimmed.strip_prefix('<')?;
    let tag_end = after_lt
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.')
        .unwrap_or(after_lt.len());
    let tag = after_lt[..tag_end].to_string();
    if tag.is_empty() {
        return None;
    }
    let rest = &after_lt[tag_end..];
    let gt_pos = rest.find('>')?;
    let raw_attrs = rest[..gt_pos].trim();
    let self_closing = raw_attrs.ends_with('/');
    let attrs = raw_attrs.trim_end_matches('/').trim().to_string();
    if self_closing {
        return Some((tag, attrs, true, None));
    }
    let after_gt = &rest[gt_pos + 1..];
    let close_tag = format!("</{tag}>");
    if let Some(close_idx) = after_gt.find(&close_tag) {
        return Some((
            tag,
            attrs,
            false,
            Some(after_gt[..close_idx].trim().to_string()),
        ));
    }
    Some((tag, attrs, false, None))
}

fn parse_bracket_paren(s: &str) -> Option<(String, String, usize)> {
    let after_open = s.strip_prefix('[')?;
    let close_br = after_open.find(']')?;
    let label = after_open[..close_br].to_string();
    let rest = &after_open[close_br + 1..];
    let after_paren = rest.strip_prefix('(')?;
    let close_paren = after_paren.find(')')?;
    let target = after_paren[..close_paren].to_string();
    let consumed = 1 + close_br + 1 + 1 + close_paren + 1;
    Some((label, target, consumed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_markdown_and_mdx_frontmatter_components_tables_alerts_and_tasks() {
        let mdx = r#"---
title: rCode Guide
author: Rust
---
import { Callout } from './components'

# Welcome to rCode

<Callout type="tip">
Fast **Rust** editor with `MDX` preview!
</Callout>

> [!NOTE]
> Native GPU rendering with zero Electron overhead.

| Feature | Engine |
| --- | --- |
| Search | SIMD Ripgrep |
| Preview | Native MDX |

- [ ] Build release
- [x] Verify tests

```rust
fn main() { println!("hello"); }
```
"#;
        let blocks = parse_markdown_mdx(mdx, true);
        assert!(matches!(blocks[0], MarkdownBlock::Frontmatter(ref kv) if kv.len() == 2));
        assert!(blocks
            .iter()
            .any(|b| matches!(b, MarkdownBlock::MdxStatement(s) if s.starts_with("import "))));
        assert!(blocks.iter().any(
            |b| matches!(b, MarkdownBlock::Heading { level: 1, text } if text == "Welcome to rCode")
        ));
        assert!(blocks.iter().any(|b| matches!(
            b,
            MarkdownBlock::MdxComponent { tag, attrs, body }
            if tag == "Callout" && attrs.contains("tip") && !body.is_empty()
        )));
        assert!(blocks.iter().any(|b| matches!(
            b,
            MarkdownBlock::Blockquote {
                alert: Some(AlertKind::Note),
                ..
            }
        )));
        assert!(blocks.iter().any(|b| matches!(
            b,
            MarkdownBlock::Table { headers, rows } if headers.len() == 2 && rows.len() == 2
        )));
        assert!(blocks.iter().any(|b| matches!(
            b,
            MarkdownBlock::CodeBlock { lang, .. } if lang == "rust"
        )));

        // Interactive task checkbox toggle mutates exact source line
        let task_line = blocks
            .iter()
            .find_map(|b| match b {
                MarkdownBlock::TaskItem {
                    line_idx,
                    checked: false,
                    ..
                } => Some(*line_idx),
                _ => None,
            })
            .expect("unchecked task");
        let toggled = toggle_markdown_task_checkbox(mdx, task_line);
        assert!(toggled.contains("- [x] Build release"));
    }

    #[test]
    fn parses_inline_markdown_spans_cleanly() {
        let spans = parse_inline_spans("Use **bold**, *italic*, `code`, and [rCode](README.md).");
        assert!(spans.contains(&InlineSpan::Bold("bold".into())));
        assert!(spans.contains(&InlineSpan::Italic("italic".into())));
        assert!(spans.contains(&InlineSpan::Code("code".into())));
        assert!(spans.contains(&InlineSpan::Link {
            label: "rCode".into(),
            target: "README.md".into(),
        }));
    }
}
