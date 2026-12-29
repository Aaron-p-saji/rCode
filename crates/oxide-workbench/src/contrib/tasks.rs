//! Native `TaskService` mirroring `microsoft/vscode/src/vs/workbench/contrib/tasks/` (T054).
//!
//! Auto-detects Cargo/npm workspace tasks, tracks extension task providers (`vscode.tasks`),
//! and executes shell/process tasks natively while streaming output into [`OutputChannelStore`].

use crate::OutputChannelStore;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDefinition {
    pub id: String,
    pub name: String,
    pub source: String,
    pub task_type: String,
    pub command: String,
    pub cwd: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskExecutionStatus {
    Running,
    Succeeded(i32),
    Failed(i32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRunRecord {
    pub exec_id: u64,
    pub name: String,
    pub command: String,
    pub status: TaskExecutionStatus,
}

/// Manages workspace & extension task definitions and native asynchronous task execution.
pub struct TaskService {
    definitions: RwLock<Vec<TaskDefinition>>,
    providers: RwLock<HashMap<u32, String>>,
    runs: Arc<RwLock<HashMap<u64, TaskRunRecord>>>,
    next_exec_id: AtomicU64,
}

impl Default for TaskService {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskService {
    pub fn new() -> Self {
        Self {
            definitions: RwLock::new(Vec::new()),
            providers: RwLock::new(HashMap::new()),
            runs: Arc::new(RwLock::new(HashMap::new())),
            next_exec_id: AtomicU64::new(1),
        }
    }

    pub fn register_provider(&self, handle: u32, task_type: impl Into<String>) {
        if let Ok(mut map) = self.providers.write() {
            map.insert(handle, task_type.into());
        }
    }

    pub fn unregister_provider(&self, handle: u32) {
        if let Ok(mut map) = self.providers.write() {
            map.remove(&handle);
        }
    }

    pub fn register_task(&self, def: TaskDefinition) {
        if let Ok(mut list) = self.definitions.write() {
            list.retain(|d| d.id != def.id);
            list.push(def);
        }
    }

    pub fn list_tasks(&self) -> Vec<TaskDefinition> {
        self.definitions
            .read()
            .map(|l| l.clone())
            .unwrap_or_default()
    }

    pub fn list_runs(&self) -> Vec<TaskRunRecord> {
        let mut out: Vec<TaskRunRecord> = self
            .runs
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        out.sort_by_key(|r| r.exec_id);
        out
    }

    pub fn run_status(&self, exec_id: u64) -> Option<TaskExecutionStatus> {
        self.runs
            .read()
            .ok()
            .and_then(|m| m.get(&exec_id).map(|r| r.status.clone()))
    }

    /// Auto-detects standard Cargo and npm workspace tasks in `root`.
    pub fn detect_workspace_tasks(&self, root: &Path) {
        if root.join("Cargo.toml").is_file() {
            for (id, name, cmd) in [
                ("cargo:check", "cargo check", "cargo check --workspace"),
                ("cargo:test", "cargo test", "cargo test --workspace"),
                ("cargo:build", "cargo build", "cargo build --workspace"),
            ] {
                self.register_task(TaskDefinition {
                    id: id.into(),
                    name: name.into(),
                    source: "cargo".into(),
                    task_type: "cargo".into(),
                    command: cmd.into(),
                    cwd: Some(root.to_path_buf()),
                });
            }
        }
        let pkg_json = root.join("package.json");
        if let Ok(raw) = std::fs::read_to_string(&pkg_json) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(scripts) = val.get("scripts").and_then(|s| s.as_object()) {
                    for (script_name, _) in scripts {
                        self.register_task(TaskDefinition {
                            id: format!("npm:{script_name}"),
                            name: format!("npm run {script_name}"),
                            source: "npm".into(),
                            task_type: "npm".into(),
                            command: format!("npm run {script_name}"),
                            cwd: Some(root.to_path_buf()),
                        });
                    }
                }
            }
        }
    }

    /// Executes a shell task asynchronously, streaming combined output into `OutputChannelStore`.
    pub fn execute_shell_task(
        &self,
        name: impl Into<String>,
        command: impl Into<String>,
        cwd: Option<PathBuf>,
        output_channels: Arc<RwLock<OutputChannelStore>>,
    ) -> u64 {
        let exec_id = self.next_exec_id.fetch_add(1, Ordering::Relaxed);
        let name = name.into();
        let command = command.into();
        let channel = format!("Task: {name}");

        if let Ok(mut runs) = self.runs.write() {
            runs.insert(
                exec_id,
                TaskRunRecord {
                    exec_id,
                    name: name.clone(),
                    command: command.clone(),
                    status: TaskExecutionStatus::Running,
                },
            );
        }
        if let Ok(mut out) = output_channels.write() {
            out.register(&channel);
            out.append(&channel, &format!("$ {command}\n"));
        }

        let runs_bg = Arc::clone(&self.runs);
        tokio::spawn(async move {
            let mut cmd = if cfg!(windows) {
                let mut c = Command::new("cmd");
                c.args(["/C", &command]);
                c
            } else {
                let mut c = Command::new("sh");
                c.args(["-c", &command]);
                c
            };
            if let Some(dir) = cwd {
                cmd.current_dir(dir);
            }
            cmd.stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);

            let status = match cmd.spawn() {
                Ok(mut child) => {
                    if let Some(stdout) = child.stdout.take() {
                        let out_c = Arc::clone(&output_channels);
                        let ch_c = channel.clone();
                        tokio::spawn(async move {
                            let mut reader = BufReader::new(stdout);
                            let mut line = String::new();
                            while let Ok(n) = reader.read_line(&mut line).await {
                                if n == 0 {
                                    break;
                                }
                                if let Ok(mut o) = out_c.write() {
                                    o.append(&ch_c, &line);
                                }
                                line.clear();
                            }
                        });
                    }
                    if let Some(stderr) = child.stderr.take() {
                        let out_c = Arc::clone(&output_channels);
                        let ch_c = channel.clone();
                        tokio::spawn(async move {
                            let mut reader = BufReader::new(stderr);
                            let mut line = String::new();
                            while let Ok(n) = reader.read_line(&mut line).await {
                                if n == 0 {
                                    break;
                                }
                                if let Ok(mut o) = out_c.write() {
                                    o.append(&ch_c, &line);
                                }
                                line.clear();
                            }
                        });
                    }
                    match child.wait().await {
                        Ok(exit) => {
                            let code = exit.code().unwrap_or(-1);
                            if exit.success() {
                                TaskExecutionStatus::Succeeded(code)
                            } else {
                                TaskExecutionStatus::Failed(code)
                            }
                        }
                        Err(_) => TaskExecutionStatus::Failed(-1),
                    }
                }
                Err(err) => {
                    if let Ok(mut o) = output_channels.write() {
                        o.append(&channel, &format!("Failed to launch task: {err}\n"));
                    }
                    TaskExecutionStatus::Failed(-1)
                }
            };

            if let Ok(mut runs) = runs_bg.write() {
                if let Some(rec) = runs.get_mut(&exec_id) {
                    rec.status = status;
                }
            }
        });

        exec_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn executes_native_shell_task_and_streams_into_output_channel() {
        let tasks = TaskService::new();
        let output = Arc::new(RwLock::new(OutputChannelStore::default()));
        let exec_id = tasks.execute_shell_task(
            "Echo Smoke",
            "echo oxide-task-ok",
            None,
            Arc::clone(&output),
        );

        for _ in 0..40 {
            if matches!(
                tasks.run_status(exec_id),
                Some(TaskExecutionStatus::Succeeded(_)) | Some(TaskExecutionStatus::Failed(_))
            ) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }

        assert_eq!(
            tasks.run_status(exec_id),
            Some(TaskExecutionStatus::Succeeded(0))
        );
        // Allow stdout pipe reader task a short moment to flush.
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        assert!(output
            .read()
            .expect("out")
            .content("Task: Echo Smoke")
            .contains("oxide-task-ok"));
    }
}
