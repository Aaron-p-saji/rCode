//! Complete VS Code Keyboard Shortcuts Catalog (130+ Built-In Shortcuts), Persistent User
//! `keybindings.json` Store, Multi-Chord `egui` Keystroke Capturer, and `.rvx` Extension
//! Keybinding Aggregator (`T130` — mirrors `microsoft/vscode/src/vs/workbench/services/keybinding/`).

use crate::ui::settings_store::strip_jsonc_comments_and_trailing_commas;
use crate::OxideWorkbench;
use oxide_platform::{format_chord_display, normalize_chord, normalize_stroke, KeybindingEntry};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Static definition of a built-in VS Code keyboard shortcut.
#[derive(Debug, Clone, Copy)]
pub struct BuiltinKeybindingSpec {
    pub command_id: &'static str,
    pub label: &'static str,
    pub keys: &'static str,
    pub when: Option<&'static str>,
    pub category: &'static str,
}

/// Complete catalog of 130+ authentic `microsoft/vscode` default keyboard shortcuts
/// covering General, Basic Editing, Navigation, Search & Replace, Multi-Cursor,
/// Rich Languages, Editor & File Management, Display/Layout, Debug, Terminal, and Git.
pub const BUILTIN_VSCODE_KEYBINDINGS: &[BuiltinKeybindingSpec] = &[
    // --- General & Command Palette (10) ---
    BuiltinKeybindingSpec {
        command_id: "workbench.action.showCommands",
        label: "Show All Commands (Command Palette)",
        keys: "Ctrl+Shift+P",
        when: None,
        category: "General",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.showCommands",
        label: "Show All Commands (F1)",
        keys: "F1",
        when: None,
        category: "General",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.quickOpen",
        label: "Go to File...",
        keys: "Ctrl+P",
        when: None,
        category: "General",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.openSettings",
        label: "Preferences: Open Settings (UI)",
        keys: "Ctrl+,",
        when: None,
        category: "General",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.openSettingsJson",
        label: "Preferences: Open User Settings (JSON)",
        keys: "Ctrl+Alt+,",
        when: None,
        category: "General",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.openGlobalKeybindings",
        label: "Preferences: Open Keyboard Shortcuts",
        keys: "Ctrl+K Ctrl+S",
        when: None,
        category: "General",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.openGlobalKeybindingsFile",
        label: "Preferences: Open Keyboard Shortcuts (JSON)",
        keys: "Ctrl+K Ctrl+Alt+S",
        when: None,
        category: "General",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.selectTheme",
        label: "Preferences: Color Theme",
        keys: "Ctrl+K Ctrl+T",
        when: None,
        category: "General",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.selectIconTheme",
        label: "Preferences: File Icon Theme",
        keys: "Ctrl+K Ctrl+N",
        when: None,
        category: "General",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.openWalkthrough",
        label: "Help: Open Welcome Page",
        keys: "Ctrl+K Ctrl+H",
        when: None,
        category: "General",
    },
    // --- Basic Editing (28) ---
    BuiltinKeybindingSpec {
        command_id: "undo",
        label: "Edit: Undo",
        keys: "Ctrl+Z",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "redo",
        label: "Edit: Redo",
        keys: "Ctrl+Y",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "redo",
        label: "Edit: Redo (Alternate)",
        keys: "Ctrl+Shift+Z",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.clipboardCutAction",
        label: "Edit: Cut Line (Empty Selection)",
        keys: "Ctrl+X",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.clipboardCopyAction",
        label: "Edit: Copy Line (Empty Selection)",
        keys: "Ctrl+C",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.clipboardPasteAction",
        label: "Edit: Paste",
        keys: "Ctrl+V",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.moveLinesUpAction",
        label: "Move Line Up",
        keys: "Alt+Up",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.moveLinesDownAction",
        label: "Move Line Down",
        keys: "Alt+Down",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.copyLinesUpAction",
        label: "Copy Line Up",
        keys: "Shift+Alt+Up",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.copyLinesDownAction",
        label: "Copy Line Down",
        keys: "Shift+Alt+Down",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.deleteLines",
        label: "Delete Line",
        keys: "Ctrl+Shift+K",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.insertLineAfter",
        label: "Insert Line Below",
        keys: "Ctrl+Enter",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.insertLineBefore",
        label: "Insert Line Above",
        keys: "Ctrl+Shift+Enter",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.jumpToBracket",
        label: "Go to Bracket",
        keys: "Ctrl+Shift+\\",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.indentLines",
        label: "Indent Line",
        keys: "Ctrl+]",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.outdentLines",
        label: "Outdent Line",
        keys: "Ctrl+[",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "cursorTop",
        label: "Go to Beginning of File",
        keys: "Ctrl+Home",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "cursorBottom",
        label: "Go to End of File",
        keys: "Ctrl+End",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "scrollLineUp",
        label: "Scroll Line Up",
        keys: "Ctrl+Up",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "scrollLineDown",
        label: "Scroll Line Down",
        keys: "Ctrl+Down",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.fold",
        label: "Fold Region",
        keys: "Ctrl+Shift+[",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.unfold",
        label: "Unfold Region",
        keys: "Ctrl+Shift+]",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.foldAll",
        label: "Fold All Regions",
        keys: "Ctrl+K Ctrl+0",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.unfoldAll",
        label: "Unfold All Regions",
        keys: "Ctrl+K Ctrl+J",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.addCommentLine",
        label: "Add Line Comment",
        keys: "Ctrl+K Ctrl+C",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.removeCommentLine",
        label: "Remove Line Comment",
        keys: "Ctrl+K Ctrl+U",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.commentLine",
        label: "Toggle Line Comment",
        keys: "Ctrl+/",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.blockComment",
        label: "Toggle Block Comment",
        keys: "Shift+Alt+A",
        when: Some("editorTextFocus"),
        category: "Basic Editing",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.toggleWordWrap",
        label: "View: Toggle Word Wrap",
        keys: "Alt+Z",
        when: None,
        category: "Basic Editing",
    },
    // --- Navigation & Symbols (18) ---
    BuiltinKeybindingSpec {
        command_id: "workbench.action.showAllSymbols",
        label: "Go to Symbol in Workspace...",
        keys: "Ctrl+T",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.gotoLine",
        label: "Go to Line/Column...",
        keys: "Ctrl+G",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.gotoSymbol",
        label: "Go to Symbol in Editor...",
        keys: "Ctrl+Shift+O",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.actions.view.problems",
        label: "View: Show Problems Panel",
        keys: "Ctrl+Shift+M",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.marker.nextInFiles",
        label: "Go to Next Error or Warning",
        keys: "F8",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.marker.prevInFiles",
        label: "Go to Previous Error or Warning",
        keys: "Shift+F8",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.openNextRecentlyUsedEditorInGroup",
        label: "Navigate Next Editor Tab",
        keys: "Ctrl+Tab",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.openPreviousRecentlyUsedEditorInGroup",
        label: "Navigate Previous Editor Tab",
        keys: "Ctrl+Shift+Tab",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.navigateBack",
        label: "Go Back",
        keys: "Alt+Left",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.navigateForward",
        label: "Go Forward",
        keys: "Alt+Right",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.revealDefinition",
        label: "Go to Definition",
        keys: "F12",
        when: Some("editorTextFocus"),
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.peekDefinition",
        label: "Peek Definition",
        keys: "Alt+F12",
        when: Some("editorTextFocus"),
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.revealDefinitionAside",
        label: "Open Definition to the Side",
        keys: "Ctrl+K F12",
        when: Some("editorTextFocus"),
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.goToReferences",
        label: "Go to References",
        keys: "Shift+F12",
        when: Some("editorTextFocus"),
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.rename",
        label: "Rename Symbol / File",
        keys: "F2",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.showHover",
        label: "Show Hover",
        keys: "Ctrl+K Ctrl+I",
        when: Some("editorTextFocus"),
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.quickOpenView",
        label: "Quick Open Help / Views (?)",
        keys: "Ctrl+Q",
        when: None,
        category: "Navigation",
    },
    BuiltinKeybindingSpec {
        command_id: "breadcrumbs.focus",
        label: "Focus Breadcrumbs / Toggle Breadcrumbs",
        keys: "Ctrl+Shift+.",
        when: None,
        category: "Navigation",
    },
    // --- Search & Replace (13) ---
    BuiltinKeybindingSpec {
        command_id: "actions.find",
        label: "Find in Editor",
        keys: "Ctrl+F",
        when: None,
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.startFindReplaceAction",
        label: "Replace in Editor",
        keys: "Ctrl+H",
        when: None,
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.nextMatchFindAction",
        label: "Find Next Match",
        keys: "F3",
        when: Some("findWidgetVisible"),
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.previousMatchFindAction",
        label: "Find Previous Match",
        keys: "Shift+F3",
        when: Some("findWidgetVisible"),
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.addSelectionToNextFindMatch",
        label: "Add Selection to Next Find Match",
        keys: "Ctrl+D",
        when: Some("editorTextFocus"),
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.moveSelectionToNextFindMatch",
        label: "Move Last Selection to Next Find Match",
        keys: "Ctrl+K Ctrl+D",
        when: Some("editorTextFocus"),
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "toggleFindCaseSensitive",
        label: "Find: Toggle Match Case",
        keys: "Alt+C",
        when: Some("findWidgetVisible"),
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "toggleFindRegex",
        label: "Find: Toggle Regular Expression",
        keys: "Alt+R",
        when: Some("findWidgetVisible"),
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "toggleFindWholeWord",
        label: "Find: Toggle Whole Word",
        keys: "Alt+W",
        when: Some("findWidgetVisible"),
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.findInFiles",
        label: "Search: Find in Files",
        keys: "Ctrl+Shift+F",
        when: None,
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.replaceInFiles",
        label: "Search: Replace in Files",
        keys: "Ctrl+Shift+H",
        when: None,
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "search.action.focusNextSearchResult",
        label: "Search: Focus Next Search Result",
        keys: "F4",
        when: None,
        category: "Search & Replace",
    },
    BuiltinKeybindingSpec {
        command_id: "search.action.focusPreviousSearchResult",
        label: "Search: Focus Previous Search Result",
        keys: "Shift+F4",
        when: None,
        category: "Search & Replace",
    },
    // --- Multi-Cursor, Selection & Rich Languages (16) ---
    BuiltinKeybindingSpec {
        command_id: "editor.action.insertCursorAbove",
        label: "Add Cursor Above",
        keys: "Ctrl+Alt+Up",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.insertCursorBelow",
        label: "Add Cursor Below",
        keys: "Ctrl+Alt+Down",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "cursorUndo",
        label: "Undo Last Cursor Operation",
        keys: "Ctrl+U",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.insertCursorAtEndOfEachLineSelected",
        label: "Add Cursors to Line Ends",
        keys: "Shift+Alt+I",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "expandLineSelection",
        label: "Select Current Line",
        keys: "Ctrl+L",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.selectHighlights",
        label: "Select All Occurrences of Current Selection",
        keys: "Ctrl+Shift+L",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.changeAll",
        label: "Select All Occurrences of Current Word",
        keys: "Ctrl+F2",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.smartSelect.expand",
        label: "Expand Selection",
        keys: "Shift+Alt+Right",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.smartSelect.shrink",
        label: "Shrink Selection",
        keys: "Shift+Alt+Left",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.triggerSuggest",
        label: "Trigger Suggest / Autocomplete",
        keys: "Ctrl+Space",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.triggerParameterHints",
        label: "Trigger Parameter Hints",
        keys: "Ctrl+Shift+Space",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.formatDocument",
        label: "Format Document",
        keys: "Shift+Alt+F",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.formatSelection",
        label: "Format Selection",
        keys: "Ctrl+K Ctrl+F",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.quickFix",
        label: "Quick Fix...",
        keys: "Ctrl+.",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.trimTrailingWhitespace",
        label: "Trim Trailing Whitespace",
        keys: "Ctrl+K Ctrl+X",
        when: Some("editorTextFocus"),
        category: "Multi-Cursor & Languages",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.editor.changeLanguageMode",
        label: "Change Language Mode",
        keys: "Ctrl+K M",
        when: None,
        category: "Multi-Cursor & Languages",
    },
    // --- Editor Management & Tabs (16) ---
    BuiltinKeybindingSpec {
        command_id: "workbench.action.closeActiveEditor",
        label: "View: Close Editor",
        keys: "Ctrl+W",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.closeActiveEditor",
        label: "View: Close Editor (Ctrl+F4)",
        keys: "Ctrl+F4",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.splitEditor",
        label: "View: Split Editor Right",
        keys: "Ctrl+\\",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.focusFirstEditorGroup",
        label: "View: Focus First Editor Group",
        keys: "Ctrl+1",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.focusSecondEditorGroup",
        label: "View: Focus Second Editor Group",
        keys: "Ctrl+2",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.focusThirdEditorGroup",
        label: "View: Focus Third Editor Group",
        keys: "Ctrl+3",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.previousEditor",
        label: "View: Open Previous Editor",
        keys: "Ctrl+PageUp",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.nextEditor",
        label: "View: Open Next Editor",
        keys: "Ctrl+PageDown",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.focusLeftGroup",
        label: "View: Focus Previous Editor Group",
        keys: "Ctrl+K Ctrl+Left",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.focusRightGroup",
        label: "View: Focus Next Editor Group",
        keys: "Ctrl+K Ctrl+Right",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.closeAllEditors",
        label: "View: Close All Editors",
        keys: "Ctrl+K W",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.closeAllEditors",
        label: "View: Close All Editors in Group",
        keys: "Ctrl+K Ctrl+W",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.closeUnmodifiedEditors",
        label: "View: Close Saved Editors",
        keys: "Ctrl+K U",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.pinEditor",
        label: "View: Pin / Unpin Active Editor",
        keys: "Ctrl+K Shift+Enter",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.reopenClosedEditor",
        label: "View: Reopen Closed Editor",
        keys: "Ctrl+Shift+T",
        when: None,
        category: "Editor Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.closeOtherEditors",
        label: "View: Close Other Editors",
        keys: "Ctrl+K Ctrl+O",
        when: None,
        category: "Editor Management",
    },
    // --- File Management (10) ---
    BuiltinKeybindingSpec {
        command_id: "workbench.action.files.newUntitledFile",
        label: "File: New Untitled Text File",
        keys: "Ctrl+N",
        when: None,
        category: "File Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.files.openFile",
        label: "File: Open File...",
        keys: "Ctrl+O",
        when: None,
        category: "File Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.files.save",
        label: "File: Save",
        keys: "Ctrl+S",
        when: None,
        category: "File Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.files.saveAs",
        label: "File: Save As...",
        keys: "Ctrl+Shift+S",
        when: None,
        category: "File Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.files.saveAll",
        label: "File: Save All",
        keys: "Ctrl+K S",
        when: None,
        category: "File Management",
    },
    BuiltinKeybindingSpec {
        command_id: "copyFilePath",
        label: "File: Copy Path of Active File",
        keys: "Ctrl+K P",
        when: None,
        category: "File Management",
    },
    BuiltinKeybindingSpec {
        command_id: "copyRelativeFilePath",
        label: "File: Copy Relative Path of Active File",
        keys: "Ctrl+K Ctrl+Shift+C",
        when: None,
        category: "File Management",
    },
    BuiltinKeybindingSpec {
        command_id: "revealFileInOS",
        label: "File: Reveal Active File in Explorer",
        keys: "Ctrl+K R",
        when: None,
        category: "File Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.files.showOpenedFileInNewWindow",
        label: "File: Open Active File to the Side",
        keys: "Ctrl+K O",
        when: None,
        category: "File Management",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.files.revert",
        label: "File: Revert File from Disk",
        keys: "Ctrl+K Ctrl+R",
        when: None,
        category: "File Management",
    },
    // --- Display, Views & Layout (17) ---
    BuiltinKeybindingSpec {
        command_id: "workbench.action.toggleFullScreen",
        label: "View: Toggle Full Screen",
        keys: "F11",
        when: Some("!inDebugMode"),
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.toggleZenMode",
        label: "View: Toggle Zen Mode",
        keys: "Ctrl+K Z",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.zoomIn",
        label: "View: Zoom In",
        keys: "Ctrl+=",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.zoomOut",
        label: "View: Zoom Out",
        keys: "Ctrl+-",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.zoomReset",
        label: "View: Reset Zoom",
        keys: "Ctrl+0",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.toggleSidebarVisibility",
        label: "View: Toggle Primary Side Bar Visibility",
        keys: "Ctrl+B",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.toggleAuxiliaryBar",
        label: "View: Toggle Secondary Side Bar Visibility",
        keys: "Ctrl+Alt+B",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.togglePanel",
        label: "View: Toggle Bottom Panel Visibility",
        keys: "Ctrl+J",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.view.explorer",
        label: "View: Show Explorer",
        keys: "Ctrl+Shift+E",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.view.scm",
        label: "View: Show Source Control",
        keys: "Ctrl+Shift+G",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.view.debug",
        label: "View: Show Run and Debug",
        keys: "Ctrl+Shift+D",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.view.extensions",
        label: "View: Show Extensions",
        keys: "Ctrl+Shift+X",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.view.gitGraph",
        label: "View: Show Git Graph Sidebar",
        keys: "Ctrl+Shift+I",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.output.toggleOutput",
        label: "View: Show Output Panel",
        keys: "Ctrl+Shift+U",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.debug.action.toggleRepl",
        label: "View: Show Debug Console",
        keys: "Ctrl+Shift+Y",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "editor.action.toggleMinimap",
        label: "View: Toggle Minimap",
        keys: "Ctrl+K Ctrl+M",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.toggleStatusbarVisibility",
        label: "View: Toggle Status Bar Visibility",
        keys: "Ctrl+K Ctrl+B",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "markdown.showPreview",
        label: "Markdown / MDX: Open Preview",
        keys: "Ctrl+Shift+V",
        when: None,
        category: "Display & Views",
    },
    BuiltinKeybindingSpec {
        command_id: "markdown.showPreviewToSide",
        label: "Markdown / MDX: Open Preview to the Side",
        keys: "Ctrl+K V",
        when: None,
        category: "Display & Views",
    },
    // --- Debug (8) ---
    BuiltinKeybindingSpec {
        command_id: "editor.debug.action.toggleBreakpoint",
        label: "Debug: Toggle Breakpoint",
        keys: "F9",
        when: None,
        category: "Debug",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.debug.start",
        label: "Debug: Start / Continue",
        keys: "F5",
        when: None,
        category: "Debug",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.debug.stop",
        label: "Debug: Stop",
        keys: "Shift+F5",
        when: Some("inDebugMode"),
        category: "Debug",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.debug.restart",
        label: "Debug: Restart",
        keys: "Ctrl+Shift+F5",
        when: Some("inDebugMode"),
        category: "Debug",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.debug.stepOver",
        label: "Debug: Step Over",
        keys: "F10",
        when: Some("inDebugMode"),
        category: "Debug",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.debug.stepInto",
        label: "Debug: Step Into",
        keys: "F11",
        when: Some("inDebugMode"),
        category: "Debug",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.debug.stepOut",
        label: "Debug: Step Out",
        keys: "Shift+F11",
        when: Some("inDebugMode"),
        category: "Debug",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.debug.continue",
        label: "Debug: Continue Execution",
        keys: "F6",
        when: Some("inDebugMode"),
        category: "Debug",
    },
    // --- Integrated Terminal & Git Graph (10) ---
    BuiltinKeybindingSpec {
        command_id: "workbench.action.terminal.toggleTerminal",
        label: "Terminal: Toggle Integrated Terminal",
        keys: "Ctrl+`",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.terminal.new",
        label: "Terminal: Create New Terminal",
        keys: "Ctrl+Shift+`",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.terminal.clear",
        label: "Terminal: Clear Active Terminal",
        keys: "Ctrl+K Ctrl+L",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "workbench.action.terminal.kill",
        label: "Terminal: Kill Active Terminal",
        keys: "Ctrl+K Ctrl+Delete",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "gitgraph.openGraph",
        label: "Git Graph: Open Full Commit Graph",
        keys: "Ctrl+Alt+G",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "gitgraph.toggleBlame",
        label: "Git Graph: Toggle Current Line Blame",
        keys: "Alt+B",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "gitgraph.toggleHeatmap",
        label: "Git Graph: Toggle Blame Heatmap Gutter",
        keys: "Alt+H",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "git.checkout",
        label: "Git: Checkout / Create Branch...",
        keys: "Ctrl+K B",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "git.openChange",
        label: "Git: Open Active File Diff Against HEAD",
        keys: "Ctrl+K D",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "git.refresh",
        label: "Git: Refresh Status & Graph",
        keys: "Ctrl+K G",
        when: None,
        category: "Terminal & Git",
    },
    BuiltinKeybindingSpec {
        command_id: "lsp.startActive",
        label: "LSP: Start Language Server for Active File",
        keys: "Ctrl+K L",
        when: None,
        category: "Terminal & Git",
    },
];

