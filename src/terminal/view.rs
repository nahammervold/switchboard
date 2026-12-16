//! GPUI GPU-accelerated terminal renderer (`TerminalView`).
//!
//! How rendering works:
//! 1. On every paint pass we measure the monospace cell size (`cell_w`, `cell_h`)
//!    using GPUI's text system (`shape_line("M", ...)`).
//! 2. If the viewport size changed, we resize the underlying `TerminalSession`
//!    (`alacritty_terminal::Term` + OS PTY) immediately.
//! 3. We lock the terminal grid once to snapshot visible cells, background quads,
//!    selection highlight ranges, and cursor position — then paint each row in a
//!    single GPU `shape_line` call with batched `TextRun` spans.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::SelectionType;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    Bounds, ClipboardItem, Context, ElementId, ExternalPaths, FocusHandle, Focusable, Font,
    FontFeatures, FontStyle, FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render,
    ScrollDelta, ScrollEvent, SharedString, Styled, TextAlign, TextRun, UnderlineStyle, Window, canvas, div, fill, point, px, size,
};

use crate::actions::{ClearScrollback, CopySelection, PasteClipboard};
use crate::terminal::colors::{dim_color, resolve_color};
use crate::terminal::keys::encode_key_event;
use crate::terminal::session::TerminalSession;
use crate::theme::Theme;

/// Padding inside the terminal canvas around the character grid.
const TERMINAL_PADDING_X: f32 = 12.0;
const TERMINAL_PADDING_Y: f32 = 10.0;
const DEFAULT_FONT_SIZE: f32 = 13.5;
const LINE_HEIGHT_MULTIPLIER: f32 = 1.35;

/// Tracks measured terminal layout geometry so mouse clicks map accurately to cells.
#[derive(Debug, Clone, Copy)]
struct TerminalMetrics {
    origin_x: f32,
    origin_y: f32,
    cell_width: f32,
    cell_height: f32,
    cols: usize,
    rows: usize,
}

impl Default for TerminalMetrics {
    fn default() -> Self {
        Self {
            origin_x: 0.0,
            origin_y: 0.0,
            cell_width: 8.2,
            cell_height: DEFAULT_FONT_SIZE * LINE_HEIGHT_MULTIPLIER,
            cols: 80,
            rows: 24,
        }
    }
}

/// A GPUI view wrapping one `TerminalSession`.
pub struct TerminalView {
    session: Arc<TerminalSession>,
    focus_handle: FocusHandle,
    font_family: SharedString,
    font_size: Pixels,
    metrics: Arc<parking_lot::Mutex<TerminalMetrics>>,
    option_click_moves_cursor: bool,
    is_selecting: bool,
    scroll_accumulator: f32,
}

impl TerminalView {
    pub fn new(session: Arc<TerminalSession>, cx: &mut Context<Self>) -> Self {
        let font_family = SharedString::from(default_mono_font());
        Self {
            session,
            focus_handle: cx.focus_handle(),
            font_family,
            font_size: px(DEFAULT_FONT_SIZE),
            metrics: Arc::new(parking_lot::Mutex::new(TerminalMetrics::default())),
            option_click_moves_cursor: true,
            is_selecting: false,
            scroll_accumulator: 0.0,
        }
    }

