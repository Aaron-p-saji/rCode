//! Isolated Integrated Terminal (`ptyHost`) service backed by `portable-pty` + `vt100` (ADR-0011, T035).
//!
//! Spawns real OS shells (ConPTY PowerShell/cmd on Windows, POSIX `$SHELL` on macOS/Linux)
//! with a dedicated reader thread feeding an in-memory VT100/ANSI screen buffer so stdout floods
//! never block the Workbench UI thread.

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use thiserror::Error;

const DEFAULT_SCROLLBACK_LINES: usize = 2_000;
const READ_CHUNK_BYTES: usize = 4_096;

#[derive(Debug, Error)]
pub enum TerminalError {
    #[error("failed to create PTY session: {0}")]
    Pty(String),
    #[error("terminal session not found: {0}")]
    NotFound(u64),
    #[error("terminal I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// ANSI / RGB terminal foreground color emitted by the VT100 emulator.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalColor {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

/// Contiguous run of terminal cells sharing identical ANSI styling on a single row.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalCellSpan {
    pub text: String,
    pub fg: TerminalColor,
    pub bold: bool,
}

/// Immutable snapshot of a terminal screen ready for GPU rendering.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSnapshot {
    pub id: u64,
    pub title: String,
    pub rows: u16,
    pub cols: u16,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub alive: bool,
    pub lines: Vec<String>,
    #[serde(default)]
    pub styled_lines: Vec<Vec<TerminalCellSpan>>,
}

/// Detailed OS process metadata for a live PTY session, powering VS Code's Terminal Tabs
/// hover card (`microsoft/vscode/src/vs/workbench/contrib/terminal/browser/terminalTooltip.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalProcessInfo {
    pub id: u64,
    pub title: String,
    pub pid: Option<u32>,
    pub executable: String,
    pub command_line: String,
    pub cwd: PathBuf,
    pub alive: bool,
    pub rows: u16,
    pub cols: u16,
    pub shell_integration: String,
}

impl TerminalProcessInfo {
    /// Formats the command line following VS Code's `getShellProcessTooltip` rule:
    /// shortens long executable paths to `...\<basename>` unless `show_detailed` is enabled.
    pub fn format_command_line(&self, show_detailed: bool) -> String {
        if show_detailed || self.executable.len() <= 32 {
            return self.command_line.clone();
        }
        let path = Path::new(&self.executable);
        let Some(base) = path.file_name().and_then(|n| n.to_str()) else {
            return self.command_line.clone();
        };
        let sep = if self.executable.contains('\\') {
            '\\'
        } else {
            '/'
        };
        let rest = self
            .command_line
            .strip_prefix(&self.executable)
            .unwrap_or("");
        format!("...{sep}{base}{rest}")
    }
}

