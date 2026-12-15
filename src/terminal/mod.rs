//! Terminal subsystem: PTY management, VT/ANSI parsing, OSC scanning, and GPUI GPU rendering.

pub mod colors;
pub mod keys;
pub mod osc;
pub mod session;
pub mod view;

pub use session::{TerminalEvent, TerminalSession};
pub use view::TerminalView;
