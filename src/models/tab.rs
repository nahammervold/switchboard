//! Terminal tab metadata model.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::TabWorkflow;

/// Strongly-typed identifier for an individual terminal tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TabId(pub Uuid);

impl TabId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for TabId {
    fn default() -> Self {
        Self::new()
    }
}

/// Lightweight, serializable metadata for a terminal tab.
///
/// The live PTY and GPU view live separately in `SwitchboardWindow` so metadata
/// stays easy to clone, inspect, and persist to JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabMetadata {
    pub id: TabId,
    pub title: String,
    pub custom_title: bool,
    pub cwd: Option<PathBuf>,
    pub has_unread_notification: bool,
    pub last_notification: Option<String>,
    pub exited: bool,
    /// Resume command for an active coding agent session (e.g. `agy --continue`), if any.
    #[serde(default)]
    pub resume_command: Option<String>,
    /// Active per-tab workflow checklist & runnable steps, if attached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<TabWorkflow>,
}

impl TabMetadata {
    pub fn new(title: impl Into<String>, cwd: Option<PathBuf>) -> Self {
        Self {
            id: TabId::new(),
            title: title.into(),
            custom_title: false,
            cwd,
            has_unread_notification: false,
            last_notification: None,
            exited: false,
            resume_command: None,
            workflow: None,
        }
    }

    /// Returns a compact path for display in the sidebar/status bar (e.g. `~/git/switchboard`).
    pub fn display_cwd(&self) -> String {
        let Some(path) = &self.cwd else {
            return String::from("~");
        };
        if let Some(home) = std::env::var_os("HOME") {
            let home_path = PathBuf::from(home);
            if let Ok(stripped) = path.strip_prefix(&home_path) {
                if stripped.as_os_str().is_empty() {
                    return String::from("~");
                }
                return format!("~/{}", stripped.display());
            }
        }
        path.display().to_string()
    }
}