/// Resolves a shell name like `powershell.exe` into its full executable path when available on PATH.
pub fn resolve_shell_executable_path(shell: &str) -> String {
    let candidate = Path::new(shell);
    if candidate.is_absolute() && candidate.exists() {
        return candidate.to_string_lossy().into_owned();
    }
    if cfg!(windows)
        && (shell.eq_ignore_ascii_case("powershell.exe")
            || shell.eq_ignore_ascii_case("powershell"))
    {
        if let Ok(sysroot) = std::env::var("SystemRoot") {
            let ps = PathBuf::from(sysroot)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe");
            if ps.is_file() {
                return ps.to_string_lossy().into_owned();
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let full = dir.join(shell);
            if full.is_file() {
                return full.to_string_lossy().into_owned();
            }
        }
    }
    shell.to_string()
}

/// Returns the default interactive shell executable for the current OS.
pub fn default_shell_program() -> String {
    if cfg!(windows) {
        std::env::var("COMSPEC")
            .ok()
            .filter(|s| !s.is_empty())
            .map(|_| "powershell.exe".to_string())
            .unwrap_or_else(|| "powershell.exe".to_string())
    } else {
        std::env::var("SHELL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/bin/sh".to_string())
    }
}

/// Pure VT100 terminal screen buffer usable standalone for tests and headless emulation.
pub struct TerminalScreenBuffer {
    parser: vt100::Parser,
}

impl TerminalScreenBuffer {
    pub fn new(rows: u16, cols: u16) -> Self {
        Self {
            parser: vt100::Parser::new(rows.max(1), cols.max(1), DEFAULT_SCROLLBACK_LINES),
        }
    }

    pub fn process_bytes(&mut self, bytes: &[u8]) {
        self.parser.process(bytes);
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        self.parser.set_size(rows.max(1), cols.max(1));
    }

    pub fn snapshot(&self, id: u64, title: &str, alive: bool) -> TerminalSnapshot {
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let (cursor_row, cursor_col) = screen.cursor_position();
        let lines: Vec<String> = screen.rows(0, cols).collect();
        let mut styled_lines = Vec::with_capacity(rows as usize);
        for r in 0..rows {
            let mut spans: Vec<TerminalCellSpan> = Vec::new();
            let mut cur_fg = TerminalColor::Default;
            let mut cur_bold = false;
            let mut cur_text = String::new();
            for c in 0..cols {
                let (ch, fg, bold) = if let Some(cell) = screen.cell(r, c) {
                    if cell.is_wide_continuation() {
                        continue;
                    }
                    let txt = cell.contents();
                    let ch = if txt.is_empty() { " ".to_string() } else { txt };
                    let fg = match cell.fgcolor() {
                        vt100::Color::Default => TerminalColor::Default,
                        vt100::Color::Idx(idx) => TerminalColor::Indexed(idx),
                        vt100::Color::Rgb(rr, gg, bb) => TerminalColor::Rgb(rr, gg, bb),
                    };
                    (ch, fg, cell.bold())
                } else {
                    (" ".to_string(), TerminalColor::Default, false)
                };
                if !cur_text.is_empty() && (fg != cur_fg || bold != cur_bold) {
                    spans.push(TerminalCellSpan {
                        text: std::mem::take(&mut cur_text),
                        fg: cur_fg,
                        bold: cur_bold,
                    });
                }
                cur_fg = fg;
                cur_bold = bold;
                cur_text.push_str(&ch);
            }
            if !cur_text.is_empty() {
                spans.push(TerminalCellSpan {
                    text: cur_text,
                    fg: cur_fg,
                    bold: cur_bold,
                });
            }
            // Trim trailing spaces from the final default-colored span cleanly
            while let Some(last) = spans.last_mut() {
                let trimmed = last.text.trim_end_matches(' ');
                if trimmed.is_empty() {
                    spans.pop();
                } else {
                    if trimmed.len() != last.text.len() {
                        last.text.truncate(trimmed.len());
                    }
                    break;
                }
            }
            styled_lines.push(spans);
        }
        TerminalSnapshot {
            id,
            title: title.to_string(),
            rows,
            cols,
            cursor_row,
            cursor_col,
            alive,
            lines,
            styled_lines,
        }
    }
}

struct TerminalSession {
    id: u64,
    title: String,
    pid: Option<u32>,
    executable: String,
    command_line: String,
    cwd: PathBuf,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    buffer: Arc<Mutex<TerminalScreenBuffer>>,
    alive: Arc<AtomicBool>,
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}

/// Manages multiple isolated OS PTY sessions (`ptyHost`).
#[derive(Default)]
pub struct PtyHostService {
    next_id: AtomicU64,
    sessions: RwLock<HashMap<u64, Arc<TerminalSession>>>,
}

impl PtyHostService {
    pub fn new() -> Self {
        Self::default()
    }

    /// Spawns a new interactive OS shell PTY inside `cwd`.
    pub fn spawn_terminal(
        &self,
        title: impl Into<String>,
        shell_override: Option<&str>,
        cwd: &Path,
        rows: u16,
        cols: u16,
    ) -> Result<u64, TerminalError> {
        let pty_system = native_pty_system();
        let size = PtySize {
            rows: rows.max(4),
            cols: cols.max(20),
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = pty_system
            .openpty(size)
            .map_err(|e| TerminalError::Pty(e.to_string()))?;

        let shell = shell_override
            .map(str::to_string)
            .unwrap_or_else(default_shell_program);
        let resolved_executable = resolve_shell_executable_path(&shell);
        let command_line = resolved_executable.clone();
        let mut cmd = CommandBuilder::new(&shell);
        if cwd.is_dir() {
            cmd.cwd(cwd);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| TerminalError::Pty(e.to_string()))?;
        let pid = child.process_id();

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| TerminalError::Pty(e.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| TerminalError::Pty(e.to_string()))?;

        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let buffer = Arc::new(Mutex::new(TerminalScreenBuffer::new(size.rows, size.cols)));
        let alive = Arc::new(AtomicBool::new(true));

        let buf_bg = Arc::clone(&buffer);
        let alive_bg = Arc::clone(&alive);
        thread::Builder::new()
            .name(format!("oxide-pty-reader-{id}"))
            .spawn(move || {
                let mut chunk = [0u8; READ_CHUNK_BYTES];
                loop {
                    match reader.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => {
                            if let Ok(mut screen) = buf_bg.lock() {
                                screen.process_bytes(&chunk[..n]);
                            }
                        }
                        Err(_) => break,
                    }
                }
                alive_bg.store(false, Ordering::Relaxed);
            })
            .ok();

        let session = Arc::new(TerminalSession {
            id,
            title: title.into(),
            pid,
            executable: resolved_executable,
            command_line,
            cwd: cwd.to_path_buf(),
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            child: Mutex::new(child),
            buffer,
            alive,
        });

        if let Ok(mut map) = self.sessions.write() {
            map.insert(id, session);
        }
        Ok(id)
    }

    /// Sends raw UTF-8/key bytes into the specified PTY session.
    pub fn write_input(&self, id: u64, data: &[u8]) -> Result<(), TerminalError> {
        let session = self.get_session(id)?;
        let mut writer = session
            .writer
            .lock()
            .map_err(|_| TerminalError::Pty("terminal writer lock poisoned".into()))?;
        writer.write_all(data)?;
        writer.flush()?;
        Ok(())
    }

    /// Resizes both the OS PTY and the VT100 emulator grid.
    pub fn resize(&self, id: u64, rows: u16, cols: u16) -> Result<(), TerminalError> {
        let session = self.get_session(id)?;
        let rows = rows.max(4);
        let cols = cols.max(20);
        if let Ok(master) = session.master.lock() {
            let _ = master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
        if let Ok(mut screen) = session.buffer.lock() {
            screen.resize(rows, cols);
        }
        Ok(())
    }

    /// Returns a lock-free owned [`TerminalSnapshot`] for GPU rendering.
    pub fn snapshot(&self, id: u64) -> Result<TerminalSnapshot, TerminalError> {
        let session = self.get_session(id)?;
        let alive = session.alive.load(Ordering::Relaxed);
        let screen = session
            .buffer
            .lock()
            .map_err(|_| TerminalError::Pty("terminal buffer lock poisoned".into()))?;
        Ok(screen.snapshot(session.id, &session.title, alive))
    }

    /// Returns rich process metadata (PID, executable, command line, cwd, shell integration)
    /// for VS Code's Terminal Tabs hover tooltip.
    pub fn process_info(&self, id: u64) -> Option<TerminalProcessInfo> {
        let session = self.get_session(id).ok()?;
        let alive = session.alive.load(Ordering::Relaxed);
        let (rows, cols) = session
            .buffer
            .lock()
            .ok()
            .map(|b| b.parser.screen().size())
            .unwrap_or((16, 110));
        Some(TerminalProcessInfo {
            id: session.id,
            title: session.title.clone(),
            pid: session.pid,
            executable: session.executable.clone(),
            command_line: session.command_line.clone(),
            cwd: session.cwd.clone(),
            alive,
            rows,
            cols,
            shell_integration: "Rich".to_string(),
        })
    }

    pub fn list_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self
            .sessions
            .read()
            .map(|m| m.keys().copied().collect())
            .unwrap_or_default();
        ids.sort();
        ids
    }

    pub fn close_terminal(&self, id: u64) -> bool {
        self.sessions
            .write()
            .map(|mut m| m.remove(&id).is_some())
            .unwrap_or(false)
    }

    fn get_session(&self, id: u64) -> Result<Arc<TerminalSession>, TerminalError> {
        self.sessions
            .read()
            .ok()
            .and_then(|m| m.get(&id).cloned())
            .ok_or(TerminalError::NotFound(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vt100_screen_buffer_parses_ansi_sequences_and_tracks_cursor() {
        let mut screen = TerminalScreenBuffer::new(10, 40);
        screen.process_bytes(b"\x1b[32mOxideCode\x1b[0m Terminal\r\nready> ");
        let snap = screen.snapshot(1, "PowerShell", true);
        assert_eq!(snap.rows, 10);
        assert_eq!(snap.cols, 40);
        assert_eq!(snap.lines[0].trim_end(), "OxideCode Terminal");
        assert_eq!(snap.lines[1].trim_end(), "ready>");
        assert_eq!(snap.cursor_row, 1);
        assert_eq!(snap.cursor_col, 7);
    }

    #[test]
    fn terminal_process_info_formats_short_and_detailed_command_line() {
        let info = TerminalProcessInfo {
            id: 1,
            title: "powershell".into(),
            pid: Some(5436),
            executable: r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".into(),
            command_line: r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile"
                .into(),
            cwd: PathBuf::from(r"D:\Other Proj\rust-vscode"),
            alive: true,
            rows: 24,
            cols: 120,
            shell_integration: "Rich".into(),
        };
        assert_eq!(
            info.format_command_line(false),
            r"...\powershell.exe -NoProfile"
        );
        assert_eq!(
            info.format_command_line(true),
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile"
        );
    }
}