/// Single persisted entry inside User `keybindings.json` (100% VS Code compatible JSON format).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserKeybindingRule {
    pub key: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
}

/// Resolved display row rendered inside the Keyboard Shortcuts Editor (Default + Extension + User).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeybindingDisplayRow {
    pub command_id: String,
    pub label: String,
    pub keys: String,
    pub when: Option<String>,
    pub source: String,
    pub category: String,
    pub is_extension: bool,
    pub is_user_modified: bool,
}

/// Persistent User `keybindings.json` store synchronized live with [`OxideWorkbench::keybindings`].
#[derive(Debug, Clone)]
pub struct KeybindingsStore {
    pub user_path: PathBuf,
    pub user_rules: Vec<UserKeybindingRule>,
}

impl KeybindingsStore {
    /// Loads `%APPDATA%/OxideCode/User/keybindings.json` (or OS equivalent), creating defaults cleanly.
    pub fn load() -> Self {
        let user_path = default_user_keybindings_path();
        let user_rules = read_user_keybindings_file(&user_path).unwrap_or_default();
        Self {
            user_path,
            user_rules,
        }
    }

    pub fn load_from_path(user_path: PathBuf) -> Self {
        let user_rules = read_user_keybindings_file(&user_path).unwrap_or_default();
        Self {
            user_path,
            user_rules,
        }
    }

