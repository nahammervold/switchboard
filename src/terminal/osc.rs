//! Streaming byte-level scanner for OSC (Operating System Command) sequences and BEL.
//!
//! Why a custom scanner alongside `alacritty_terminal`?
//! `alacritty_terminal` handles standard terminal titles (`OSC 0/2`) and bells,
//! while AI coding agents (Claude Code, Codex, Ghostty-compatible tools) and
//! shell hooks emit `OSC 7` (working directory), `OSC 9`, `OSC 99`, and `OSC 777`
//! notifications. Tapping the raw PTY stream with a tiny state machine lets us
//! detect all of them even when a sequence is split across two `read()` buffers.

use std::path::PathBuf;

/// Events extracted directly from the PTY output stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OscEvent {
    /// Working directory reported via `OSC 7 ; file://host/path ST`.
    Cwd(PathBuf),
    /// User/agent notification via `OSC 9`, `OSC 99`, or `OSC 777`.
    Notification(String),
    /// Standalone terminal bell (`\x07`) outside of an OSC terminator.
    Bell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    OscPayload,
    OscEscape,
}

/// Stateful scanner fed raw byte chunks from the PTY reader thread.
pub struct OscScanner {
    state: State,
    buffer: Vec<u8>,
}

const MAX_OSC_BYTES: usize = 4096;

impl OscScanner {
    pub fn new() -> Self {
        Self {
            state: State::Ground,
            buffer: Vec::with_capacity(256),
        }
    }

    /// Scans `chunk` and returns any OSC/BEL events completed within it.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<OscEvent> {
        let mut events = Vec::new();

        for &byte in chunk {
            match self.state {
                State::Ground => match byte {
                    0x1b => self.state = State::Escape,
                    0x07 => events.push(OscEvent::Bell),
                    _ => {}
                },
                State::Escape => {
                    if byte == b']' {
                        self.buffer.clear();
                        self.state = State::OscPayload;
                    } else if byte == 0x1b {
                        self.state = State::Escape;
                    } else {
                        self.state = State::Ground;
                    }
                }
                State::OscPayload => match byte {
                    // BEL terminates an OSC sequence (do NOT emit a standalone Bell).
                    0x07 => {
                        if let Some(evt) = parse_osc_payload(&self.buffer) {
                            events.push(evt);
                        }
                        self.buffer.clear();
                        self.state = State::Ground;
                    }
                    // ESC may start ST (`ESC \`).
                    0x1b => self.state = State::OscEscape,
                    _ => {
                        if self.buffer.len() < MAX_OSC_BYTES {
                            self.buffer.push(byte);
                        }
                    }
                },
                State::OscEscape => {
                    if byte == b'\\' {
                        if let Some(evt) = parse_osc_payload(&self.buffer) {
                            events.push(evt);
                        }
                        self.buffer.clear();
                        self.state = State::Ground;
                    } else if byte == b']' {
                        // Abandoned previous OSC and started a new one.
                        self.buffer.clear();
                        self.state = State::OscPayload;
                    } else {
                        self.buffer.clear();
                        self.state = State::Ground;
                    }
                }
            }
        }

        events
    }
}

impl Default for OscScanner {
    fn default() -> Self {
        Self::new()
    }
}

/// Parses an OSC payload of the form `<code>;<rest>`.
fn parse_osc_payload(raw: &[u8]) -> Option<OscEvent> {
    let text = std::str::from_utf8(raw).ok()?;
    let (code, rest) = text.split_once(';')?;

    match code {
        // OSC 7: Current working directory (`file://hostname/path/to/dir`)
        "7" => parse_osc7_path(rest).map(OscEvent::Cwd),

        // OSC 9: iTerm2 / ConEmu notification (`9;message`)
        // Ignore progress sub-sequences (`9;4;...`) used by Windows Terminal / Ghostty progress bars.
        "9" => {
            if rest.starts_with("4;") {
                return None;
            }
            let msg = rest.trim();
            if msg.is_empty() {
                None
            } else {
                Some(OscEvent::Notification(msg.to_string()))
            }
        }

        // OSC 99: Kitty notification protocol (`99;<metadata>;<payload>`)
        "99" => {
            let body = rest.split_once(';').map(|(_, body)| body).unwrap_or(rest).trim();
            if body.is_empty() {
                None
            } else {
                Some(OscEvent::Notification(body.to_string()))
            }
        }

        // OSC 777: rxvt-unicode / Ghostty / cmux notification (`777;notify;<title>;<body>`)
        "777" => {
            let mut parts = rest.splitn(3, ';');
            let kind = parts.next()?;
            if kind != "notify" {
                return None;
            }
            let title = parts.next().unwrap_or("").trim();
            let body = parts.next().unwrap_or("").trim();
            let combined = match (title.is_empty(), body.is_empty()) {
                (false, false) => format!("{title}: {body}"),
                (false, true) => title.to_string(),
                (true, false) => body.to_string(),
                (true, true) => return None,
            };
            Some(OscEvent::Notification(combined))
        }

        _ => None,
    }
}

/// Extracts a local filesystem path from an `OSC 7` `file://host/path` URI.
fn parse_osc7_path(uri: &str) -> Option<PathBuf> {
    let without_scheme = uri.strip_prefix("file://")?;
    // Skip hostname up to the first `/` (handles both `file://localhost/Users/...` and `file:///Users/...`).
    let path_start = without_scheme.find('/')?;
    let encoded_path = &without_scheme[path_start..];
    let decoded = percent_decode(encoded_path);
    if decoded.is_empty() {
        None
    } else {
        Some(PathBuf::from(decoded))
    }
}

/// Minimal percent-decoder for file URIs (e.g., `%20` -> space).
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }

    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_osc7_with_percent_encoding() {
        let mut scanner = OscScanner::new();
        let events = scanner.feed(b"\x1b]7;file://macbook.local/Users/nick/My%20Projects/app\x07");
        assert_eq!(
            events,
            vec![OscEvent::Cwd(PathBuf::from("/Users/nick/My Projects/app"))]
        );
    }

    #[test]
    fn parses_osc9_split_across_chunks() {
        let mut scanner = OscScanner::new();
        assert!(scanner.feed(b"hello \x1b]9;Build ").is_empty());
        let events = scanner.feed(b"finished!\x1b\\world");
        assert_eq!(
            events,
            vec![OscEvent::Notification("Build finished!".to_string())]
        );
    }

    #[test]
    fn parses_osc777_notify_and_ignores_osc9_progress() {
        let mut scanner = OscScanner::new();
        let events = scanner.feed(
            b"\x1b]9;4;1;50\x07\x1b]777;notify;Claude Code;Needs your input\x07",
        );
        assert_eq!(
            events,
            vec![OscEvent::Notification(
                "Claude Code: Needs your input".to_string()
            )]
        );
    }

    #[test]
    fn emits_standalone_bell_but_not_osc_terminator_bell() {
        let mut scanner = OscScanner::new();
        let events = scanner.feed(b"\x07\x1b]9;Done\x07");
        assert_eq!(
            events,
            vec![
                OscEvent::Bell,
                OscEvent::Notification("Done".to_string()),
            ]
        );
    }
}
