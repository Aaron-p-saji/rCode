//! Feature-gated GPU Desktop Workbench UI (`desktop-ui`, ADR-0002 / ADR-0013, T030-T031).

pub mod app;
pub mod theme_bridge;

pub use app::{launch_desktop_app, OxideDesktopApp};
pub use theme_bridge::{parse_hex_color, ResolvedUiPalette};