    pub fn is_keybindings_file(&self, path: &Path) -> bool {
        paths_match(path, &self.user_path)
    }

    pub fn ensure_file(&self) -> PathBuf {
        if !self.user_path.exists() {
            let _ = self.save();
        }
        self.user_path.clone()
    }

    pub fn reload_from_disk(&mut self) {
        self.user_rules = read_user_keybindings_file(&self.user_path).unwrap_or_default();
    }

    pub fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.user_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create dir failed: {e}"))?;
        }
        let header = "// Place your key bindings in this file to override the defaults\n";
        let body = serde_json::to_string_pretty(&self.user_rules)
            .map_err(|e| format!("serialize keybindings.json failed: {e}"))?;
        fs::write(&self.user_path, format!("{header}{body}\n"))
            .map_err(|e| format!("write keybindings.json failed: {e}"))
    }

    /// Synchronizes ALL 130+ built-in defaults, ALL mounted `.rvx` extension keybindings,
    /// and ALL User `keybindings.json` overrides/removals into `workbench.keybindings` in exact
    /// VS Code precedence order (`Default < Extension < User`).
    pub fn sync_to_workbench(&self, workbench: &OxideWorkbench) {
        // 1. Default 130+ built-in shortcuts
        let default_entries: Vec<KeybindingEntry> = BUILTIN_VSCODE_KEYBINDINGS
            .iter()
            .map(|spec| KeybindingEntry {
                key: spec.keys.to_string(),
                command: spec.command_id.to_string(),
                when: spec.when.map(str::to_string),
                source: "Default".to_string(),
            })
            .collect();
        workbench
            .keybindings
            .replace_source("Default", default_entries);

        // 2. Mounted `.rvx` extension keybindings (OS-specific `win`/`mac`/`linux` fallback to `key`)
        for ext in workbench.ext_host.list_extensions() {
            let ext_id = ext.manifest.extension_id.clone();
            let mut ext_entries = Vec::new();
            for kb in &ext.contributes.keybindings {
                let raw_key = if cfg!(target_os = "macos") {
                    kb.mac.as_deref().unwrap_or(&kb.key)
                } else if cfg!(target_os = "windows") {
                    kb.win.as_deref().unwrap_or(&kb.key)
                } else {
                    kb.linux.as_deref().unwrap_or(&kb.key)
                };
                if !raw_key.trim().is_empty() && !kb.command.trim().is_empty() {
                    ext_entries.push(KeybindingEntry {
                        key: raw_key.to_string(),
                        command: kb.command.clone(),
                        when: kb.when.clone(),
                        source: ext_id.clone(),
                    });
                }
            }
            workbench.keybindings.replace_source(&ext_id, ext_entries);
        }

        // 3. User `keybindings.json` overrides & `-command` removals (highest priority)
        let user_entries: Vec<KeybindingEntry> = self
            .user_rules
            .iter()
            .map(|r| KeybindingEntry {
                key: r.key.clone(),
                command: r.command.clone(),
                when: r.when.clone(),
                source: "User".to_string(),
            })
            .collect();
        workbench.keybindings.replace_source("User", user_entries);
    }

    /// Rebinds `command_id` to `new_chord` in `keybindings.json`, inserting a `-command` removal
    /// for `previous_key` (if non-empty) so the old default/extension chord no longer fires.
    pub fn rebind_command(
        &mut self,
        command_id: &str,
        new_chord: &str,
        when: Option<String>,
        previous_key: Option<&str>,
        workbench: &OxideWorkbench,
    ) {
        let norm_new = normalize_chord(new_chord);
        if norm_new.is_empty() {
            return;
        }
        // Remove previous positive user override for this command
        self.user_rules.retain(|r| r.command != command_id);

        // If replacing a default/extension binding with a different key, record `-command` removal
        if let Some(prev) = previous_key {
            let norm_prev = normalize_chord(prev);
            if !norm_prev.is_empty() && norm_prev != norm_new {
                let neg_cmd = format!("-{command_id}");
                if !self
                    .user_rules
                    .iter()
                    .any(|r| r.command == neg_cmd && normalize_chord(&r.key) == norm_prev)
                {
                    self.user_rules.push(UserKeybindingRule {
                        key: format_chord_display(&norm_prev),
                        command: neg_cmd,
                        when: when.clone(),
                    });
                }
            }
        }

        self.user_rules.push(UserKeybindingRule {
            key: format_chord_display(&norm_new),
            command: command_id.to_string(),
            when,
        });
        let _ = self.save();
        self.sync_to_workbench(workbench);
    }

    /// Removes/unbinds `command_id` on `active_key` by writing a `-command` entry to `keybindings.json`.
    pub fn remove_keybinding(
        &mut self,
        command_id: &str,
        active_key: &str,
        when: Option<String>,
        workbench: &OxideWorkbench,
    ) {
        let norm_key = normalize_chord(active_key);
        let had_user_positive = self
            .user_rules
            .iter()
            .any(|r| r.command == command_id && normalize_chord(&r.key) == norm_key);
        self.user_rules
            .retain(|r| !(r.command == command_id && normalize_chord(&r.key) == norm_key));

        if !had_user_positive && !norm_key.is_empty() {
            let neg = format!("-{command_id}");
            if !self
                .user_rules
                .iter()
                .any(|r| r.command == neg && normalize_chord(&r.key) == norm_key)
            {
                self.user_rules.push(UserKeybindingRule {
                    key: format_chord_display(&norm_key),
                    command: neg,
                    when,
                });
            }
        }
        let _ = self.save();
        self.sync_to_workbench(workbench);
    }

    /// Resets all user overrides and `-command` removals for `command_id` back to default/extension.
    pub fn reset_command(&mut self, command_id: &str, workbench: &OxideWorkbench) {
        let neg = format!("-{command_id}");
        self.user_rules
            .retain(|r| r.command != command_id && r.command != neg);
        let _ = self.save();
        self.sync_to_workbench(workbench);
    }

    /// Builds the complete unified list of built-in, extension, and user-overridden keybinding rows
    /// for the Keyboard Shortcuts Editor.
    pub fn build_display_rows(&self, workbench: &OxideWorkbench) -> Vec<KeybindingDisplayRow> {
        let mut ext_cmd_titles: HashMap<String, String> = HashMap::new();
        for ext in workbench.ext_host.list_extensions() {
            for cmd in &ext.contributes.commands {
                let label = if let Some(cat) = &cmd.category {
                    format!("{cat}: {}", cmd.title)
                } else if !cmd.title.is_empty() {
                    cmd.title.clone()
                } else {
                    cmd.command.clone()
                };
                ext_cmd_titles.insert(cmd.command.clone(), label);
            }
        }

        let removed_pairs: HashSet<(String, String)> = self
            .user_rules
            .iter()
            .filter_map(|r| {
                r.command
                    .strip_prefix('-')
                    .map(|c| (c.to_string(), normalize_chord(&r.key)))
            })
            .collect();
        let user_overrides_by_cmd: HashMap<String, &UserKeybindingRule> = self
            .user_rules
            .iter()
            .filter(|r| !r.command.starts_with('-'))
            .map(|r| (r.command.clone(), r))
            .collect();

        let mut rows = Vec::with_capacity(BUILTIN_VSCODE_KEYBINDINGS.len() + 64);
        let mut seen_user_cmds: HashSet<String> = HashSet::new();

        // 1. All 130+ Built-In VS Code Defaults
        for spec in BUILTIN_VSCODE_KEYBINDINGS {
            let norm_default = normalize_chord(spec.keys);
            let is_removed = removed_pairs.contains(&(spec.command_id.to_string(), norm_default));
            let user_ovr = user_overrides_by_cmd.get(spec.command_id).copied();

            let (keys, when, source, is_user_modified) = if let Some(u) = user_ovr {
                seen_user_cmds.insert(spec.command_id.to_string());
                (
                    format_chord_display(&u.key),
                    u.when.clone().or_else(|| spec.when.map(str::to_string)),
                    "User".to_string(),
                    true,
                )
            } else if is_removed {
                (
                    String::new(),
                    spec.when.map(str::to_string),
                    "User (Unbound)".to_string(),
                    true,
                )
            } else {
                (
                    format_chord_display(spec.keys),
                    spec.when.map(str::to_string),
                    "Default".to_string(),
                    false,
                )
            };

            rows.push(KeybindingDisplayRow {
                command_id: spec.command_id.to_string(),
                label: spec.label.to_string(),
                keys,
                when,
                source,
                category: spec.category.to_string(),
                is_extension: false,
                is_user_modified,
            });
        }

        // 2. All Mounted `.rvx` Extension Keybindings (`contributes.keybindings`)
        for ext in workbench.ext_host.list_extensions() {
            let ext_id = ext.manifest.extension_id.clone();
            for kb in &ext.contributes.keybindings {
                let raw_key = if cfg!(target_os = "macos") {
                    kb.mac.as_deref().unwrap_or(&kb.key)
                } else if cfg!(target_os = "windows") {
                    kb.win.as_deref().unwrap_or(&kb.key)
                } else {
                    kb.linux.as_deref().unwrap_or(&kb.key)
                };
                let norm_ext = normalize_chord(raw_key);
                let is_removed = removed_pairs.contains(&(kb.command.clone(), norm_ext));
                let user_ovr = user_overrides_by_cmd.get(&kb.command).copied();

                let label = ext_cmd_titles
                    .get(&kb.command)
                    .cloned()
                    .unwrap_or_else(|| kb.command.clone());

                let (keys, when, source, is_user_modified) = if let Some(u) = user_ovr {
                    seen_user_cmds.insert(kb.command.clone());
                    (
                        format_chord_display(&u.key),
                        u.when.clone().or_else(|| kb.when.clone()),
                        format!("User ({ext_id})"),
                        true,
                    )
                } else if is_removed {
                    (
                        String::new(),
                        kb.when.clone(),
                        format!("Unbound ({ext_id})"),
                        true,
                    )
                } else {
                    (
                        format_chord_display(raw_key),
                        kb.when.clone(),
                        ext_id.clone(),
                        false,
                    )
                };

                rows.push(KeybindingDisplayRow {
                    command_id: kb.command.clone(),
                    label,
                    keys,
                    when,
                    source,
                    category: format!("Extension: {}", ext.manifest.display_name),
                    is_extension: true,
                    is_user_modified,
                });
            }
        }

        // 3. Any additional custom User `keybindings.json` rules targeting extension/custom commands
        for rule in &self.user_rules {
            if rule.command.starts_with('-') || seen_user_cmds.contains(&rule.command) {
                continue;
            }
            let label = ext_cmd_titles
                .get(&rule.command)
                .cloned()
                .unwrap_or_else(|| rule.command.clone());
            rows.push(KeybindingDisplayRow {
                command_id: rule.command.clone(),
                label,
                keys: format_chord_display(&rule.key),
                when: rule.when.clone(),
                source: "User".to_string(),
                category: "User Custom".to_string(),
                is_extension: !rule.command.starts_with("workbench.")
                    && !rule.command.starts_with("editor."),
                is_user_modified: true,
            });
        }

        rows
    }
}

