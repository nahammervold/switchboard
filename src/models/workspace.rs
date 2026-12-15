//! Workspace model representing a project or task container in the left sidebar.

use gpui::{Hsla, rgb};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::TabId;

/// Strongly-typed identifier for a workspace (newtype pattern).
///
/// Using a distinct wrapper around `Uuid` prevents accidentally passing a
/// `TabId` where a `WorkspaceId` is expected — a classic Rust type-safety win.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkspaceId(pub Uuid);

impl WorkspaceId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for WorkspaceId {
    fn default() -> Self {
        Self::new()
    }
}

/// Curated accent colors assigned to workspaces in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceColor {
    Blue,
    Teal,
    Purple,
    Amber,
    Rose,
    Emerald,
}

impl WorkspaceColor {
    /// Cycles cleanly through the palette as the user creates new workspaces.
    pub fn from_index(index: usize) -> Self {
        const PALETTE: [WorkspaceColor; 6] = [
            WorkspaceColor::Blue,
            WorkspaceColor::Teal,
            WorkspaceColor::Purple,
            WorkspaceColor::Amber,
            WorkspaceColor::Rose,
            WorkspaceColor::Emerald,
        ];
        PALETTE[index % PALETTE.len()]
    }

    pub fn to_hsla(self) -> Hsla {
        match self {
            WorkspaceColor::Blue => rgb(0x74a8f8).into(),
            WorkspaceColor::Teal => rgb(0x5cd6cc).into(),
            WorkspaceColor::Purple => rgb(0xa594f9).into(),
            WorkspaceColor::Amber => rgb(0xeab05c).into(),
            WorkspaceColor::Rose => rgb(0xf27999).into(),
            WorkspaceColor::Emerald => rgb(0x5fd69b).into(),
        }
    }
}

/// A workspace groups related terminal tabs under a single sidebar entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    pub color: WorkspaceColor,
    pub tabs: Vec<TabId>,
    pub active_tab: Option<TabId>,
}

impl Workspace {
    pub fn new(name: impl Into<String>, color: WorkspaceColor) -> Self {
        Self {
            id: WorkspaceId::new(),
            name: name.into(),
            color,
            tabs: Vec::new(),
            active_tab: None,
        }
    }

    pub fn add_tab(&mut self, tab_id: TabId) {
        self.tabs.push(tab_id);
        self.active_tab = Some(tab_id);
    }

    /// Removes a tab and selects a sensible neighbor if the active tab was closed.
    pub fn remove_tab(&mut self, tab_id: TabId) {
        if let Some(pos) = self.tabs.iter().position(|&id| id == tab_id) {
            self.tabs.remove(pos);
            if self.active_tab == Some(tab_id) {
                if self.tabs.is_empty() {
                    self.active_tab = None;
                } else {
                    let next_idx = pos.min(self.tabs.len() - 1);
                    self.active_tab = Some(self.tabs[next_idx]);
                }
            }
        }
    }
}
