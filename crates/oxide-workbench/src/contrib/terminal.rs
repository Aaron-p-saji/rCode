//! Isolated Integrated Terminal (`ptyHost`) service backed by `portable-pty` + `vt100` (ADR-0011, T035).
//!
//! Spawns real OS shells (ConPTY PowerShell/cmd on Windows, POSIX `$SHELL` on macOS/Linux)
//! with a dedicated reader thread feeding an in-memory VT100/ANSI screen buffer so stdout floods
//! never block the Workbench UI thread.

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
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
        TerminalSnapshot {
            id,
            title: title.to_string(),
            rows,
            cols,
            cursor_row,
            cursor_col,
            alive,
            lines,
        }
    }
}

struct TerminalSession {
    id: u64,
    title: String,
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
        let mut cmd = CommandBuilder::new(&shell);
        if cwd.is_dir() {
            cmd.cwd(cwd);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| TerminalError::Pty(e.to_string()))?;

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
}
