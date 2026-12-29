//! Isolated debounced workspace `FileWatcherService` mirroring VS Code `fileWatcher` (ADR-0011, T033).
//!
//! Coalesces OS filesystem event storms (e.g. `cargo clean` / `npm install`) in a dedicated
//! background thread with configurable debounce window and directory ignore rules.

use notify::{Config, Event as NotifyEvent, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use oxide_base::{Emitter, Event, Uri};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};
use thiserror::Error;

/// Default directory names excluded from recursive workspace watching to prevent storm floods.
pub const DEFAULT_WATCH_EXCLUDES: &[&str] = &[".git", "target", "node_modules", ".oxide-store"];

#[derive(Debug, Error)]
pub enum WatcherError {
    #[error("OS file watcher error: {0}")]
    Notify(#[from] notify::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WatchEventKind {
    Created,
    Modified,
    Deleted,
}

/// Coalesced, URI-normalized file change notification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchEvent {
    pub uri: Uri,
    pub path: PathBuf,
    pub kind: WatchEventKind,
}

/// Configuration for [`FileWatcherService`].
#[derive(Debug, Clone)]
pub struct WatcherConfig {
    pub debounce: Duration,
    pub excluded_dir_names: Vec<String>,
}

impl Default for WatcherConfig {
    fn default() -> Self {
        Self {
            debounce: Duration::from_millis(75),
            excluded_dir_names: DEFAULT_WATCH_EXCLUDES
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        }
    }
}

/// Background workspace file watcher with automatic debouncing and graceful Drop shutdown.
pub struct FileWatcherService {
    root: PathBuf,
    _watcher: RecommendedWatcher,
    shutdown: Arc<AtomicBool>,
    emitter: Arc<Emitter<Vec<WatchEvent>>>,
}

impl FileWatcherService {
    /// Starts watching `root` recursively on a dedicated background coalescer thread.
    pub fn watch_workspace(root: &Path, config: WatcherConfig) -> Result<Self, WatcherError> {
        let (tx, rx) = mpsc::channel::<NotifyEvent>();
        let mut watcher = RecommendedWatcher::new(
            move |res: notify::Result<NotifyEvent>| {
                if let Ok(event) = res {
                    let _ = tx.send(event);
                }
            },
            Config::default(),
        )?;
        watcher.watch(root, RecursiveMode::Recursive)?;

        let emitter = Arc::new(Emitter::<Vec<WatchEvent>>::new());
        let shutdown = Arc::new(AtomicBool::new(false));
        let emitter_bg = Arc::clone(&emitter);
        let shutdown_bg = Arc::clone(&shutdown);
        let debounce = config.debounce;
        let excludes = config.excluded_dir_names;

        thread::Builder::new()
            .name("oxide-file-watcher".into())
            .spawn(move || {
                run_coalescer_loop(rx, debounce, &excludes, &shutdown_bg, &emitter_bg);
            })
            .ok();

        Ok(Self {
            root: root.to_path_buf(),
            _watcher: watcher,
            shutdown,
            emitter,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Subscribes to coalesced batches of [`WatchEvent`]s.
    pub fn on_did_change(&self) -> Event<Vec<WatchEvent>> {
        self.emitter.event()
    }
}

impl Drop for FileWatcherService {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }
}

fn run_coalescer_loop(
    rx: mpsc::Receiver<NotifyEvent>,
    debounce: Duration,
    excludes: &[String],
    shutdown: &AtomicBool,
    emitter: &Emitter<Vec<WatchEvent>>,
) {
    let mut pending: HashMap<PathBuf, WatchEventKind> = HashMap::new();
    let mut last_event_at: Option<Instant> = None;
    let poll_step = Duration::from_millis(25);

    while !shutdown.load(Ordering::Relaxed) {
        match rx.recv_timeout(poll_step) {
            Ok(ev) => {
                if let Some(kind) = map_event_kind(&ev.kind) {
                    for path in ev.paths {
                        if !is_excluded_path(&path, excludes) {
                            coalesce_entry(&mut pending, path, kind);
                            last_event_at = Some(Instant::now());
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if let Some(ts) = last_event_at {
            if ts.elapsed() >= debounce && !pending.is_empty() {
                let mut batch: Vec<WatchEvent> = pending
                    .drain()
                    .map(|(path, kind)| WatchEvent {
                        uri: Uri::file(&path),
                        path,
                        kind,
                    })
                    .collect();
                batch.sort_by(|a, b| a.path.cmp(&b.path));
                emitter.fire(&batch);
                last_event_at = None;
            }
        }
    }
}

fn coalesce_entry(
    pending: &mut HashMap<PathBuf, WatchEventKind>,
    path: PathBuf,
    next: WatchEventKind,
) {
    match (pending.get(&path).copied(), next) {
        (Some(WatchEventKind::Created), WatchEventKind::Modified) => {
            // Keep Created when a newly created file is immediately written.
        }
        (Some(WatchEventKind::Created), WatchEventKind::Deleted) => {
            // Ephemeral temp file created and removed inside the same debounce window.
            pending.remove(&path);
        }
        _ => {
            pending.insert(path, next);
        }
    }
}

fn map_event_kind(kind: &EventKind) -> Option<WatchEventKind> {
    match kind {
        EventKind::Create(_) => Some(WatchEventKind::Created),
        EventKind::Modify(_) => Some(WatchEventKind::Modified),
        EventKind::Remove(_) => Some(WatchEventKind::Deleted),
        _ => None,
    }
}

fn is_excluded_path(path: &Path, excludes: &[String]) -> bool {
    path.components().any(|c| {
        let name = c.as_os_str().to_string_lossy();
        excludes.iter().any(|ex| ex == name.as_ref())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_ephemeral_create_then_delete_and_excludes_target_dirs() {
        let mut map = HashMap::new();
        let tmp = PathBuf::from("/workspace/tmp.txt");
        coalesce_entry(&mut map, tmp.clone(), WatchEventKind::Created);
        coalesce_entry(&mut map, tmp.clone(), WatchEventKind::Modified);
        assert_eq!(map.get(&tmp), Some(&WatchEventKind::Created));
        coalesce_entry(&mut map, tmp.clone(), WatchEventKind::Deleted);
        assert!(!map.contains_key(&tmp));

        let excludes = vec!["target".into(), ".git".into()];
        assert!(is_excluded_path(
            Path::new("/repo/target/debug/oxide.exe"),
            &excludes
        ));
        assert!(!is_excluded_path(
            Path::new("/repo/src/main.rs"),
            &excludes
        ));
    }
}
