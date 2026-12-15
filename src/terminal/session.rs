//! Owns a single live shell PTY and its `alacritty_terminal::Term` state machine.
//!
//! Architecture note (useful when reading Rust concurrency):
//! - `term` is wrapped in `Arc<FairMutex<Term<...>>>` so the background PTY reader
//!   thread can mutate the terminal grid while the GPUI UI thread locks it briefly
//!   to paint each frame.
//! - `writer` is wrapped in `Arc<Mutex<Box<dyn Write + Send>>>` so both user keystrokes
//!   and automatic terminal query responses (like `CSI 6 n` cursor position replies)
//!   can write safely to the shell.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use alacritty_terminal::event::{Event as AlacrittyEvent, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use parking_lot::Mutex;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::models::TabId;
use crate::terminal::osc::{OscEvent, OscScanner};

/// High-level events emitted by a `TerminalSession` to the UI layer.
#[derive(Debug, Clone)]
pub enum TerminalEvent {
    /// Terminal grid contents changed; redraw the view.
    Wakeup(TabId),
    /// Shell or program updated its window title (`OSC 0` / `OSC 2`).
    TitleChanged(TabId, String),
    /// Shell reported a new working directory (`OSC 7`).
    CwdChanged(TabId, PathBuf),
    /// Agent or CLI emitted a notification (`OSC 9` / `99` / `777`).
    Notification(TabId, String),
    /// Standalone terminal bell (`\x07`).
    Bell(TabId),
    /// The shell process exited.
    Exited(TabId),
}

/// Simple `Dimensions` adapter required by `alacritty_terminal::Term`.
#[derive(Debug, Clone, Copy)]
pub struct GridSize {
    pub cols: usize,
    pub rows: usize,
}

impl GridSize {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols: cols.max(2),
            rows: rows.max(1),
        }
    }
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

/// Bridges `alacritty_terminal` internal callbacks to Switchboard's channel & PTY writer.
#[derive(Clone)]
pub struct TermEventProxy {
    tab_id: TabId,
    events_tx: flume::Sender<TerminalEvent>,
    pty_writer: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl EventListener for TermEventProxy {
    fn send_event(&self, event: AlacrittyEvent) {
        match event {
            AlacrittyEvent::Wakeup => {
                let _ = self.events_tx.send(TerminalEvent::Wakeup(self.tab_id));
            }
            AlacrittyEvent::Title(title) => {
                let _ = self
                    .events_tx
                    .send(TerminalEvent::TitleChanged(self.tab_id, title));
            }
            AlacrittyEvent::ResetTitle => {
                let _ = self
                    .events_tx
                    .send(TerminalEvent::TitleChanged(self.tab_id, default_shell_name()));
            }
            AlacrittyEvent::PtyWrite(reply) => {
                // Important: programs like zsh, vim, and Claude Code query cursor position
                // or device attributes and wait for this reply on stdin.
                let mut writer = self.pty_writer.lock();
                let _ = writer.write_all(reply.as_bytes());
                let _ = writer.flush();
            }
            AlacrittyEvent::Exit | AlacrittyEvent::ChildExit(_) => {
                let _ = self.events_tx.send(TerminalEvent::Exited(self.tab_id));
            }
            _ => {}
        }
    }
}

/// A live terminal session combining a native PTY and an `alacritty_terminal` instance.
pub struct TerminalSession {
    pub tab_id: TabId,
    term: Arc<FairMutex<Term<TermEventProxy>>>,
    pty_master: Mutex<Box<dyn MasterPty + Send>>,
    pty_writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Mutex<Box<dyn Child + Send>>,
    size: Mutex<GridSize>,
}

impl TerminalSession {
    /// Spawns a new interactive login shell in `cwd` (falling back to `$HOME`).
    pub fn spawn(
        tab_id: TabId,
        cwd: Option<PathBuf>,
        initial_cols: usize,
        initial_rows: usize,
        events_tx: flume::Sender<TerminalEvent>,
    ) -> Result<Self, String> {
        let grid_size = GridSize::new(initial_cols, initial_rows);
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: grid_size.rows as u16,
                cols: grid_size.cols as u16,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Failed to open PTY: {e}"))?;

        let shell = detect_shell();
        let mut cmd = CommandBuilder::new(&shell);
        // Spawn as a login shell on Unix so PATH, Homebrew, and user rc files load cleanly.
        #[cfg(unix)]
        cmd.arg("-l");

        let start_dir = cwd
            .filter(|p| p.is_dir())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
        if let Some(dir) = start_dir {
            cmd.cwd(dir);
        }

        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Switchboard");

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Failed to spawn shell '{shell}': {e}"))?;
        // Close the slave FD in the parent process so EOF fires cleanly when the shell exits.
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("Failed to clone PTY reader: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("Failed to take PTY writer: {e}"))?;
        let pty_writer = Arc::new(Mutex::new(writer));

        let proxy = TermEventProxy {
            tab_id,
            events_tx: events_tx.clone(),
            pty_writer: Arc::clone(&pty_writer),
        };

        let mut config = Config::default();
        config.scrolling_history = 10_000;
        let term = Arc::new(FairMutex::new(Term::new(config, &grid_size, proxy)));

        // Dedicated background thread: reads raw PTY bytes, taps OSC/BEL, feeds VT parser.
        let term_for_thread = Arc::clone(&term);
        thread::Builder::new()
            .name(format!("pty-reader-{}", tab_id.0))
            .spawn(move || {
                let mut parser: Processor = Processor::new();
                let mut osc_scanner = OscScanner::new();
                let mut buf = [0u8; 8192];

                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => {
                            let _ = events_tx.send(TerminalEvent::Exited(tab_id));
                            break;
                        }
                        Ok(n) => {
                            let bytes = &buf[..n];

                            for osc_evt in osc_scanner.feed(bytes) {
                                match osc_evt {
                                    OscEvent::Cwd(path) => {
                                        let _ = events_tx
                                            .send(TerminalEvent::CwdChanged(tab_id, path));
                                    }
                                    OscEvent::Notification(msg) => {
                                        let _ = events_tx
                                            .send(TerminalEvent::Notification(tab_id, msg));
                                    }
                                    OscEvent::Bell => {
                                        let _ = events_tx.send(TerminalEvent::Bell(tab_id));
                                    }
                                }
                            }

                            {
                                let mut term_guard = term_for_thread.lock();
                                parser.advance(&mut *term_guard, bytes);
                            }

                            let _ = events_tx.send(TerminalEvent::Wakeup(tab_id));
                        }
                        Err(_) => {
                            let _ = events_tx.send(TerminalEvent::Exited(tab_id));
                            break;
                        }
                    }
                }
            })
            .map_err(|e| format!("Failed to spawn PTY reader thread: {e}"))?;

