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

/// Strongly-typed identifier for a workspace group in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkspaceGroupId(pub Uuid);

impl WorkspaceGroupId {
    /// Generates a new random workspace group identifier.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for WorkspaceGroupId {
    fn default() -> Self {
        Self::new()
    }
}

/// Named, collapsible sidebar section that organizes related workspaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceGroup {
    pub id: WorkspaceGroupId,
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
}

impl WorkspaceGroup {
    /// Creates a new expanded workspace group with the given display name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: WorkspaceGroupId::new(),
            name: name.into(),
            collapsed: false,
        }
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
    /// Ordered list of all available workspace accent colors.
    pub const ALL: [WorkspaceColor; 6] = [
        WorkspaceColor::Blue,
        WorkspaceColor::Teal,
        WorkspaceColor::Purple,
        WorkspaceColor::Amber,
        WorkspaceColor::Rose,
        WorkspaceColor::Emerald,
    ];

    /// Cycles cleanly through the palette as the user creates new workspaces.
    pub fn from_index(index: usize) -> Self {
        Self::ALL[index % Self::ALL.len()]
    }

    /// Converts this workspace color into a GPUI `Hsla` value.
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

/// Curated monochrome badge icons for distinguishing workspaces at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WorkspaceIcon {
    #[default]
    Dot,
    Prompt,
    Command,
    Branch,
    Diamond,
    Square,
    Triangle,
    Star,
}

impl WorkspaceIcon {
    /// Ordered list of all selectable workspace badge icons.
    pub const ALL: [WorkspaceIcon; 8] = [
        WorkspaceIcon::Dot,
        WorkspaceIcon::Prompt,
        WorkspaceIcon::Command,
        WorkspaceIcon::Branch,
        WorkspaceIcon::Diamond,
        WorkspaceIcon::Square,
        WorkspaceIcon::Triangle,
        WorkspaceIcon::Star,
    ];

    /// Returns the monochrome glyph for non-dot icons, or `None` for the default circle dot.
    pub fn glyph(self) -> Option<&'static str> {
        match self {
            WorkspaceIcon::Dot => None,
            WorkspaceIcon::Prompt => Some("❯"),
            WorkspaceIcon::Command => Some("⌘"),
            WorkspaceIcon::Branch => Some("⎇"),
            WorkspaceIcon::Diamond => Some("◆"),
            WorkspaceIcon::Square => Some("■"),
            WorkspaceIcon::Triangle => Some("▲"),
            WorkspaceIcon::Star => Some("★"),
        }
    }
}

/// A workspace groups related terminal tabs under a single sidebar entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    pub color: WorkspaceColor,
    #[serde(default)]
    pub icon: WorkspaceIcon,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<WorkspaceGroupId>,
    pub tabs: Vec<TabId>,
    pub active_tab: Option<TabId>,
}

impl Workspace {
    /// Creates a new ungrouped workspace with the default dot icon.
    pub fn new(name: impl Into<String>, color: WorkspaceColor) -> Self {
        Self {
            id: WorkspaceId::new(),
            name: name.into(),
            color,
            icon: WorkspaceIcon::default(),
            group_id: None,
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
