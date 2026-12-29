//! Command registry mirroring `vs/platform/commands/common/commands.ts`.

use oxide_base::Disposable;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use thiserror::Error;

/// Function signature for registered workbench & extension commands.
pub type CommandHandler = Arc<dyn Fn(&[Value]) -> Result<Value, CommandError> + Send + Sync>;

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("command not found: {0}")]
    NotFound(String),
    #[error("command execution failed: {0}")]
    ExecutionFailed(String),
}

/// Central command table invoked by keybindings, menus, Command Palette, and `vscode.commands.executeCommand`.
#[derive(Default)]
pub struct CommandRegistry {
    commands: Arc<RwLock<HashMap<String, CommandHandler>>>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a command handler and returns a [`Disposable`] that unregisters it on drop.
    pub fn register(
        &self,
        id: impl Into<String>,
        handler: impl Fn(&[Value]) -> Result<Value, CommandError> + Send + Sync + 'static,
    ) -> Disposable {
        let id = id.into();
        if let Ok(mut map) = self.commands.write() {
            map.insert(id.clone(), Arc::new(handler));
        }

        let weak = Arc::downgrade(&self.commands);
        Disposable::new(move || {
            if let Some(table) = weak.upgrade() {
                if let Ok(mut map) = table.write() {
                    map.remove(&id);
                }
            }
        })
    }

    /// Executes a command by ID with JSON arguments.
    pub fn execute(&self, id: &str, args: &[Value]) -> Result<Value, CommandError> {
        let handler = {
            let map = self
                .commands
                .read()
                .map_err(|_| CommandError::ExecutionFailed("command registry lock poisoned".into()))?;
            map.get(id).cloned()
        };

        let Some(handler) = handler else {
            return Err(CommandError::NotFound(id.to_string()));
        };
        handler(args)
    }

    /// Lists all currently registered command IDs (sorted).
    pub fn list_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .commands
            .read()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        ids.sort();
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn register_execute_and_dispose_command() {
        let reg = CommandRegistry::new();
        let handle = reg.register("oxide.echo", |args| {
            Ok(args.first().cloned().unwrap_or(Value::Null))
        });

        let out = reg.execute("oxide.echo", &[json!("hello")]).expect("ok");
        assert_eq!(out, json!("hello"));

        drop(handle);
        assert!(matches!(
            reg.execute("oxide.echo", &[]),
            Err(CommandError::NotFound(_))
        ));
    }
}
