//! Persistent VS Code `ViewDescriptorService` & `CompositeDragAndDrop` Layout Store (`T137`).
//!
//! Modeled directly on:
//! - `microsoft/vscode/src/vs/workbench/services/views/browser/viewDescriptorService.ts`
//! - `microsoft/vscode/src/vs/workbench/browser/parts/compositeBar.ts`
//!
//! Lets users reorder any built-in or installed `.rvx` extension Activity Bar icon via drag-and-drop
//! AND drag/move any built-in or extension view container freely across all three Workbench dock
//! regions (`Primary Side Bar`, `Secondary Side Bar`, `Bottom Panel`), persisted to
//! `%APPDATA%/OxideCode/User/views.json`.

use egui::Pos2;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

/// Built-in Workbench container IDs matching VS Code's core Activity Bar composites.
pub const BUILTIN_CONTAINER_IDS: &[&str] = &[
    "explorer",
    "search",
    "scm",
    "debug",
    "extensions",
    "gitgraph",
];

/// Exact 3 Workbench dock locations from VS Code `ViewContainerLocation` (`views.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ViewContainerLocation {
    /// Primary Side Bar (left by default, or right when flipped)
    #[default]
    Sidebar,
    /// Secondary Side Bar (`AuxiliaryBarPart`, opposite the Primary Side Bar)
    AuxiliaryBar,
    /// Bottom Panel (alongside Problems, Output, Debug Console, Terminal, Ports)
    Panel,
}

impl ViewContainerLocation {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sidebar => "Primary Side Bar",
            Self::AuxiliaryBar => "Secondary Side Bar",
            Self::Panel => "Bottom Panel",
        }
    }
}

/// Active pointer drag gesture moving or reordering a view container across the workspace.
#[derive(Debug, Clone)]
pub struct ActiveViewDrag {
    pub container_id: String,
    pub title: String,
    pub source_location: ViewContainerLocation,
    pub start_pos: Pos2,
    pub active: bool,
}

/// On-disk JSON payload persisted to `%APPDATA%/OxideCode/User/views.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedViewLayout {
    #[serde(default)]
    pub view_container_locations: HashMap<String, ViewContainerLocation>,
    #[serde(default)]
    pub sidebar_order: Vec<String>,
    #[serde(default)]
    pub auxiliary_order: Vec<String>,
    #[serde(default)]
    pub panel_order: Vec<String>,
}

/// Live workspace view layout & drag-and-drop placement controller.
#[derive(Debug, Clone)]
pub struct ViewLayoutStore {
    pub path: PathBuf,
    pub state: PersistedViewLayout,
}

impl ViewLayoutStore {
    pub fn load() -> Self {
        Self::load_from_path(default_views_layout_path())
    }

    pub fn load_from_path(path: PathBuf) -> Self {
        let state = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<PersistedViewLayout>(&raw).ok())
            .unwrap_or_default();
        Self { path, state }
    }

    pub fn save(&self) {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.state) {
            let _ = fs::write(&self.path, json);
        }
    }

    /// Returns the current dock location of any built-in or extension container ID.
    pub fn location_of(&self, id: &str) -> ViewContainerLocation {
        self.state
            .view_container_locations
            .get(id)
            .copied()
            .unwrap_or(ViewContainerLocation::Sidebar)
    }

    fn order_vec(&self, loc: ViewContainerLocation) -> &Vec<String> {
        match loc {
            ViewContainerLocation::Sidebar => &self.state.sidebar_order,
            ViewContainerLocation::AuxiliaryBar => &self.state.auxiliary_order,
            ViewContainerLocation::Panel => &self.state.panel_order,
        }
    }

    fn order_vec_mut(&mut self, loc: ViewContainerLocation) -> &mut Vec<String> {
        match loc {
            ViewContainerLocation::Sidebar => &mut self.state.sidebar_order,
            ViewContainerLocation::AuxiliaryBar => &mut self.state.auxiliary_order,
            ViewContainerLocation::Panel => &mut self.state.panel_order,
        }
    }

    /// Returns all currently installed container IDs belonging to `location`, in exact user order.
    pub fn ordered_ids_for(
        &self,
        location: ViewContainerLocation,
        all_available: &[String],
    ) -> Vec<String> {
        let belonging: Vec<&String> = all_available
            .iter()
            .filter(|id| self.location_of(id) == location)
            .collect();
        let saved = self.order_vec(location);
        let mut out = Vec::with_capacity(belonging.len());
        for s in saved {
            if belonging.contains(&s) && !out.contains(s) {
                out.push(s.clone());
            }
        }
        for b in belonging {
            if !out.contains(b) {
                out.push(b.clone());
            }
        }
        out
    }

    /// Reorders `dragged_id` relative to `target_id` within `location` (exact `CompositeBar` DnD).
    pub fn reorder_within(
        &mut self,
        location: ViewContainerLocation,
        dragged_id: &str,
        target_id: &str,
        insert_after: bool,
        all_available: &[String],
    ) {
        if dragged_id == target_id {
            return;
        }
        // Ensure dragged_id belongs to this location first
        if self.location_of(dragged_id) != location {
            self.move_to_location(dragged_id, location, None, all_available);
        }
        let mut list = self.ordered_ids_for(location, all_available);
        list.retain(|x| x != dragged_id);
        if let Some(pos) = list.iter().position(|x| x == target_id) {
            let idx = if insert_after { pos + 1 } else { pos };
            list.insert(idx.min(list.len()), dragged_id.to_string());
        } else {
            list.push(dragged_id.to_string());
        }
        *self.order_vec_mut(location) = list;
        self.save();
    }

    /// Moves a built-in or extension view container to `target_location` (Primary Side Bar,
    /// Secondary Side Bar, or Bottom Panel) at optional `insert_at` index.
    pub fn move_to_location(
        &mut self,
        id: &str,
        target_location: ViewContainerLocation,
        insert_at: Option<usize>,
        all_available: &[String],
    ) {
        // Remove from all order lists first
        self.state.sidebar_order.retain(|x| x != id);
        self.state.auxiliary_order.retain(|x| x != id);
        self.state.panel_order.retain(|x| x != id);

        if target_location == ViewContainerLocation::Sidebar {
            self.state.view_container_locations.remove(id);
        } else {
            self.state
                .view_container_locations
                .insert(id.to_string(), target_location);
        }

        let mut target_list = self.ordered_ids_for(target_location, all_available);
        target_list.retain(|x| x != id);
        let idx = insert_at
            .map(|i| i.min(target_list.len()))
            .unwrap_or(target_list.len());
        target_list.insert(idx, id.to_string());
        *self.order_vec_mut(target_location) = target_list;
        self.save();
    }

    /// Moves `id` one slot earlier (`delta = -1`) or later (`delta = 1`) within `location`.
    pub fn move_step(
        &mut self,
        location: ViewContainerLocation,
        id: &str,
        delta: isize,
        all_available: &[String],
    ) {
        let mut list = self.ordered_ids_for(location, all_available);
        let Some(pos) = list.iter().position(|x| x == id) else {
            return;
        };
        let next =
            (pos as isize + delta).clamp(0, (list.len().saturating_sub(1)) as isize) as usize;
        if next != pos {
            let item = list.remove(pos);
            list.insert(next, item);
            *self.order_vec_mut(location) = list;
            self.save();
        }
    }

    /// Resets a single container back to its default Primary Side Bar location.
    pub fn reset_container(&mut self, id: &str) {
        self.state.view_container_locations.remove(id);
        self.state.auxiliary_order.retain(|x| x != id);
        self.state.panel_order.retain(|x| x != id);
        self.save();
    }

    /// Resets all customized view container locations and orders back to VS Code defaults.
    pub fn reset_all(&mut self) {
        self.state = PersistedViewLayout::default();
        self.save();
    }
}

