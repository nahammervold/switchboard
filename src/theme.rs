//! Visual design tokens for Switchboard.
//!
//! Colors are expressed in GPUI's `Hsla` color space via `rgb(0xRRGGBB).into()`
//! so every surface, border, and ANSI cell uses one cohesive palette.

use gpui::{Hsla, rgb, rgba};

/// Core UI chrome colors — obsidian-slate surfaces with teal-cyan and cobalt accents
/// derived from the Switchboard v2 app icon.
pub struct Theme;

impl Theme {
    /// Deepest background for the left workspace sidebar.
    pub fn sidebar_bg() -> Hsla {
        rgb(0x0d121a).into()
    }

    /// Background for the top tab bar and bottom status bar.
    pub fn chrome_bg() -> Hsla {
        rgb(0x131a26).into()
    }

    /// Main terminal viewport background.
    pub fn terminal_bg() -> Hsla {
        rgb(0x0f151f).into()
    }

    /// Subtle elevated fill for active tabs and hovered rows.
    pub fn surface_active() -> Hsla {
        rgb(0x1c2738).into()
    }

    /// Subtle hover fill for interactive items.
    pub fn surface_hover() -> Hsla {
        rgb(0x17202e).into()
    }

    /// Hairline divider / border color.
    pub fn border() -> Hsla {
        rgb(0x243244).into()
    }

    /// Primary crisp foreground text.
    pub fn text_primary() -> Hsla {
        rgb(0xe4f0fc).into()
    }

    /// Secondary muted text (inactive tabs, paths).
    pub fn text_secondary() -> Hsla {
        rgb(0x8fa8c2).into()
    }

    /// Subtle tertiary text (shortcut hints, empty-state copy).
    pub fn text_muted() -> Hsla {
        rgb(0x586d84).into()
    }

    /// Primary accent (focus highlight, active indicator — luminous teal-cyan).
    pub fn accent() -> Hsla {
        rgb(0x5cd6cc).into()
    }

    /// Notification / agent alert ring color (warm metallic amber).
    pub fn alert() -> Hsla {
        rgb(0xeab05c).into()
    }

    /// Destructive hover color for close buttons.
    pub fn danger() -> Hsla {
        rgb(0xf26d7d).into()
    }

    /// Terminal text selection overlay (translucent steel-cobalt).
    pub fn selection_bg() -> Hsla {
        rgba(0x30588c66).into()
    }

    /// Terminal cursor fill (electric sky-cobalt).
    pub fn cursor_bg() -> Hsla {
        rgb(0x74a8f8).into()
    }

    /// Default terminal text foreground.
    pub fn terminal_fg() -> Hsla {
        rgb(0xdce8f5).into()
    }
}
