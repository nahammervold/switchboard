//! Keyboard actions for Switchboard.
//!
//! GPUI decouples keyboard shortcuts ("cmd-t") from semantic actions (`NewTab`).
//! Keybindings live in `register_keybindings()`, and any focused view can handle
//! an action via `.on_action(cx.listener(...))`.

use gpui::{App, KeyBinding, actions};

actions!(
    switchboard,
    [
        NewWorkspace,
        NewTab,
        CloseTab,
        NextTab,
        PrevTab,
        NextWorkspace,
        PrevWorkspace,
        SwitchWorkspace1,
        SwitchWorkspace2,
        SwitchWorkspace3,
        SwitchWorkspace4,
        SwitchWorkspace5,
        SwitchWorkspace6,
        SwitchWorkspace7,
        SwitchWorkspace8,
        SwitchWorkspace9,
        JumpToUnread,
        ToggleSidebar,
        ToggleWorkflowDrawer,
        RunNextWorkflowStep,
        ToggleCommandPalette,
        TogglePreferences,
        CopySelection,
        PasteClipboard,
        ClearScrollback,
        Quit,
    ]
);

/// OS-appropriate display labels for Switchboard keyboard shortcuts.
///
/// Keeps tooltips, Command Palette items, and status bar hints accurate on both
/// macOS (`⌘…`) and Linux (`Ctrl+Shift+…` / `Alt+…`).
pub mod shortcuts {
    #[cfg(target_os = "macos")]
    pub const NEW_WORKSPACE: &str = "⌘N";
    #[cfg(not(target_os = "macos"))]
    pub const NEW_WORKSPACE: &str = "Ctrl+Shift+N";

    #[cfg(target_os = "macos")]
    pub const NEW_TAB: &str = "⌘T";
    #[cfg(not(target_os = "macos"))]
    pub const NEW_TAB: &str = "Ctrl+Shift+T";

    #[cfg(target_os = "macos")]
    pub const TOGGLE_SIDEBAR: &str = "⌘B";
    #[cfg(not(target_os = "macos"))]
    pub const TOGGLE_SIDEBAR: &str = "Ctrl+Shift+B";

    #[cfg(target_os = "macos")]
    pub const TOGGLE_WORKFLOW_DRAWER: &str = "⌘⇧L";
    #[cfg(not(target_os = "macos"))]
    pub const TOGGLE_WORKFLOW_DRAWER: &str = "Ctrl+Shift+L";

    #[cfg(target_os = "macos")]
    pub const RUN_NEXT_WORKFLOW_STEP: &str = "⌘⇧R";
    #[cfg(not(target_os = "macos"))]
    pub const RUN_NEXT_WORKFLOW_STEP: &str = "Ctrl+Shift+R";

    #[cfg(target_os = "macos")]
    pub const JUMP_TO_UNREAD: &str = "⌘⇧U";
    #[cfg(not(target_os = "macos"))]
    pub const JUMP_TO_UNREAD: &str = "Ctrl+Shift+U";

    #[cfg(target_os = "macos")]
    pub const COMMAND_PALETTE: &str = "⌘P";
    #[cfg(not(target_os = "macos"))]
    pub const COMMAND_PALETTE: &str = "Ctrl+Shift+P";

    #[cfg(target_os = "macos")]
    pub const PREFERENCES: &str = "⌘,";
    #[cfg(not(target_os = "macos"))]
    pub const PREFERENCES: &str = "Ctrl+Shift+,";

    #[cfg(target_os = "macos")]
    pub const CLEAR_SCROLLBACK: &str = "⌘K";
    #[cfg(not(target_os = "macos"))]
    pub const CLEAR_SCROLLBACK: &str = "Ctrl+Shift+K";

    #[cfg(target_os = "macos")]
    pub const STATUS_BAR_HINTS: &str = "⌘P palette · ⌘, prefs · ⌘T tab · ⌘W close · ⌘B sidebar";
    #[cfg(not(target_os = "macos"))]
    pub const STATUS_BAR_HINTS: &str =
        "Ctrl+Shift+P palette · Ctrl+Shift+, prefs · Ctrl+Shift+T tab · Ctrl+Shift+W close · Ctrl+Shift+B sidebar";