        Ok(Self {
            tab_id,
            term,
            pty_master: Mutex::new(pair.master),
            pty_writer,
            child: Mutex::new(child),
            size: Mutex::new(grid_size),
        })
    }

    /// Returns the OS process ID of the shell running in this PTY, if available.
    pub fn child_pid(&self) -> Option<u32> {
        self.child.lock().process_id()
    }

    /// Returns a shared handle to the locked `Term` grid for GPU rendering.
    pub fn term(&self) -> &Arc<FairMutex<Term<TermEventProxy>>> {
        &self.term
    }

    /// Returns the current terminal dimensions `(cols, rows)`.
    pub fn dimensions(&self) -> (usize, usize) {
        let s = *self.size.lock();
        (s.cols, s.rows)
    }

    /// Returns the active `TermMode` flags (e.g., `APP_CURSOR`, `BRACKETED_PASTE`).
    pub fn mode(&self) -> TermMode {
        *self.term.lock().mode()
    }

    /// Writes raw bytes (keystrokes or pasted text) to the PTY.
    pub fn write_bytes(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // Any typing snaps the viewport back to the live bottom prompt.
        {
            let mut term = self.term.lock();
            if term.grid().display_offset() > 0 {
                term.scroll_display(Scroll::Bottom);
            }
        }
        let mut writer = self.pty_writer.lock();
        let _ = writer.write_all(bytes);
        let _ = writer.flush();
    }

    /// Pastes text into the terminal, respecting bracketed-paste mode when enabled.
    pub fn paste_text(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let bracketed = self.mode().contains(TermMode::BRACKETED_PASTE);
        if bracketed {
            let mut payload = Vec::with_capacity(text.len() + 12);
            payload.extend_from_slice(b"\x1b[200~");
            payload.extend_from_slice(text.as_bytes());
            payload.extend_from_slice(b"\x1b[201~");
            self.write_bytes(&payload);
        } else {
            self.write_bytes(text.as_bytes());
        }
    }

    /// Resizes both the `alacritty_terminal` grid and the OS PTY if dimensions changed.
    pub fn resize(&self, cols: usize, rows: usize, pixel_w: u16, pixel_h: u16) -> bool {
        let next = GridSize::new(cols, rows);
        let mut current = self.size.lock();
        if current.cols == next.cols && current.rows == next.rows {
            return false;
        }
        *current = next;

        self.term.lock().resize(next);
        let _ = self.pty_master.lock().resize(PtySize {
            rows: next.rows as u16,
            cols: next.cols as u16,
            pixel_width: pixel_w,
            pixel_height: pixel_h,
        });
        true
    }

    /// Scrolls the terminal display buffer by `delta` lines (positive = scroll up into history).
    pub fn scroll_lines(&self, delta: i32) {
        if delta == 0 {
            return;
        }
        self.term.lock().scroll_display(Scroll::Delta(delta));
    }

    /// Clears scrollback history and resets the display offset.
    pub fn clear_scrollback(&self) {
        let mut term = self.term.lock();
        term.grid_mut().clear_history();
        term.scroll_display(Scroll::Bottom);
    }

    /// Starts a mouse text selection at viewport cell `(col, row)`.
    pub fn start_selection(&self, col: usize, row: usize, side: Side, kind: SelectionType) {
        let mut term = self.term.lock();
        let display_offset = term.grid().display_offset() as i32;
        let point = Point::new(Line(row as i32 - display_offset), Column(col));
        term.selection = Some(Selection::new(kind, point, side));
    }

    /// Extends the active mouse selection to viewport cell `(col, row)`.
    pub fn update_selection(&self, col: usize, row: usize, side: Side) {
        let mut term = self.term.lock();
        let display_offset = term.grid().display_offset() as i32;
        let point = Point::new(Line(row as i32 - display_offset), Column(col));
        if let Some(selection) = term.selection.as_mut() {
            selection.update(point, side);
        }
    }

    /// Clears any active selection.
    pub fn clear_selection(&self) {
        self.term.lock().selection = None;
    }

    /// Returns the currently selected text, if any.
    pub fn selected_text(&self) -> Option<String> {
        self.term.lock().selection_to_string()
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        // Best-effort cleanup of the child shell when a tab is closed.
        let _ = self.child.lock().kill();
    }
}

/// Detects the user's preferred shell.
pub fn detect_shell() -> String {
    #[cfg(unix)]
    {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string())
    }
    #[cfg(windows)]
    {
        std::env::var("COMSPEC").unwrap_or_else(|_| "powershell.exe".to_string())
    }
}

/// Short display name for the default shell (e.g. `"zsh"`).
pub fn default_shell_name() -> String {
    let shell = detect_shell();
    PathBuf::from(&shell)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("shell")
        .to_string()
}