    /// Updates live display and interaction preferences for this terminal view.
    pub fn apply_preferences(
        &mut self,
        font_family: &str,
        font_size: f32,
        option_click_moves_cursor: bool,
        cx: &mut Context<Self>,
    ) {
        let resolved_family = if font_family.trim().is_empty() {
            default_mono_font().to_string()
        } else {
            font_family.trim().to_string()
        };
        self.font_family = SharedString::from(resolved_family);
        self.font_size = px(font_size.clamp(9.0, 28.0));
        self.option_click_moves_cursor = option_click_moves_cursor;
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn session(&self) -> &Arc<TerminalSession> {
        &self.session
    }

    /// Maps a window-space mouse position into `(col, row, side)` inside the terminal grid.
    fn mouse_to_cell(&self, pos: gpui::Point<Pixels>) -> (usize, usize, Side) {
        let m = *self.metrics.lock();
        let rel_x = (f32::from(pos.x) - m.origin_x - TERMINAL_PADDING_X).max(0.0);
        let rel_y = (f32::from(pos.y) - m.origin_y - TERMINAL_PADDING_Y).max(0.0);

        let col_f = rel_x / m.cell_width.max(1.0);
        let col = (col_f.floor() as usize).min(m.cols.saturating_sub(1));
        let row = ((rel_y / m.cell_height.max(1.0)).floor() as usize).min(m.rows.saturating_sub(1));
        let side = if col_f.fract() < 0.5 {
            Side::Left
        } else {
            Side::Right
        };
        (col, row, side)
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let mode = self.session.mode();
        if let Some(bytes) = encode_key_event(event, mode) {
            self.session.clear_selection();
            self.session.write_bytes(&bytes);
            cx.notify();
        }
    }

    fn handle_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        if event.button == MouseButton::Left {
            let (col, row, side) = self.mouse_to_cell(event.position);

            // Cmd+Click (macOS) or Ctrl+Click (Linux/Windows) opens any http(s) URL under the cursor.
            if event.modifiers.secondary(cx) {
                if let Some(url) = self.session.url_at_cell(col, row) {
                    open_external_url(&url);
                    return;
                }
            }

            // Option+Click repositions the shell cursor (matching macOS Terminal.app).
            if event.modifiers.alt && self.option_click_moves_cursor {
                self.session.clear_selection();
                self.session.option_click_move_cursor(col, row);
                cx.notify();
                return;
            }

            let kind = match event.click_count {
                2 => SelectionType::Semantic,
                3 => SelectionType::Lines,
                _ => SelectionType::Simple,
            };
            self.session.start_selection(col, row, side, kind);
            self.is_selecting = true;
            cx.notify();
        }
    }

