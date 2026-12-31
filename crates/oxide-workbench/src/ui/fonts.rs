//! Native VS Code Typography & Icon Font Loader (`ADR-0020`):
//! - Embeds official MIT `@vscode/codicons` (`codicon.ttf`) as `FontFamily::Name("codicon")`
//! - Embeds official MIT Seti File Icon font (`seti.ttf`) as `FontFamily::Name("seti")`
//! - Dynamically loads native OS UI (`Segoe UI` / `SF Pro`) and Code (`Cascadia Mono` / `Consolas`)
//!   fonts from system font directories at zero binary size overhead.

use egui::{FontData, FontDefinitions, FontFamily};
use std::path::Path;
use std::sync::Arc;

pub const CODICON_FONT_NAME: &str = "codicon";
pub const SETI_FONT_NAME: &str = "seti";
pub const UI_SEMIBOLD_FONT_NAME: &str = "ui_semibold";

static CODICON_TTF: &[u8] = include_bytes!("../../assets/fonts/codicon.ttf");
static SETI_TTF: &[u8] = include_bytes!("../../assets/fonts/seti.ttf");

/// Returns the `egui::FontFamily` referencing the embedded official VS Code Codicon font.
pub fn codicon_family() -> FontFamily {
    FontFamily::Name(Arc::from(CODICON_FONT_NAME))
}

/// Returns the `egui::FontFamily` referencing the embedded official VS Code Seti file icon font.
pub fn seti_family() -> FontFamily {
    FontFamily::Name(Arc::from(SETI_FONT_NAME))
}

/// Returns the `egui::FontFamily` referencing OS Semibold UI font (`Segoe UI Semibold`) when available.
pub fn ui_semibold_family() -> FontFamily {
    FontFamily::Name(Arc::from(UI_SEMIBOLD_FONT_NAME))
}

/// Installs VS Code Codicons, Seti file icons, and native OS UI/code typography onto `ctx`.
pub fn install_vscode_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // 1. Official MIT VS Code Codicon font (`0xEA60..0xEC70`)
    fonts.font_data.insert(
        CODICON_FONT_NAME.to_string(),
        Arc::new(FontData::from_static(CODICON_TTF)),
    );
    fonts
        .families
        .insert(codicon_family(), vec![CODICON_FONT_NAME.to_string()]);

    // 2. Official MIT VS Code Seti file icon font (`0xE001..0xE0A9`)
    fonts.font_data.insert(
        SETI_FONT_NAME.to_string(),
        Arc::new(FontData::from_static(SETI_TTF)),
    );
    fonts
        .families
        .insert(seti_family(), vec![SETI_FONT_NAME.to_string()]);

    // 3. Load native OS UI sans-serif font (Segoe UI on Windows -> identical to VS Code on Windows!)
    if let Some(ui_bytes) = load_first_existing_font(&system_ui_font_candidates()) {
        fonts.font_data.insert(
            "os_ui_sans".to_string(),
            Arc::new(FontData::from_owned(ui_bytes)),
        );
        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prop.insert(0, "os_ui_sans".to_string());
        }
    }

    // 3b. Load native OS UI Semibold (`Segoe UI Semibold`) for crisp VS Code headings & active labels
    if let Some(sb_bytes) = load_first_existing_font(&system_ui_semibold_candidates()) {
        fonts.font_data.insert(
            UI_SEMIBOLD_FONT_NAME.to_string(),
            Arc::new(FontData::from_owned(sb_bytes)),
        );
        fonts.families.insert(
            ui_semibold_family(),
            vec![UI_SEMIBOLD_FONT_NAME.to_string(), "os_ui_sans".to_string()],
        );
    } else if let Some(prop) = fonts.families.get(&FontFamily::Proportional).cloned() {
        fonts.families.insert(ui_semibold_family(), prop);
    }

    // 3c. Optional OS Emoji / Symbol fallback so extension READMEs & icons render cleanly
    if let Some(sym_bytes) = load_first_existing_font(&system_symbol_font_candidates()) {
        fonts.font_data.insert(
            "os_ui_symbol".to_string(),
            Arc::new(FontData::from_owned(sym_bytes)),
        );
        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prop.push("os_ui_symbol".to_string());
        }
        if let Some(sb) = fonts.families.get_mut(&ui_semibold_family()) {
            sb.push("os_ui_symbol".to_string());
        }
    }

    // 4. Load native OS code monospace font (Cascadia Mono / Consolas on Windows -> identical to VS Code!)
    if let Some(mono_bytes) = load_first_existing_font(&system_mono_font_candidates()) {
        fonts.font_data.insert(
            "os_code_mono".to_string(),
            Arc::new(FontData::from_owned(mono_bytes)),
        );
        if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
            mono.insert(0, "os_code_mono".to_string());
        }
    }

    ctx.set_fonts(fonts);
}

fn load_first_existing_font(candidates: &[&str]) -> Option<Vec<u8>> {
    for path in candidates {
        let p = Path::new(path);
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(p) {
                if bytes.len() > 1024 {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

fn system_ui_font_candidates() -> Vec<&'static str> {
    #[cfg(target_os = "windows")]
    {
        vec![
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec![
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
        ]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec![
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ]
    }
}

fn system_ui_semibold_candidates() -> Vec<&'static str> {
    #[cfg(target_os = "windows")]
    {
        vec![
            r"C:\Windows\Fonts\seguisb.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec!["/System/Library/Fonts/SFNS.ttf"]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec![
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-M.ttf",
        ]
    }
}

fn system_symbol_font_candidates() -> Vec<&'static str> {
    #[cfg(target_os = "windows")]
    {
        vec![
            r"C:\Windows\Fonts\seguisym.ttf",
            r"C:\Windows\Fonts\seguiemj.ttf",
        ]
    }
    #[cfg(not(target_os = "windows"))]
    {
        vec![]
    }
}

fn system_mono_font_candidates() -> Vec<&'static str> {
    #[cfg(target_os = "windows")]
    {
        // Consolas (`consola.ttf`) is VS Code's exact default Windows monospace font and a static
        // Regular-weight TTF (whereas Windows 11's CascadiaMono.ttf is a variable font whose
        // default outline renders overly heavy in ab_glyph).
        vec![
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\CascadiaMono.ttf",
            r"C:\Windows\Fonts\CascadiaCode.ttf",
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec![
            "/System/Library/Fonts/Menlo.ttc",
            "/System/Library/Fonts/Monaco.ttf",
        ]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec![
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_codicon_and_seti_fonts_are_valid_sfnt_ttf() {
        // Valid TrueType SFNT magic: 0x00010000 or "OTTO" or "true"
        assert!(CODICON_TTF.len() > 100_000);
        assert!(SETI_TTF.len() > 40_000);
        assert_eq!(&CODICON_TTF[0..4], &[0x00, 0x01, 0x00, 0x00]);
        assert_eq!(&SETI_TTF[0..4], &[0x00, 0x01, 0x00, 0x00]);
    }
}
