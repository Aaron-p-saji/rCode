//! Workbench Toast Notification Center mirroring `vs/workbench/services/notification` (T032).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationSeverity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationItem {
    pub id: u64,
    pub severity: NotificationSeverity,
    pub message: String,
    pub source: Option<String>,
    pub dismissed: bool,
}

/// Manages active user-facing toast notifications.
#[derive(Debug, Default, Clone)]
pub struct NotificationCenter {
    next_id: u64,
    items: Vec<NotificationItem>,
}

impl NotificationCenter {
    pub fn notify(
        &mut self,
        severity: NotificationSeverity,
        message: impl Into<String>,
        source: Option<String>,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(NotificationItem {
            id,
            severity,
            message: message.into(),
            source,
            dismissed: false,
        });
        id
    }

    pub fn info(&mut self, message: impl Into<String>) -> u64 {
        self.notify(NotificationSeverity::Info, message, None)
    }

    pub fn warn(&mut self, message: impl Into<String>) -> u64 {
        self.notify(NotificationSeverity::Warning, message, None)
    }

    pub fn error(&mut self, message: impl Into<String>) -> u64 {
        self.notify(NotificationSeverity::Error, message, None)
    }

    pub fn dismiss(&mut self, id: u64) {
        if let Some(item) = self.items.iter_mut().find(|n| n.id == id) {
            item.dismissed = true;
        }
    }

    pub fn dismiss_all(&mut self) {
        for item in &mut self.items {
            item.dismissed = true;
        }
    }

    pub fn active(&self) -> Vec<&NotificationItem> {
        self.items.iter().filter(|n| !n.dismissed).collect()
    }
}