    fn handle_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting && event.pressed_button == Some(MouseButton::Left) {
            let (col, row, side) = self.mouse_to_cell(event.position);
            self.session.update_selection(col, row, side);
            cx.notify();
        }
    }

    fn handle_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Left {
            self.is_selecting = false;
        }
    }

    fn handle_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cell_h = self.metrics.lock().cell_height.max(1.0);
        let delta_lines = match event.delta {
            ScrollDelta::Lines(delta) => delta.y,
            ScrollDelta::Pixels(delta) => f32::from(delta.y) / cell_h,
        };

        // Accumulate fractional trackpad deltas so slow two-finger scrolling feels smooth.
        self.scroll_accumulator += delta_lines;
        let whole_lines = self.scroll_accumulator.trunc() as i32;
        if whole_lines != 0 {
            self.scroll_accumulator -= whole_lines as f32;
            let mode = self.session.mode();
            if mode.contains(TermMode::ALT_SCREEN) && !mode.contains(TermMode::MOUSE_MODE) {
                // In alternate-screen apps like `less` or `man`, translate wheel to Up/Down arrows.
                let seq: &[u8] = if whole_lines > 0 { b"\x1b[A" } else { b"\x1b[B" };
                for _ in 0..whole_lines.abs().min(8) {
                    self.session.write_bytes(seq);
                }
            } else {
                self.session.scroll_lines(whole_lines);
            }
            cx.notify();
        }
    }

    fn handle_copy(&mut self, _: &CopySelection, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.session.selected_text() {
            if !text.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        }
    }

    fn handle_paste(&mut self, _: &PasteClipboard, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = cx.read_from_clipboard() {
            if let Some(text) = item.text() {
                self.session.paste_text(&text);
                cx.notify();
            }
        }
    }

    fn handle_clear(&mut self, _: &ClearScrollback, _window: &mut Window, cx: &mut Context<Self>) {
        self.session.clear_scrollback();
        cx.notify();
    }

    /// Handles files or photos dragged from the OS (Finder / file manager) onto the terminal,
    /// pasting their shell-escaped paths via bracketed paste so shells and CLI agents receive them.
    fn handle_external_paths_drop(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let formatted = format_dropped_paths(paths.paths());
        if formatted.is_empty() {
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.session.paste_text(&formatted);
        cx.notify();
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// Snapshot of a single visible row ready for GPU painting (keeps the terminal mutex lock tiny).
struct RowSnapshot {
    row_index: usize,
    text: String,
    runs: Vec<TextRun>,
    bg_spans: Vec<(usize, usize, Hsla)>,
    selection_spans: Vec<(usize, usize)>,
}

struct CursorSnapshot {
    col: usize,
    row: usize,
    shape: CursorShape,
    visible: bool,
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = Arc::clone(&self.session);
        let metrics = Arc::clone(&self.metrics);
        let font_family = self.font_family.clone();
        let font_size = self.font_size;
        let is_focused = self.focus_handle.is_focused(window);

        let base_font = Font {
            family: font_family.clone(),
            features: FontFeatures::default(),
            fallbacks: None,
            weight: FontWeight::NORMAL,
            style: FontStyle::Normal,
        };

        div()
            .id(ElementId::Name(
                format!("terminal-view-{}", self.session.tab_id.0).into(),
            ))
            .size_full()
            .bg(Theme::terminal_bg())
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::handle_copy))
            .on_action(cx.listener(Self::handle_paste))
            .on_action(cx.listener(Self::handle_clear))
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::handle_mouse_down))
            .on_mouse_move(cx.listener(Self::handle_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::handle_mouse_up))
            .on_scroll(cx.listener(Self::handle_scroll_wheel))
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style.border_2().border_color(Theme::accent())
            })
            .on_drop(cx.listener(Self::handle_external_paths_drop))
            .child(
                canvas(
                    // Prepaint: measure cell dimensions & sync terminal grid size.
                    move |bounds: Bounds<Pixels>, window: &mut Window, _cx: &mut gpui::App| {
                        let sample_run = TextRun {
                            len: 1,
                            font: base_font.clone(),
                            color: Theme::terminal_fg(),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let shaped_m =
                            window
                                .text_system()
                                .shape_line("M".into(), font_size, &[sample_run], None);
                        let cell_w = f32::from(shaped_m.width).max(6.0);
                        let cell_h = (f32::from(font_size) * LINE_HEIGHT_MULTIPLIER).ceil();

                        let usable_w =
                            (f32::from(bounds.size.width) - TERMINAL_PADDING_X * 2.0).max(cell_w);
                        let usable_h =
                            (f32::from(bounds.size.height) - TERMINAL_PADDING_Y * 2.0).max(cell_h);

                        let cols = (usable_w / cell_w).floor().max(2.0) as usize;
                        let rows = (usable_h / cell_h).floor().max(1.0) as usize;

                        session.resize(cols, rows, usable_w as u16, usable_h as u16);

                        *metrics.lock() = TerminalMetrics {
                            origin_x: f32::from(bounds.origin.x),
                            origin_y: f32::from(bounds.origin.y),
                            cell_width: cell_w,
                            cell_height: cell_h,
                            cols,
                            rows,
                        };

                        // Snapshot visible grid rows under a short lock.
                        let (rows_snapshot, cursor) = snapshot_grid(&session, &base_font, cols, rows);
                        (rows_snapshot, cursor, cell_w, cell_h)
                    },
                    // Paint: draw background quads, selection, shaped row text, and cursor.
                    move |bounds: Bounds<Pixels>,
                          (rows_snapshot, cursor, cell_w, cell_h): (
                        Vec<RowSnapshot>,
                        CursorSnapshot,
                        f32,
                        f32,
                    ),
                          window: &mut Window,
                          cx: &mut gpui::App| {
                        let origin_x = f32::from(bounds.origin.x) + TERMINAL_PADDING_X;
                        let origin_y = f32::from(bounds.origin.y) + TERMINAL_PADDING_Y;

                        for row in &rows_snapshot {
                            let y = origin_y + (row.row_index as f32) * cell_h;

                            // 1. Non-default cell background quads.
                            for &(start_col, end_col, bg_color) in &row.bg_spans {
                                let x = origin_x + (start_col as f32) * cell_w;
                                let w = ((end_col - start_col) as f32) * cell_w;
                                window.paint_quad(fill(
                                    Bounds::new(point(px(x), px(y)), size(px(w), px(cell_h))),
                                    bg_color,
                                ));
                            }

                            // 2. Mouse selection highlight quads.
                            for &(start_col, end_col) in &row.selection_spans {
                                let x = origin_x + (start_col as f32) * cell_w;
                                let w = ((end_col - start_col) as f32) * cell_w;
                                window.paint_quad(fill(
                                    Bounds::new(point(px(x), px(y)), size(px(w), px(cell_h))),
                                    Theme::selection_bg(),
                                ));
                            }

                            // 3. Shaped text runs for the entire row in one GPU call.
                            if !row.runs.is_empty() {
                                let shaped = window.text_system().shape_line(
                                    SharedString::from(row.text.clone()),
                                    font_size,
                                    &row.runs,
                                    Some(px(cell_w)),
                                );
                                let _ = shaped.paint(
                                    point(px(origin_x), px(y)),
                                    px(cell_h),
                                    TextAlign::Left,
                                    None,
                                    window,
                                    cx,
                                );
                            }
                        }

                        // 4. Cursor rendering (solid when focused, subtle outline when unfocused).
                        if cursor.visible {
                            let cx_pos = origin_x + (cursor.col as f32) * cell_w;
                            let cy_pos = origin_y + (cursor.row as f32) * cell_h;
                            let cursor_color = Theme::cursor_bg();

                            let cursor_bounds = match cursor.shape {
                                CursorShape::Beam => Bounds::new(
                                    point(px(cx_pos), px(cy_pos + 1.0)),
                                    size(px(2.0), px((cell_h - 2.0).max(2.0))),
                                ),
                                CursorShape::Underline => Bounds::new(
                                    point(px(cx_pos), px(cy_pos + cell_h - 2.0)),
                                    size(px(cell_w), px(2.0)),
                                ),
                                _ => Bounds::new(
                                    point(px(cx_pos), px(cy_pos)),
                                    size(px(cell_w), px(cell_h)),
                                ),
                            };

                            if is_focused {
                                let mut c = cursor_color;
                                if matches!(cursor.shape, CursorShape::Block) {
                                    c.a = 0.78;
                                }
                                window.paint_quad(fill(cursor_bounds, c));
                            } else {
                                // Hollow border cursor when terminal isn't focused.
                                let mut c = cursor_color;
                                c.a = 0.45;
                                window.paint_quad(gpui::outline(cursor_bounds, c, gpui::BorderStyle::Solid));
                            }
                        }
                    },
                )
                .size_full(),
            )
    }
}

