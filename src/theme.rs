//! Visual design tokens and selectable color themes for Switchboard.
//!
//! Colors are expressed in GPUI's `Hsla` color space via `rgb(0xRRGGBB).into()`
//! so every surface, border, and ANSI cell uses one cohesive palette.
//!
//! The active [`ThemePreset`] is stored in an atomic global so changing themes
//! in Preferences updates every UI surface and terminal view immediately.

use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{Hsla, rgb, rgba};
use serde::{Deserialize, Serialize};

/// Curated UI and terminal color themes available in Switchboard Preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemePreset {
    /// Default obsidian-slate surfaces with luminous teal-cyan and cobalt accents.
    #[default]
    Obsidian,
    /// Cool polar-night blues and frost cyan accents.
    Nord,
    /// Deep indigo night surfaces with electric blue and lavender accents.
    TokyoNight,
    /// Warm dark mocha surfaces with soft sky and mauve accents.
    Catppuccin,
    /// Crisp light slate surfaces for bright environments.
    Daylight,
}

impl ThemePreset {
    /// All available theme presets in display order.
    pub const ALL: &'static [ThemePreset] = &[
        ThemePreset::Obsidian,
        ThemePreset::Nord,
        ThemePreset::TokyoNight,
        ThemePreset::Catppuccin,
        ThemePreset::Daylight,
    ];

    /// Human-readable display label for the theme picker.
    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::Obsidian => "Obsidian",
            ThemePreset::Nord => "Nord",
            ThemePreset::TokyoNight => "Tokyo Night",
            ThemePreset::Catppuccin => "Catppuccin",
            ThemePreset::Daylight => "Daylight",
        }
    }

    /// Preview swatch color representing this theme's signature accent.
    pub fn preview_swatch(self) -> Hsla {
        rgb(palette_for(self).accent).into()
    }

    /// Preview background color representing this theme's terminal canvas.
    pub fn preview_bg(self) -> Hsla {
        rgb(palette_for(self).terminal_bg).into()
    }

    fn to_u8(self) -> u8 {
        match self {
            ThemePreset::Obsidian => 0,
            ThemePreset::Nord => 1,
            ThemePreset::TokyoNight => 2,
            ThemePreset::Catppuccin => 3,
            ThemePreset::Daylight => 4,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => ThemePreset::Nord,
            2 => ThemePreset::TokyoNight,
            3 => ThemePreset::Catppuccin,
            4 => ThemePreset::Daylight,
            _ => ThemePreset::Obsidian,
        }
    }
}

struct Palette {
    sidebar_bg: u32,
    chrome_bg: u32,
    terminal_bg: u32,
    surface_active: u32,
    surface_hover: u32,
    border: u32,
    text_primary: u32,
    text_secondary: u32,
    text_muted: u32,
    accent: u32,
    alert: u32,
    danger: u32,
    selection_bg: u32,
    cursor_bg: u32,
    terminal_fg: u32,
    ansi_16: [u32; 16],
}

const OBSIDIAN: Palette = Palette {
    sidebar_bg: 0x0d121a,
    chrome_bg: 0x131a26,
    terminal_bg: 0x0f151f,
    surface_active: 0x1c2738,
    surface_hover: 0x17202e,
    border: 0x243244,
    text_primary: 0xe4f0fc,
    text_secondary: 0x8fa8c2,
    text_muted: 0x586d84,
    accent: 0x5cd6cc,
    alert: 0xeab05c,
    danger: 0xf26d7d,
    selection_bg: 0x30588c66,
    cursor_bg: 0x74a8f8,
    terminal_fg: 0xdce8f5,
    ansi_16: [
        0x18212e, 0xf26d7d, 0x6bd49c, 0xeab05c, 0x74a8f8, 0xb197fc, 0x5cd6cc, 0xc8d9ec,
        0x50647a, 0xff8796, 0x86e6b3, 0xffc978, 0x8ec0ff, 0xc8b2ff, 0x7cebe2, 0xeef6ff,
    ],
};

const NORD: Palette = Palette {
    sidebar_bg: 0x242933,
    chrome_bg: 0x2e3440,
    terminal_bg: 0x272c36,
    surface_active: 0x3b4252,
    surface_hover: 0x333a48,
    border: 0x434c5e,
    text_primary: 0xeceff4,
    text_secondary: 0xd8dee9,
    text_muted: 0x7b88a1,
    accent: 0x88c0d0,
    alert: 0xebcb8b,
    danger: 0xbf616a,
    selection_bg: 0x4c566a88,
    cursor_bg: 0x88c0d0,
    terminal_fg: 0xe5e9f0,
    ansi_16: [
        0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
        0x4c566a, 0xd06f79, 0xb1d196, 0xf0d399, 0x88c0d0, 0xc895bf, 0x93ccdc, 0xeceff4,
    ],
};

const TOKYO_NIGHT: Palette = Palette {
    sidebar_bg: 0x16161e,
    chrome_bg: 0x1a1b26,
    terminal_bg: 0x181924,
    surface_active: 0x282e44,
    surface_hover: 0x222638,
    border: 0x2f354d,
    text_primary: 0xc0caf5,
    text_secondary: 0x9aa5ce,
    text_muted: 0x565f89,
    accent: 0x7aa2f7,
    alert: 0xe0af68,
    danger: 0xf7768e,
    selection_bg: 0x33467c80,
    cursor_bg: 0x7aa2f7,
    terminal_fg: 0xc0caf5,
    ansi_16: [
        0x15161e, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6,
        0x414868, 0xff899d, 0x9fe044, 0xfaba4a, 0x8db0ff, 0xc7a9ff, 0xa4daff, 0xc0caf5,
    ],
};