/// Filters unified keybinding rows supporting VS Code `@source:user`, `@source:default`,
/// `@source:extension`, `@ext:<id>`, quoted key search (`"ctrl+k"`), and free-text matching.
pub fn filter_keybinding_rows(
    rows: &[KeybindingDisplayRow],
    query: &str,
) -> Vec<KeybindingDisplayRow> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return rows.to_vec();
    }
    let lower = trimmed.to_ascii_lowercase();
    let mut source_filter: Option<&str> = None;
    let mut ext_filter: Option<String> = None;
    let mut key_only_filter: Option<String> = None;
    let mut terms: Vec<String> = Vec::new();

    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        let inner = &trimmed[1..trimmed.len() - 1];
        key_only_filter = Some(normalize_chord(inner));
    } else {
        for tok in lower.split_whitespace() {
            if tok == "@source:user" {
                source_filter = Some("user");
            } else if tok == "@source:default" {
                source_filter = Some("default");
            } else if tok == "@source:extension" || tok == "@source:ext" {
                source_filter = Some("extension");
            } else if let Some(ext) = tok.strip_prefix("@ext:") {
                if !ext.is_empty() {
                    ext_filter = Some(ext.to_string());
                }
            } else {
                terms.push(tok.to_string());
            }
        }
    }

    rows.iter()
        .filter(|r| {
            if let Some(sf) = source_filter {
                match sf {
                    "user" if !r.is_user_modified => return false,
                    "default" if r.is_extension || r.is_user_modified => return false,
                    "extension" if !r.is_extension => return false,
                    _ => {}
                }
            }
            if let Some(ext_q) = &ext_filter {
                if !r.source.to_ascii_lowercase().contains(ext_q)
                    && !r.command_id.to_ascii_lowercase().contains(ext_q)
                {
                    return false;
                }
            }
            if let Some(kq) = &key_only_filter {
                if !kq.is_empty() && !normalize_chord(&r.keys).contains(kq.as_str()) {
                    return false;
                }
            }
            for term in &terms {
                let matches = r.label.to_ascii_lowercase().contains(term)
                    || r.command_id.to_ascii_lowercase().contains(term)
                    || r.keys.to_ascii_lowercase().contains(term)
                    || r.source.to_ascii_lowercase().contains(term)
                    || r.category.to_ascii_lowercase().contains(term)
                    || r.when
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(term);
                if !matches {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect()
}

/// Captures a pressed shortcut keystroke from `egui`'s input events into canonical VS Code format
/// (`"ctrl+shift+p"`, `"ctrl+k"`, `"f12"`, `"alt+up"`, etc.).
///
/// When `recording` is `false`, ignores bare typing keys (unmodified letters, digits, Enter,
/// Space, Tab, Backspace, Delete, arrows) so normal text editing is never intercepted; bare
/// function keys (`F1`–`F12`) and any key combined with `Ctrl`, `Alt`, or `Meta` are captured.
/// When `recording` is `true` (inside the Keyboard Shortcuts key recorder modal), captures any key.
pub fn capture_pressed_stroke(ctx: &egui::Context, recording: bool) -> Option<String> {
    ctx.input(|i| {
        for ev in &i.events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            {
                let key_name = egui_key_to_token(*key)?;
                let has_mod =
                    modifiers.ctrl || modifiers.command || modifiers.alt || modifiers.mac_cmd;
                let is_fn_key = matches!(
                    key,
                    egui::Key::F1
                        | egui::Key::F2
                        | egui::Key::F3
                        | egui::Key::F4
                        | egui::Key::F5
                        | egui::Key::F6
                        | egui::Key::F7
                        | egui::Key::F8
                        | egui::Key::F9
                        | egui::Key::F10
                        | egui::Key::F11
                        | egui::Key::F12
                );
                if !recording && !has_mod && !is_fn_key {
                    continue;
                }

                let mut parts = Vec::with_capacity(4);
                if modifiers.ctrl || modifiers.command {
                    parts.push("ctrl");
                }
                if modifiers.shift {
                    parts.push("shift");
                }
                if modifiers.alt {
                    parts.push("alt");
                }
                if modifiers.mac_cmd && !modifiers.ctrl {
                    parts.push("meta");
                }
                parts.push(key_name);
                return Some(normalize_stroke(&parts.join("+")));
            }
        }
        None
    })
}

/// Consumes pressed key events (and optionally typed text events) from the current `egui` frame
/// so executed shortcuts, 2-key chord second strokes (e.g. `Z` in `Ctrl+K Z`), and modal key
/// recording never leak stray characters into the open code editor or search inputs.
pub fn consume_captured_key_events(ctx: &egui::Context, consume_text: bool) {
    ctx.input_mut(|i| {
        i.events.retain(|ev| match ev {
            egui::Event::Key { pressed: true, .. } => false,
            egui::Event::Text(_) if consume_text => false,
            _ => true,
        });
    });
}

fn egui_key_to_token(key: egui::Key) -> Option<&'static str> {
    use egui::Key;
    Some(match key {
        Key::A => "a",
        Key::B => "b",
        Key::C => "c",
        Key::D => "d",
        Key::E => "e",
        Key::F => "f",
        Key::G => "g",
        Key::H => "h",
        Key::I => "i",
        Key::J => "j",
        Key::K => "k",
        Key::L => "l",
        Key::M => "m",
        Key::N => "n",
        Key::O => "o",
        Key::P => "p",
        Key::Q => "q",
        Key::R => "r",
        Key::S => "s",
        Key::T => "t",
        Key::U => "u",
        Key::V => "v",
        Key::W => "w",
        Key::X => "x",
        Key::Y => "y",
        Key::Z => "z",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::F1 => "f1",
        Key::F2 => "f2",
        Key::F3 => "f3",
        Key::F4 => "f4",
        Key::F5 => "f5",
        Key::F6 => "f6",
        Key::F7 => "f7",
        Key::F8 => "f8",
        Key::F9 => "f9",
        Key::F10 => "f10",
        Key::F11 => "f11",
        Key::F12 => "f12",
        Key::ArrowUp => "up",
        Key::ArrowDown => "down",
        Key::ArrowLeft => "left",
        Key::ArrowRight => "right",
        Key::Enter => "enter",
        Key::Escape => "escape",
        Key::Tab => "tab",
        Key::Backspace => "backspace",
        Key::Delete => "delete",
        Key::Insert => "insert",
        Key::Home => "home",
        Key::End => "end",
        Key::PageUp => "pageup",
        Key::PageDown => "pagedown",
        Key::Space => "space",
        Key::Minus => "-",
        Key::Equals | Key::Plus => "=",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Backslash => "\\",
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Slash => "/",
        Key::Backtick => "`",
        _ => return None,
    })
}

fn default_user_keybindings_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata)
                .join("OxideCode")
                .join("User")
                .join("keybindings.json");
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
                .join("keybindings.json");
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home)
        .join(".config")
        .join("OxideCode")
        .join("User")
        .join("keybindings.json")
}