/// Extracts visible rows & cursor state while holding the `alacritty_terminal` mutex briefly.
fn snapshot_grid(
    session: &TerminalSession,
    base_font: &Font,
    cols: usize,
    rows: usize,
) -> (Vec<RowSnapshot>, CursorSnapshot) {
    let term = session.term().lock();
    let content = term.renderable_content();
    let display_offset = content.display_offset as i32;
    let selection_range = content.selection;
    let default_bg = Theme::terminal_bg();

    // Organize cells into a 2D visible buffer `(rows × cols)`.
    let mut row_snapshots: Vec<RowSnapshot> = (0..rows)
        .map(|row_index| RowSnapshot {
            row_index,
            text: String::with_capacity(cols),
            runs: Vec::new(),
            bg_spans: Vec::new(),
            selection_spans: Vec::new(),
        })
        .collect();

    // Track column progress per row to batch adjacent cells with identical styling.
    struct CellStyle {
        fg: Hsla,
        bold: bool,
        italic: bool,
        underline: bool,
    }

    impl PartialEq for CellStyle {
        fn eq(&self, other: &Self) -> bool {
            self.fg == other.fg
                && self.bold == other.bold
                && self.italic == other.italic
                && self.underline == other.underline
        }
    }

    let mut row_styles: Vec<Option<(CellStyle, usize)>> = (0..rows).map(|_| None).collect();

    for indexed in content.display_iter {
        let viewport_row = indexed.point.line.0 + display_offset;
        if viewport_row < 0 || viewport_row as usize >= rows {
            continue;
        }
        let r = viewport_row as usize;
        let c = indexed.point.column.0;
        if c >= cols {
            continue;
        }

        let cell = indexed.cell;
        if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
            continue;
        }

        // Resolve foreground & background (swapping when INVERSE flag is set).
        let mut fg = resolve_color(cell.fg, true);
        let mut bg = resolve_color(cell.bg, false);
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if cell.flags.contains(Flags::DIM) {
            fg = dim_color(fg);
        }
        if cell.flags.contains(Flags::HIDDEN) {
            fg = bg;
        }

        let row_snap = &mut row_snapshots[r];

        // Record background quad span if cell background differs from default canvas bg.
        if bg != default_bg {
            if let Some(last) = row_snap.bg_spans.last_mut() {
                if last.1 == c && last.2 == bg {
                    last.1 = c + 1;
                } else {
                    row_snap.bg_spans.push((c, c + 1, bg));
                }
            } else {
                row_snap.bg_spans.push((c, c + 1, bg));
            }
        }

        // Record selection highlight span.
        if let Some(sel) = selection_range {
            let point_grid = Point::new(Line(indexed.point.line.0), Column(c));
            if sel.contains(point_grid) {
                if let Some(last) = row_snap.selection_spans.last_mut() {
                    if last.1 == c {
                        last.1 = c + 1;
                    } else {
                        row_snap.selection_spans.push((c, c + 1));
                    }
                } else {
                    row_snap.selection_spans.push((c, c + 1));
                }
            }
        }

        let ch = if cell.c == '\0' { ' ' } else { cell.c };
        let ch_len = ch.len_utf8();
        row_snap.text.push(ch);

        let style = CellStyle {
            fg,
            bold: cell.flags.contains(Flags::BOLD),
            italic: cell.flags.contains(Flags::ITALIC),
            underline: cell.flags.contains(Flags::UNDERLINE),
        };

        // Coalesce adjacent characters with identical style into one GPUI `TextRun`.
        match &mut row_styles[r] {
            Some((prev_style, run_len)) if *prev_style == style => {
                *run_len += ch_len;
            }
            slot => {
                if let Some((prev_style, prev_len)) = slot.take() {
                    row_snap.runs.push(make_text_run(
                        base_font,
                        prev_len,
                        prev_style.fg,
                        prev_style.bold,
                        prev_style.italic,
                        prev_style.underline,
                    ));
                }
                *slot = Some((style, ch_len));
            }
        }
    }

    // Flush the trailing `TextRun` on each row.
    for (r, slot) in row_styles.into_iter().enumerate() {
        if let Some((style, len)) = slot {
            row_snapshots[r].runs.push(make_text_run(
                base_font,
                len,
                style.fg,
                style.bold,
                style.italic,
                style.underline,
            ));
        }
    }

    // Cursor position relative to the scrolled viewport.
    let cursor_line = content.cursor.point.line.0 + display_offset;
    let cursor_visible = content.cursor.shape != CursorShape::Hidden
        && cursor_line >= 0
        && (cursor_line as usize) < rows;

    let cursor = CursorSnapshot {
        col: content.cursor.point.column.0.min(cols.saturating_sub(1)),
        row: cursor_line.max(0) as usize,
        shape: content.cursor.shape,
        visible: cursor_visible,
    };

    (row_snapshots, cursor)
}

