# Switchboard

A calm, GPU-accelerated native terminal workspace app built in **Pure Rust** (`GPUI` + `alacritty_terminal` + `portable-pty`).

Switchboard enforces one simple layout rule: **workspaces in the sidebar, tabs across the top, zero split-pane clutter**.

---

## Features

- **Workspaces & Tabbed Terminals**: Organize shells into color-coded workspaces in a collapsible left sidebar and switch between full-bleed terminal tabs across the top. Every tab keeps its underlying PTY and scrollback live in memory while you switch.
- **GPU-Accelerated Terminal Rendering**: Powered by `gpui` (Metal on macOS, Vulkan on Linux) and `alacritty_terminal` for crisp monospace rendering, 256-color / truecolor support, mouse selection, scrollback, and clipboard copy/paste.
- **Drag-and-Drop & Inline Rename**: Reorder workspaces and tabs by dragging (including moving tabs between workspaces), and double-click any workspace or tab to rename it inline.
- **Session & Coding-Agent Persistence**: Automatically saves workspaces, tabs, custom titles, and working directories to `session.json` (atomically written) and restores them on relaunch. If a tab is running an interactive coding agent (`agy`, `claude`, `codex`, or `gemini`), Switchboard detects it and automatically resumes the session on reload.
- **Agent & Terminal Notifications**: Streams raw PTY output through an OSC/BEL scanner (`OSC 7` CWD, `OSC 9` / `99` / `777` notifications, and `BEL`) to surface unread badges on inactive workspaces and tabs, with one-shortcut jump (`⌘⇧U`) to the latest alert.
- **Native macOS `.app` Bundling**: Includes a helper script (`Scripts/bundle-macos.sh`) to generate `AppIcon.icns` from `assets/AppIcon.png` and package a standalone `Switchboard.app` with native menus, Dock icon, and `⌘` shortcuts.

---

## Keyboard Shortcuts (macOS)

| Shortcut | Action |
| :--- | :--- |
| `⌘N` | New Workspace |
| `⌘T` | New Terminal Tab in active workspace |
| `⌘W` | Close active Terminal Tab |
| `⌘1` – `⌘9` | Jump to Workspace 1–9 |
| `⌃⌘[` / `⌃⌘]` | Previous / Next Workspace |
| `⌘⇧[` / `⌘⇧]` | Previous / Next Tab |
| `⌘⇧U` | Jump to latest unread notification |
| `⌘B` | Toggle Workspace Sidebar |
| `⌘C` / `⌘V` | Copy selection / Paste clipboard |
| `⌘K` | Clear terminal scrollback |
| `⌘Q` | Quit Switchboard |

---

## Getting Started

### Prerequisites

- **Rust** (Edition 2024 / `cargo`)
- **macOS**: Xcode Command Line Tools (GPUI uses Metal with runtime shaders enabled)

### Run in Development

```bash
cargo run
```

### Build & Launch as a macOS `.app` Bundle

Bundling as `Switchboard.app` enables native macOS activation, Dock icon, menu bar integration, and clean `⌘` shortcut handling:

```bash
# Debug bundle (fast iteration)
./Scripts/bundle-macos.sh
open Switchboard.app

# Release bundle (optimized)
./Scripts/bundle-macos.sh release
open Switchboard.app
```

### Run Tests

```bash
cargo test
```

---

## Session Persistence

Switchboard stores session state in the standard OS application data directory via the `directories` crate:

- **macOS**: `~/Library/Application Support/dev.switchboard.Switchboard/session.json`
- **Linux**: `~/.local/share/switchboard/session.json`

Working directories are tracked via `OSC 7` escape sequences with an OS-level fallback (`lsof` on macOS, `/proc/<pid>/cwd` on Linux). Active interactive CLI agent sessions (`agy`, `claude`, `codex`, `gemini`) are detected from the shell's process tree and saved as resume commands so your agent conversations pick right back up after a reload.

---

## Project Structure

```text
switchboard/
├── Cargo.toml
├── assets/
│   └── AppIcon.png            # Source app icon (converted to .icns during bundling)
├── Scripts/
│   └── bundle-macos.sh        # Builds binary, generates AppIcon.icns, creates Switchboard.app
└── src/
    ├── main.rs                # GPUI app bootstrap, native menus, window creation
    ├── actions.rs             # GPUI keyboard action definitions & bindings
    ├── theme.rs               # Color palette & UI styling tokens
    ├── models/
    │   ├── workspace.rs       # Workspace, WorkspaceId, WorkspaceColor
    │   └── tab.rs             # TabMetadata, TabId, compact CWD formatting
    ├── terminal/
    │   ├── session.rs         # portable-pty lifecycle, alacritty_terminal grid, input writer
    │   ├── osc.rs             # Streaming byte-level OSC 7/9/99/777 & BEL scanner
    │   ├── keys.rs            # Key event to VT escape sequence translation
    │   ├── colors.rs          # Terminal ANSI / 256 / truecolor palette mapping
    │   └── view.rs            # GPUI TerminalView (rendering, selection, scroll, mouse)
    ├── services/
    │   ├── persistence.rs     # Atomic JSON save/load for session.json
    │   └── platform.rs        # OS-specific CWD lookup & coding-agent resume detection
    └── ui/
        ├── main_window.rs     # Root window state, drag-and-drop, rename, event loop
        ├── sidebar.rs         # Workspace list, unread alerts, shortcut hints
        ├── tab_bar.rs         # Top tab strip & sidebar toggle
        ├── status_bar.rs      # Bottom strip (workspace, CWD, grid size, alerts)
        └── tooltip.rs         # Hover tooltips with shortcut badges
```

---

## Roadmap

Planned features next up for Switchboard:

- **Workspace Groups & Identity**: Collapsible named sidebar sections and custom workspace color/icon picker.
- **Per-Tab Workflow & Checklist Drawer (`⌘⇧L`)**: Collapsible right-hand rail per tab with checkable & runnable steps, Paste Only vs. Run Immediately modes, `⌘⇧R` run-next-step, tab progress pills, and reusable templates (`templates.json`).
- **Live Context Badges**: Background Git branch/dirty status (`main*`) and active listening TCP ports (`:3000`, `:8080`) per workspace.
- **Desktop Notifications & Shell Integration**: Native OS notifications when unfocused and a `shell-integration.zsh` hook for command-done alerts.
- **Command Palette & Preferences**: Fuzzy workspace/tab/template switcher, `preferences.json` UI (font, theme, default shell), `⌘+Click` URL opening, and busy-tab close confirmation.