const CATPPUCCIN: Palette = Palette {
    sidebar_bg: 0x181825,
    chrome_bg: 0x1e1e2e,
    terminal_bg: 0x1b1b29,
    surface_active: 0x313244,
    surface_hover: 0x27273a,
    border: 0x3b3d52,
    text_primary: 0xcdd6f4,
    text_secondary: 0xa6adc8,
    text_muted: 0x6c7086,
    accent: 0x94e2d5,
    alert: 0xf9e2af,
    danger: 0xf38ba8,
    selection_bg: 0x585b7080,
    cursor_bg: 0xf5e0dc,
    terminal_fg: 0xcdd6f4,
    ansi_16: [
        0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de,
        0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8,
    ],
};

const DAYLIGHT: Palette = Palette {
    sidebar_bg: 0xeaf0f6,
    chrome_bg: 0xf2f6fa,
    terminal_bg: 0xf9fbfd,
    surface_active: 0xdce6f2,
    surface_hover: 0xe5edf6,
    border: 0xcbd7e4,
    text_primary: 0x162230,
    text_secondary: 0x475a70,
    text_muted: 0x75889e,
    accent: 0x0d8a82,
    alert: 0xb7720e,
    danger: 0xc8374b,
    selection_bg: 0x3b82f644,
    cursor_bg: 0x2563eb,
    terminal_fg: 0x1a2634,
    ansi_16: [
        0x243140, 0xc8374b, 0x1f8a52, 0xa66a0c, 0x2563eb, 0x7c3aed, 0x0d8a82, 0x64748b,
        0x475569, 0xdc2626, 0x16a34a, 0xca8a04, 0x3b82f6, 0x9333ea, 0x0891b2, 0x0f172a,
    ],
};

static ACTIVE_THEME: AtomicU8 = AtomicU8::new(0);

fn palette_for(preset: ThemePreset) -> &'static Palette {
    match preset {
        ThemePreset::Obsidian => &OBSIDIAN,
        ThemePreset::Nord => &NORD,
        ThemePreset::TokyoNight => &TOKYO_NIGHT,
        ThemePreset::Catppuccin => &CATPPUCCIN,
        ThemePreset::Daylight => &DAYLIGHT,
    }
}

fn active_palette() -> &'static Palette {
    palette_for(Theme::preset())
}

/// Core UI chrome and terminal color tokens resolved from the active [`ThemePreset`].
pub struct Theme;

impl Theme {
    /// Updates the active theme preset globally.
    pub fn set_preset(preset: ThemePreset) {
        ACTIVE_THEME.store(preset.to_u8(), Ordering::Relaxed);
    }

    /// Returns the currently active theme preset.
    pub fn preset() -> ThemePreset {
        ThemePreset::from_u8(ACTIVE_THEME.load(Ordering::Relaxed))
    }

    /// Standard 16-color ANSI palette harmonized with the active theme.
    pub fn ansi_16() -> &'static [u32; 16] {
        &active_palette().ansi_16
    }

    /// Deepest background for the left workspace sidebar.
    pub fn sidebar_bg() -> Hsla {
        rgb(active_palette().sidebar_bg).into()
    }

    /// Background for the top tab bar and bottom status bar.
    pub fn chrome_bg() -> Hsla {
        rgb(active_palette().chrome_bg).into()
    }

    /// Main terminal viewport background.
    pub fn terminal_bg() -> Hsla {
        rgb(active_palette().terminal_bg).into()
    }

    /// Subtle elevated fill for active tabs and hovered rows.
    pub fn surface_active() -> Hsla {
        rgb(active_palette().surface_active).into()
    }

    /// Subtle hover fill for interactive items.
    pub fn surface_hover() -> Hsla {
        rgb(active_palette().surface_hover).into()
    }

    /// Hairline divider / border color.
    pub fn border() -> Hsla {
        rgb(active_palette().border).into()
    }

    /// Primary crisp foreground text.
    pub fn text_primary() -> Hsla {
        rgb(active_palette().text_primary).into()
    }

    /// Secondary muted text (inactive tabs, paths).
    pub fn text_secondary() -> Hsla {
        rgb(active_palette().text_secondary).into()
    }

    /// Subtle tertiary text (shortcut hints, empty-state copy).
    pub fn text_muted() -> Hsla {
        rgb(active_palette().text_muted).into()
    }

    /// Primary accent (focus highlight, active indicator).
    pub fn accent() -> Hsla {
        rgb(active_palette().accent).into()
    }

    /// Notification / agent alert ring color.
    pub fn alert() -> Hsla {
        rgb(active_palette().alert).into()
    }

    /// Destructive hover color for close buttons.
    pub fn danger() -> Hsla {
        rgb(active_palette().danger).into()
    }

    /// Terminal text selection overlay.
    pub fn selection_bg() -> Hsla {
        rgba(active_palette().selection_bg).into()
    }

    /// Terminal cursor fill.
    pub fn cursor_bg() -> Hsla {
        rgb(active_palette().cursor_bg).into()
    }

    /// Default terminal text foreground.
    pub fn terminal_fg() -> Hsla {
        rgb(active_palette().terminal_fg).into()
    }
}
