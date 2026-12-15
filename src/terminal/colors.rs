//! Maps `alacritty_terminal` ANSI / 256-color / truecolor values to GPUI `Hsla`.

use alacritty_terminal::vte::ansi::{Color, NamedColor};
use gpui::{Hsla, rgb};

use crate::theme::Theme;

/// Standard 16-color palette harmonized with Switchboard's v2 obsidian-slate,
/// teal-cyan, and electric cobalt icon palette.
const ANSI_16: [u32; 16] = [
    0x18212e, // 0  Black
    0xf26d7d, // 1  Red
    0x6bd49c, // 2  Green
    0xeab05c, // 3  Yellow
    0x74a8f8, // 4  Blue
    0xb197fc, // 5  Magenta
    0x5cd6cc, // 6  Cyan
    0xc8d9ec, // 7  White
    0x50647a, // 8  Bright Black
    0xff8796, // 9  Bright Red
    0x86e6b3, // 10 Bright Green
    0xffc978, // 11 Bright Yellow
    0x8ec0ff, // 12 Bright Blue
    0xc8b2ff, // 13 Bright Magenta
    0x7cebe2, // 14 Bright Cyan
    0xeef6ff, // 15 Bright White
];

/// Converts an `alacritty_terminal` color into a GPUI `Hsla`.
pub fn resolve_color(color: Color, is_foreground: bool) -> Hsla {
    match color {
        Color::Spec(rgb_val) => {
            let packed =
                ((rgb_val.r as u32) << 16) | ((rgb_val.g as u32) << 8) | (rgb_val.b as u32);
            rgb(packed).into()
        }
        Color::Named(named) => resolve_named(named, is_foreground),
        Color::Indexed(idx) => resolve_indexed(idx),
    }
}

fn resolve_named(named: NamedColor, is_foreground: bool) -> Hsla {
    match named {
        NamedColor::Black => rgb(ANSI_16[0]).into(),
        NamedColor::Red => rgb(ANSI_16[1]).into(),
        NamedColor::Green => rgb(ANSI_16[2]).into(),
        NamedColor::Yellow => rgb(ANSI_16[3]).into(),
        NamedColor::Blue => rgb(ANSI_16[4]).into(),
        NamedColor::Magenta => rgb(ANSI_16[5]).into(),
        NamedColor::Cyan => rgb(ANSI_16[6]).into(),
        NamedColor::White => rgb(ANSI_16[7]).into(),
        NamedColor::BrightBlack => rgb(ANSI_16[8]).into(),
        NamedColor::BrightRed => rgb(ANSI_16[9]).into(),
        NamedColor::BrightGreen => rgb(ANSI_16[10]).into(),
        NamedColor::BrightYellow => rgb(ANSI_16[11]).into(),
        NamedColor::BrightBlue => rgb(ANSI_16[12]).into(),
        NamedColor::BrightMagenta => rgb(ANSI_16[13]).into(),
        NamedColor::BrightCyan => rgb(ANSI_16[14]).into(),
        NamedColor::BrightWhite => rgb(ANSI_16[15]).into(),
        NamedColor::Foreground | NamedColor::BrightForeground => Theme::terminal_fg(),
        NamedColor::DimForeground => dim_color(Theme::terminal_fg()),
        NamedColor::Background => Theme::terminal_bg(),
        NamedColor::Cursor => Theme::cursor_bg(),
        NamedColor::DimBlack => dim_color(rgb(ANSI_16[0]).into()),
        NamedColor::DimRed => dim_color(rgb(ANSI_16[1]).into()),
        NamedColor::DimGreen => dim_color(rgb(ANSI_16[2]).into()),
        NamedColor::DimYellow => dim_color(rgb(ANSI_16[3]).into()),
        NamedColor::DimBlue => dim_color(rgb(ANSI_16[4]).into()),
        NamedColor::DimMagenta => dim_color(rgb(ANSI_16[5]).into()),
        NamedColor::DimCyan => dim_color(rgb(ANSI_16[6]).into()),
        NamedColor::DimWhite => dim_color(rgb(ANSI_16[7]).into()),
        #[allow(unreachable_patterns)]
        _ => {
            if is_foreground {
                Theme::terminal_fg()
            } else {
                Theme::terminal_bg()
            }
        }
    }
}

fn resolve_indexed(idx: u8) -> Hsla {
    if idx < 16 {
        return rgb(ANSI_16[idx as usize]).into();
    }
    if idx < 232 {
        // Standard 6×6×6 xterm color cube.
        let c = idx - 16;
        let r_idx = c / 36;
        let g_idx = (c % 36) / 6;
        let b_idx = c % 6;
        let to_u8 = |v: u8| if v == 0 { 0u32 } else { 55 + v as u32 * 40 };
        let packed = (to_u8(r_idx) << 16) | (to_u8(g_idx) << 8) | to_u8(b_idx);
        return rgb(packed).into();
    }
    // 24-step grayscale ramp (232..=255).
    let gray = 8 + (idx as u32 - 232) * 10;
    let packed = (gray << 16) | (gray << 8) | gray;
    rgb(packed).into()
}

pub fn dim_color(mut hsla: Hsla) -> Hsla {
    hsla.a *= 0.65;
    hsla
}