fn make_text_run(
    base_font: &Font,
    len: usize,
    color: Hsla,
    bold: bool,
    italic: bool,
    underline: bool,
) -> TextRun {
    let mut font = base_font.clone();
    if bold {
        font.weight = FontWeight::BOLD;
    }
    if italic {
        font.style = FontStyle::Italic;
    }
    TextRun {
        len,
        font,
        color,
        background_color: None,
        underline: underline.then_some(UnderlineStyle {
            thickness: px(1.0),
            color: Some(color),
            wavy: false,
        }),
        strikethrough: None,
    }
}

fn default_mono_font() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(target_os = "windows")]
    {
        "Consolas"
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        "DejaVu Sans Mono"
    }
}

/// Formats OS-dropped file paths into a space-separated, shell-safe string
/// suitable for pasting into a shell or interactive CLI agent.
fn format_dropped_paths(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .filter_map(|p| p.to_str())
        .filter(|s| !s.is_empty())
        .map(escape_dropped_path)
        .collect::<Vec<_>>()
        .join(" ")
}

fn escape_dropped_path(path: &str) -> String {
    let safe = path.bytes().all(|b| {
        b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b'+' | b':' | b'@')
    });
    if safe {
        path.to_string()
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// Opens an `http://` or `https://` URL in the OS default browser.
fn open_external_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();

    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dropped_paths_with_shell_escaping() {
        assert_eq!(format_dropped_paths(&[]), "");
        assert_eq!(
            format_dropped_paths(&[PathBuf::from("/Users/nick/Downloads/kiki-penguin.png")]),
            "/Users/nick/Downloads/kiki-penguin.png"
        );
        assert_eq!(
            format_dropped_paths(&[
                PathBuf::from("/Users/nick/My Photos/kiki's hat.png"),
                PathBuf::from("/tmp/plain.jpg"),
            ]),
            "'/Users/nick/My Photos/kiki'\\''s hat.png' /tmp/plain.jpg"
        );
    }
}
