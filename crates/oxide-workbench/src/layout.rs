//! Framework-agnostic Workbench Layout state (Activity Bar, Sidebars, Editor Groups, Panel, Status Bar).

use oxide_base::Uri;
use serde::{Deserialize, Serialize};

/// Built-in Activity Bar views mirroring VS Code's default sidebar icons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActivityView {
    Explorer,
    Search,
    SourceControl,
    RunAndDebug,
    Extensions,
    Custom(String),
}

/// Bottom Panel tabs mirroring VS Code's panel container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PanelTab {
    Problems,
    Output,
    DebugConsole,
    Terminal,
    Custom(String),
}

/// Open editor tab inside an [`EditorGroup`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorTab {
    pub uri: Uri,
    pub label: String,
    pub is_dirty: bool,
    pub is_pinned: bool,
}

/// Split editor group holding tabs and an active tab index.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EditorGroup {
    pub id: usize,
    pub tabs: Vec<EditorTab>,
    pub active_tab: Option<usize>,
}

/// Complete serializable Workbench UI layout state (rendered by GPUI in Phase 2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkbenchLayout {
    pub active_activity: ActivityView,
    pub primary_sidebar_visible: bool,
    pub secondary_sidebar_visible: bool,
    pub panel_visible: bool,
    pub active_panel: PanelTab,
    pub status_bar_visible: bool,
    pub editor_groups: Vec<EditorGroup>,
    pub active_group_id: usize,
}

impl Default for WorkbenchLayout {
    fn default() -> Self {
        Self {
            active_activity: ActivityView::Explorer,
            primary_sidebar_visible: true,
            secondary_sidebar_visible: false,
            panel_visible: false,
            active_panel: PanelTab::Terminal,
            status_bar_visible: true,
            editor_groups: vec![EditorGroup {
                id: 0,
                tabs: Vec::new(),
                active_tab: None,
            }],
            active_group_id: 0,
        }
    }
}

impl WorkbenchLayout {
    /// Opens or focuses a document URI inside the active [`EditorGroup`].
    pub fn open_tab(&mut self, uri: Uri, label: impl Into<String>) {
        if let Some(group) = self
            .editor_groups
            .iter_mut()
            .find(|g| g.id == self.active_group_id)
        {
            if let Some(existing_idx) = group.tabs.iter().position(|t| t.uri == uri) {
                group.active_tab = Some(existing_idx);
                return;
            }
            group.tabs.push(EditorTab {
                uri,
                label: label.into(),
                is_dirty: false,
                is_pinned: false,
            });
            group.active_tab = Some(group.tabs.len() - 1);
        }
    }
}
