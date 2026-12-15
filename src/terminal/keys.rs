//! Translates GPUI `KeyDownEvent`s into VT/xterm byte sequences for the PTY.
//!
//! Handling terminal keyboard encoding explicitly ensures Vim, tmux, shell
//! readline (`⌃R`, `⌃A`, `⌥←`, `⌥→`), and AI CLIs all behave predictably.

use alacritty_terminal::term::TermMode;
use gpui::KeyDownEvent;

/// Encodes a GPUI keydown event into bytes to send to the shell PTY.
///
/// Returns `None` for keys that should not emit bytes (for example, app-level
/// `Cmd+...` shortcuts handled by Switchboard itself).
pub fn encode_key_event(event: &KeyDownEvent, mode: TermMode) -> Option<Vec<u8>> {
    let ks = &event.keystroke;

    // Never forward macOS Command shortcuts to the PTY; Switchboard owns Cmd+*.
    if ks.modifiers.platform {
        return None;
    }

    let app_cursor = mode.contains(TermMode::APP_CURSOR);
    let ctrl = ks.modifiers.control;
    let alt = ks.modifiers.alt;
    let shift = ks.modifiers.shift;

    // Modifier parameter used by xterm CSI sequences (e.g. `1;5C` for Ctrl+Right).
    let xterm_mod = 1
        + u8::from(shift)
        + (u8::from(alt) * 2)
        + (u8::from(ctrl) * 4);

    // 1. Named special keys first.
    match ks.key.as_str() {
        "enter" => {
            if alt {
                return Some(vec![0x1b, b'\r']);
            }
            return Some(vec![b'\r']);
        }
        "backspace" => {
            if alt {
                return Some(vec![0x1b, 0x7f]);
            }
            if ctrl {
                return Some(vec![0x08]);
            }
            return Some(vec![0x7f]);
        }
        "tab" => {
            if shift {
                return Some(b"\x1b[Z".to_vec());
            }
            return Some(vec![b'\t']);
        }
        "escape" => return Some(vec![0x1b]),
        "space" => {
            if ctrl {
                return Some(vec![0x00]);
            }
            if alt {
                return Some(vec![0x1b, b' ']);
            }
            return Some(vec![b' ']);
        }
        "up" => return Some(encode_arrow(b'A', xterm_mod, app_cursor)),
        "down" => return Some(encode_arrow(b'B', xterm_mod, app_cursor)),
        "right" => return Some(encode_arrow(b'C', xterm_mod, app_cursor)),
        "left" => return Some(encode_arrow(b'D', xterm_mod, app_cursor)),
        "home" => return Some(encode_arrow(b'H', xterm_mod, app_cursor)),
        "end" => return Some(encode_arrow(b'F', xterm_mod, app_cursor)),
        "delete" => return Some(encode_tilde(3, xterm_mod)),
        "insert" => return Some(encode_tilde(2, xterm_mod)),
        "pageup" => return Some(encode_tilde(5, xterm_mod)),
        "pagedown" => return Some(encode_tilde(6, xterm_mod)),
        "f1" => return Some(encode_fn_ss3(b'P', xterm_mod)),
        "f2" => return Some(encode_fn_ss3(b'Q', xterm_mod)),
        "f3" => return Some(encode_fn_ss3(b'R', xterm_mod)),
        "f4" => return Some(encode_fn_ss3(b'S', xterm_mod)),
        "f5" => return Some(encode_tilde(15, xterm_mod)),
        "f6" => return Some(encode_tilde(17, xterm_mod)),
        "f7" => return Some(encode_tilde(18, xterm_mod)),
        "f8" => return Some(encode_tilde(19, xterm_mod)),
        "f9" => return Some(encode_tilde(20, xterm_mod)),
        "f10" => return Some(encode_tilde(21, xterm_mod)),
        "f11" => return Some(encode_tilde(23, xterm_mod)),
        "f12" => return Some(encode_tilde(24, xterm_mod)),
        _ => {}
    }

    // 2. Control + ASCII key combinations (`⌃C` -> 0x03, `⌃D` -> 0x04, `⌃[` -> ESC, etc.).
    if ctrl {
        if let Some(byte) = encode_ctrl_key(&ks.key) {
            return if alt {
                Some(vec![0x1b, byte])
            } else {
                Some(vec![byte])
            };
        }
    }

    // 3. Alt/Option + key sends Meta (`ESC <char>`) for shell word jumps (`⌥b`, `⌥f`, `⌥d`).
    if alt {
        if let Some(ch) = ks.key_char.as_deref().filter(|s| !s.is_empty()) {
            let mut out = vec![0x1b];
            out.extend_from_slice(ch.as_bytes());
            return Some(out);
        }
        if ks.key.len() == 1 {
            let mut out = vec![0x1b];
            out.extend_from_slice(ks.key.as_bytes());
            return Some(out);
        }
    }

    // 4. Normal printable text (respects Shift, keyboard layout, symbols).
    if let Some(ch) = ks.key_char.as_deref().filter(|s| !s.is_empty()) {
        return Some(ch.as_bytes().to_vec());
    }

    None
}

fn encode_arrow(code: u8, xterm_mod: u8, app_cursor: bool) -> Vec<u8> {
    if xterm_mod > 1 {
        format!("\x1b[1;{xterm_mod}{}", code as char).into_bytes()
    } else if app_cursor {
        vec![0x1b, b'O', code]
    } else {
        vec![0x1b, b'[', code]
    }
}

fn encode_fn_ss3(code: u8, xterm_mod: u8) -> Vec<u8> {
    if xterm_mod > 1 {
        format!("\x1b[1;{xterm_mod}{}", code as char).into_bytes()
    } else {
        vec![0x1b, b'O', code]
    }
}

fn encode_tilde(num: u8, xterm_mod: u8) -> Vec<u8> {
    if xterm_mod > 1 {
        format!("\x1b[{num};{xterm_mod}~").into_bytes()
    } else {
        format!("\x1b[{num}~").into_bytes()
    }
}

fn encode_ctrl_key(key: &str) -> Option<u8> {
    match key {
        "@" | "2" => Some(0x00),
        "[" => Some(0x1b),
        "\\" => Some(0x1c),
        "]" => Some(0x1d),
        "^" | "6" => Some(0x1e),
        "_" | "-" | "/" => Some(0x1f),
        s if s.len() == 1 => {
            let b = s.as_bytes()[0].to_ascii_lowercase();
            if b.is_ascii_lowercase() {
                Some(b - b'a' + 1)
            } else {
                None
            }
        }
        _ => None,
    }
}