fn read_user_keybindings_file(path: &Path) -> Result<Vec<UserKeybindingRule>, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let clean = strip_jsonc_comments_and_trailing_commas(&raw);
    if clean.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str::<Vec<UserKeybindingRule>>(&clean)
        .map_err(|e| format!("invalid keybindings.json: {e}"))
}

fn paths_match(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let stripped = s
            .strip_prefix("//?/")
            .or_else(|| s.strip_prefix("//./"))
            .unwrap_or(&s);
        if cfg!(target_os = "windows") {
            stripped.to_ascii_lowercase()
        } else {
            stripped.to_string()
        }
    };
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_vscode_keybinding_catalog_exceeds_120_shortcuts_and_normalizes_cleanly() {
        assert!(
            BUILTIN_VSCODE_KEYBINDINGS.len() >= 120,
            "expected >= 120 built-in VS Code keybindings, got {}",
            BUILTIN_VSCODE_KEYBINDINGS.len()
        );
        for spec in BUILTIN_VSCODE_KEYBINDINGS {
            assert!(!spec.command_id.is_empty());
            assert!(!spec.label.is_empty());
            assert!(
                !normalize_chord(spec.keys).is_empty(),
                "chord '{}' failed to normalize",
                spec.keys
            );
        }
    }

    #[test]
    fn keybindings_store_persists_user_overrides_removals_and_syncs_chords() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let kb_path = tmp.path().join("keybindings.json");
        let wb = OxideWorkbench::new(oxide_platform::WorkspaceTrustState::Trusted);
        let mut store = KeybindingsStore::load_from_path(kb_path.clone());
        store.sync_to_workbench(&wb);

        // Two-key chord `Ctrl+K Ctrl+S` resolves cleanly by default
        assert!(wb.keybindings.has_chord_prefix("Ctrl+K", &wb.context_keys));
        assert_eq!(
            wb.keybindings
                .resolve("ctrl+k ctrl+s", &wb.context_keys)
                .as_deref(),
            Some("workbench.action.openGlobalKeybindings")
        );

        // Rebind `workbench.action.openGlobalKeybindings` to `Ctrl+Alt+K`
        store.rebind_command(
            "workbench.action.openGlobalKeybindings",
            "Ctrl+Alt+K",
            None,
            Some("Ctrl+K Ctrl+S"),
            &wb,
        );
        assert!(kb_path.exists());
        assert_eq!(
            wb.keybindings
                .resolve("ctrl+alt+k", &wb.context_keys)
                .as_deref(),
            Some("workbench.action.openGlobalKeybindings")
        );
        // Old chord disabled by generated `-workbench.action.openGlobalKeybindings` rule!
        assert!(wb
            .keybindings
            .resolve("ctrl+k ctrl+s", &wb.context_keys)
            .is_none());

        // Reload from disk and confirm JSONC roundtrip
        let reloaded = KeybindingsStore::load_from_path(kb_path);
        assert_eq!(reloaded.user_rules.len(), 2);

        // Filtering `@source:user` returns the modified shortcut
        let rows = reloaded.build_display_rows(&wb);
        let user_rows = filter_keybinding_rows(&rows, "@source:user");
        assert!(user_rows
            .iter()
            .any(|r| r.command_id == "workbench.action.openGlobalKeybindings"
                && r.keys == "Ctrl+Alt+K"));

        // Reset restores original chord
        store.reset_command("workbench.action.openGlobalKeybindings", &wb);
        assert_eq!(
            wb.keybindings
                .resolve("ctrl+k ctrl+s", &wb.context_keys)
                .as_deref(),
            Some("workbench.action.openGlobalKeybindings")
        );
    }

    #[test]
    fn mounted_rvx_extension_keybindings_display_resolve_filter_and_override() {
        use oxide_ext_converter::{ConverterConfig, ExtensionHandler};
        use oxide_platform::ContextValue;
        use std::io::{Cursor, Write};
        use zip::write::SimpleFileOptions;
        use zip::ZipWriter;

        let tmp = tempfile::tempdir().expect("tempdir");
        let kb_path = tmp.path().join("keybindings.json");
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().join("store"),
            ..ConverterConfig::default()
        })
        .expect("handler");

        // Build a real `.vsix` package with `contributes.commands` and `contributes.keybindings`
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("extension/package.json", opts)
                .expect("start pkg");
            zip.write_all(
                br#"{
                "name": "super-tools",
                "displayName": "Acme Super Tools",
                "publisher": "acme",
                "version": "1.2.3",
                "main": "./dist/index.js",
                "activationEvents": ["onCommand:acme.formatSuper"],
                "contributes": {
                    "commands": [
                        {
                            "command": "acme.formatSuper",
                            "title": "Format Super Block",
                            "category": "Acme"
                        },
                        {
                            "command": "acme.openPanel",
                            "title": "Open Acme Panel"
                        }
                    ],
                    "keybindings": [
                        {
                            "command": "acme.formatSuper",
                            "key": "ctrl+alt+f",
                            "mac": "cmd+alt+f",
                            "win": "ctrl+alt+shift+f",
                            "linux": "ctrl+alt+f",
                            "when": "editorTextFocus"
                        },
                        {
                            "command": "acme.openPanel",
                            "key": "ctrl+k ctrl+a"
                        }
                    ]
                }
            }"#,
            )
            .expect("write pkg");
            zip.start_file("extension/dist/index.js", opts)
                .expect("start js");
            zip.write_all(b"module.exports = { activate() {} };")
                .expect("write js");
            zip.finish().expect("finish");
        }

        let converted = handler
            .convert_vsix_bytes(&cursor.into_inner(), true)
            .expect("convert vsix -> rvx");

        let wb = OxideWorkbench::new(oxide_platform::WorkspaceTrustState::Trusted);
        wb.mount_converted_extension(&converted)
            .expect("mount converted extension");

        let mut store = KeybindingsStore::load_from_path(kb_path);
        store.sync_to_workbench(&wb);

        // Display rows include both extension shortcuts with human titles & extension source
        let rows = store.build_display_rows(&wb);
        let ext_rows = filter_keybinding_rows(&rows, "@source:extension");
        assert_eq!(ext_rows.len(), 2);
        assert!(ext_rows
            .iter()
            .any(|r| r.command_id == "acme.formatSuper" && r.label == "Acme: Format Super Block"));
        assert!(ext_rows
            .iter()
            .any(|r| r.command_id == "acme.openPanel" && r.keys == "Ctrl+K Ctrl+A"));

        let by_id = filter_keybinding_rows(&rows, "@ext:acme.super-tools");
        assert_eq!(by_id.len(), 2);

        // Resolve respects `when` clause (`editorTextFocus`) and OS-specific key
        let expected_format_key = if cfg!(target_os = "macos") {
            "cmd+alt+f"
        } else if cfg!(target_os = "windows") {
            "ctrl+alt+shift+f"
        } else {
            "ctrl+alt+f"
        };
        wb.context_keys
            .set("editorTextFocus", ContextValue::Bool(false));
        assert!(wb
            .keybindings
            .resolve(expected_format_key, &wb.context_keys)
            .is_none());

        wb.context_keys
            .set("editorTextFocus", ContextValue::Bool(true));
        assert_eq!(
            wb.keybindings
                .resolve(expected_format_key, &wb.context_keys)
                .as_deref(),
            Some("acme.formatSuper")
        );
        // Extension 2-key chord also resolves!
        assert_eq!(
            wb.keybindings
                .resolve("ctrl+k ctrl+a", &wb.context_keys)
                .as_deref(),
            Some("acme.openPanel")
        );

        // User can rebind an extension shortcut and disable the old chord
        store.rebind_command(
            "acme.openPanel",
            "Ctrl+Alt+A",
            None,
            Some("Ctrl+K Ctrl+A"),
            &wb,
        );
        assert_eq!(
            wb.keybindings
                .resolve("ctrl+alt+a", &wb.context_keys)
                .as_deref(),
            Some("acme.openPanel")
        );
        assert!(wb
            .keybindings
            .resolve("ctrl+k ctrl+a", &wb.context_keys)
            .is_none());

        // Uninstall cleanly removes extension keybindings
        wb.ext_host.unregister_extension("acme.super-tools");
        wb.keybindings.remove_source("acme.super-tools");
        store.reset_command("acme.openPanel", &wb);
        assert!(wb
            .keybindings
            .resolve(expected_format_key, &wb.context_keys)
            .is_none());
    }
}
