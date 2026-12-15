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

/// Registers Switchboard's global keyboard shortcuts.
///
/// Using `None` as the context makes workspace/tab navigation work even while
/// the terminal has keyboard focus.
pub fn register_keybindings(cx: &mut App) {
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
}