    /// Returns the shortcut hint for jumping to the 1-based workspace index (`1..=9`).
    pub fn workspace_number(one_based: usize) -> String {
        #[cfg(target_os = "macos")]
        {
            format!("⌘{one_based}")
        }
        #[cfg(not(target_os = "macos"))]
        {
            format!("Alt+{one_based}")
        }
    }
}

/// Registers Switchboard's global keyboard shortcuts.
///
/// Using `None` as the context makes workspace/tab navigation work even while
/// the terminal has keyboard focus. On macOS this binds `Cmd+*`; on Linux/other
/// Unix desktops it binds `Ctrl+Shift+*` and `Alt+1..9` so terminal control
/// sequences (`Ctrl+C`, `Ctrl+W`, etc.) and desktop Super shortcuts remain free.
pub fn register_keybindings(cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-n", NewWorkspace, None),
        KeyBinding::new("cmd-t", NewTab, None),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("cmd-shift-]", NextTab, None),
        KeyBinding::new("cmd-shift-[", PrevTab, None),
        KeyBinding::new("ctrl-cmd-]", NextWorkspace, None),
        KeyBinding::new("ctrl-cmd-[", PrevWorkspace, None),
        KeyBinding::new("cmd-1", SwitchWorkspace1, None),
        KeyBinding::new("cmd-2", SwitchWorkspace2, None),
        KeyBinding::new("cmd-3", SwitchWorkspace3, None),
        KeyBinding::new("cmd-4", SwitchWorkspace4, None),
        KeyBinding::new("cmd-5", SwitchWorkspace5, None),
        KeyBinding::new("cmd-6", SwitchWorkspace6, None),
        KeyBinding::new("cmd-7", SwitchWorkspace7, None),
        KeyBinding::new("cmd-8", SwitchWorkspace8, None),
        KeyBinding::new("cmd-9", SwitchWorkspace9, None),
        KeyBinding::new("cmd-shift-u", JumpToUnread, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("cmd-shift-l", ToggleWorkflowDrawer, None),
        KeyBinding::new("cmd-shift-r", RunNextWorkflowStep, None),
        KeyBinding::new("cmd-p", ToggleCommandPalette, None),
        KeyBinding::new("cmd-shift-p", ToggleCommandPalette, None),
        KeyBinding::new("cmd-,", TogglePreferences, None),
        KeyBinding::new("cmd-c", CopySelection, None),
        KeyBinding::new("cmd-v", PasteClipboard, None),
        KeyBinding::new("cmd-k", ClearScrollback, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);

    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-shift-n", NewWorkspace, None),
        KeyBinding::new("ctrl-shift-t", NewTab, None),
        KeyBinding::new("ctrl-shift-w", CloseTab, None),
        KeyBinding::new("ctrl-pagedown", NextTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-pageup", PrevTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("ctrl-alt-]", NextWorkspace, None),
        KeyBinding::new("ctrl-alt-[", PrevWorkspace, None),
        KeyBinding::new("alt-1", SwitchWorkspace1, None),
        KeyBinding::new("alt-2", SwitchWorkspace2, None),
        KeyBinding::new("alt-3", SwitchWorkspace3, None),
        KeyBinding::new("alt-4", SwitchWorkspace4, None),
        KeyBinding::new("alt-5", SwitchWorkspace5, None),
        KeyBinding::new("alt-6", SwitchWorkspace6, None),
        KeyBinding::new("alt-7", SwitchWorkspace7, None),
        KeyBinding::new("alt-8", SwitchWorkspace8, None),
        KeyBinding::new("alt-9", SwitchWorkspace9, None),
        KeyBinding::new("ctrl-shift-u", JumpToUnread, None),
        KeyBinding::new("ctrl-shift-b", ToggleSidebar, None),
        KeyBinding::new("ctrl-shift-l", ToggleWorkflowDrawer, None),
        KeyBinding::new("ctrl-shift-r", RunNextWorkflowStep, None),
        KeyBinding::new("ctrl-shift-p", ToggleCommandPalette, None),
        KeyBinding::new("ctrl-shift-,", TogglePreferences, None),
        KeyBinding::new("ctrl-shift-c", CopySelection, None),
        KeyBinding::new("ctrl-shift-v", PasteClipboard, None),
        KeyBinding::new("ctrl-shift-k", ClearScrollback, None),
        KeyBinding::new("ctrl-shift-q", Quit, None),
    ]);
}