/// Human-readable title for built-in container IDs.
pub fn builtin_container_title(id: &str) -> Option<&'static str> {
    Some(match id {
        "explorer" => "Explorer",
        "search" => "Search",
        "scm" => "Source Control",
        "debug" => "Run and Debug",
        "extensions" => "Extensions",
        "gitgraph" => "Git Graph",
        _ => return None,
    })
}

fn default_views_layout_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata)
                .join("OxideCode")
                .join("User")
                .join("views.json");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("OxideCode")
                .join("User")
                .join("views.json");
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home)
        .join(".config")
        .join("OxideCode")
        .join("User")
        .join("views.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_layout_supports_reordering_cross_region_placement_persistence_and_reset() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("views.json");
        let mut store = ViewLayoutStore::load_from_path(path.clone());
        let all: Vec<String> = vec![
            "explorer".into(),
            "search".into(),
            "scm".into(),
            "extensions".into(),
            "antigravity-sidebar".into(),
        ];

        // 1. Default order places all containers in Sidebar
        assert_eq!(
            store.ordered_ids_for(ViewContainerLocation::Sidebar, &all),
            all
        );

        // 2. Drag-reorder extension `antigravity-sidebar` right before `search`
        store.reorder_within(
            ViewContainerLocation::Sidebar,
            "antigravity-sidebar",
            "search",
            false,
            &all,
        );
        assert_eq!(
            store.ordered_ids_for(ViewContainerLocation::Sidebar, &all),
            vec![
                "explorer",
                "antigravity-sidebar",
                "search",
                "scm",
                "extensions"
            ]
        );

        // 3. Move `antigravity-sidebar` to Secondary Side Bar & `scm` to Bottom Panel
        store.move_to_location(
            "antigravity-sidebar",
            ViewContainerLocation::AuxiliaryBar,
            None,
            &all,
        );
        store.move_to_location("scm", ViewContainerLocation::Panel, None, &all);
        assert_eq!(
            store.location_of("antigravity-sidebar"),
            ViewContainerLocation::AuxiliaryBar
        );
        assert_eq!(store.location_of("scm"), ViewContainerLocation::Panel);
        assert_eq!(
            store.ordered_ids_for(ViewContainerLocation::AuxiliaryBar, &all),
            vec!["antigravity-sidebar"]
        );
        assert_eq!(
            store.ordered_ids_for(ViewContainerLocation::Panel, &all),
            vec!["scm"]
        );

        // 4. Reload from disk confirms JSON persistence
        let reloaded = ViewLayoutStore::load_from_path(path);
        assert_eq!(
            reloaded.location_of("antigravity-sidebar"),
            ViewContainerLocation::AuxiliaryBar
        );
        assert_eq!(reloaded.location_of("scm"), ViewContainerLocation::Panel);

        // 5. Reset restores defaults cleanly
        store.reset_all();
        assert_eq!(
            store.location_of("antigravity-sidebar"),
            ViewContainerLocation::Sidebar
        );
        assert_eq!(
            store.ordered_ids_for(ViewContainerLocation::Sidebar, &all),
            all
        );
    }
}
