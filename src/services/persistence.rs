//! JSON persistence for Switchboard workspaces, tabs, and working directories.
//!
//! Saved under the OS standard application support directory:
//! - macOS: `~/Library/Application Support/dev.switchboard.Switchboard/session.json`
//! - Linux: `~/.local/share/switchboard/session.json`

use std::fs;
use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::models::{
    TabId, TabWorkflow, WorkspaceColor, WorkspaceGroupId, WorkspaceIcon, WorkspaceId,
};

/// Complete serializable snapshot of Switchboard's workspace & tab layout.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSession {
    #[serde(default)]
    pub groups: Vec<SavedWorkspaceGroup>,
    pub workspaces: Vec<SavedWorkspace>,
    pub active_workspace: Option<WorkspaceId>,
    pub sidebar_visible: bool,
    #[serde(default)]
    pub workflow_drawer_visible: bool,
    pub workspace_counter: usize,
}

/// Serializable snapshot of a sidebar workspace group.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedWorkspaceGroup {
    pub id: WorkspaceGroupId,
    pub name: String,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedWorkspace {
    pub id: WorkspaceId,
    pub name: String,
    pub color: WorkspaceColor,
    #[serde(default)]
    pub icon: WorkspaceIcon,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<WorkspaceGroupId>,
    pub active_tab: Option<TabId>,
    pub tabs: Vec<SavedTab>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTab {
    pub id: TabId,
    pub title: String,
    #[serde(default)]
    pub custom_title: bool,
    pub cwd: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<TabWorkflow>,
}

/// Returns the path to `session.json` in the user's OS data directory.
pub fn session_file_path() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("dev", "switchboard", "Switchboard")?;
    Some(dirs.data_dir().join("session.json"))
}

/// Loads the previously saved session, returning `None` if missing or unreadable.
pub fn load_session() -> Option<SavedSession> {
    let path = session_file_path()?;
    let data = fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

/// Atomically writes `session` to disk (write temp file -> rename) so a crash
/// mid-write can never corrupt `session.json`.
pub fn save_session(session: &SavedSession) -> Result<(), String> {
    let path = session_file_path().ok_or_else(|| "Could not resolve data directory".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create data dir: {e}"))?;
    }

    let json = serde_json::to_string_pretty(session)
        .map_err(|e| format!("Failed to serialize session: {e}"))?;

    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|e| format!("Failed to write temp session: {e}"))?;
    fs::rename(&tmp_path, &path).map_err(|e| format!("Failed to commit session file: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_saved_session_json() {
        let group_id = WorkspaceGroupId::new();
        let ws_id = WorkspaceId::new();
        let tab_id = TabId::new();
        let session = SavedSession {
            groups: vec![SavedWorkspaceGroup {
                id: group_id,
                name: "Work".to_string(),
                collapsed: true,
            }],
            workspaces: vec![SavedWorkspace {
                id: ws_id,
                name: "Backend".to_string(),
                color: WorkspaceColor::Teal,
                icon: WorkspaceIcon::Branch,
                group_id: Some(group_id),
                active_tab: Some(tab_id),
                tabs: vec![SavedTab {
                    id: tab_id,
                    title: "api-server".to_string(),
                    custom_title: true,
                    cwd: Some(PathBuf::from("/Users/nick/git/switchboard")),
                    resume_command: Some("agy --continue".to_string()),
                    workflow: None,
                }],
            }],
            active_workspace: Some(ws_id),
            sidebar_visible: true,
            workflow_drawer_visible: true,
            workspace_counter: 2,
        };

        let json = serde_json::to_string(&session).expect("serialize");
        let decoded: SavedSession = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded.groups.len(), 1);
        assert_eq!(decoded.groups[0].name, "Work");
        assert!(decoded.groups[0].collapsed);
        assert_eq!(decoded.workspaces.len(), 1);
        assert_eq!(decoded.workspaces[0].name, "Backend");
        assert_eq!(decoded.workspaces[0].icon, WorkspaceIcon::Branch);
        assert_eq!(decoded.workspaces[0].group_id, Some(group_id));
        assert_eq!(
            decoded.workspaces[0].tabs[0].cwd,
            Some(PathBuf::from("/Users/nick/git/switchboard"))
        );
        assert!(decoded.workspaces[0].tabs[0].custom_title);
        assert_eq!(
            decoded.workspaces[0].tabs[0].resume_command.as_deref(),
            Some("agy --continue")
        );
    }

    #[test]
    fn deserializes_legacy_session_without_groups_or_icons() {
        let ws_id = WorkspaceId::new();
        let tab_id = TabId::new();
        let legacy_json = format!(
            r#"{{
                "workspaces": [{{
                    "id": "{ws}",
                    "name": "Legacy",
                    "color": "Blue",
                    "active_tab": "{tab}",
                    "tabs": [{{
                        "id": "{tab}",
                        "title": "zsh",
                        "cwd": null
                    }}]
                }}],
                "active_workspace": "{ws}",
                "sidebar_visible": true,
                "workspace_counter": 1
            }}"#,
            ws = ws_id.0,
            tab = tab_id.0
        );

        let decoded: SavedSession =
            serde_json::from_str(&legacy_json).expect("deserialize legacy session");
        assert!(decoded.groups.is_empty());
        assert_eq!(decoded.workspaces.len(), 1);
        assert_eq!(decoded.workspaces[0].icon, WorkspaceIcon::Dot);
        assert_eq!(decoded.workspaces[0].group_id, None);
    }
}
