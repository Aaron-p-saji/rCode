#![forbid(unsafe_code)]
//! `oxide-workbench`: Pure-Rust Workbench state machine & subsystem coordinator
//! mirroring `microsoft/vscode/src/vs/workbench` (ADR-0002).

pub mod layout;
pub mod themes;
pub mod workbench;

pub use layout::{ActivityView, EditorGroup, EditorTab, PanelTab, WorkbenchLayout};
pub use themes::{ColorTheme, ThemeRegistry};
pub use workbench::{OxideWorkbench, WorkbenchError};
