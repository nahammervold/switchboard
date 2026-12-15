//! User preferences persistence (`preferences.json`).
//!
//! Stored alongside `session.json` in the OS application data directory:
//! - macOS: `~/Library/Application Support/dev.switchboard.Switchboard/preferences.json`
//! - Linux: `~/.local/share/switchboard/preferences.json`

use std::fs;
use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::theme::ThemePreset;

/// Default terminal font size in points.
pub const DEFAULT_PREF_FONT_SIZE: f32 = 13.5;

/// User-configurable Switchboard preferences persisted to `preferences.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppPreferences {
    /// Active UI and terminal color theme preset.
    pub theme: ThemePreset,
    /// Terminal monospace font family override (empty uses system default).
    pub font_family: String,
    /// Terminal font size in points (clamped to `9.0..=28.0`).
    pub font_size: f32,
    /// Optional shell executable override for newly opened tabs (empty auto-detects `$SHELL`).
    pub default_shell: String,
    /// Prompt for confirmation before closing a tab with a running child process.
    pub confirm_close_busy_tab: bool,
    /// Reposition the shell prompt cursor on Option+Click (matching macOS Terminal.app).
    pub option_click_moves_cursor: bool,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            theme: ThemePreset::Obsidian,
            font_family: String::new(),
            font_size: DEFAULT_PREF_FONT_SIZE,
            default_shell: String::new(),
            confirm_close_busy_tab: true,
            option_click_moves_cursor: true,
        }
    }
}

impl AppPreferences {
    /// Returns the trimmed shell override, or `None` when set to auto-detect.
    pub fn shell_override(&self) -> Option<&str> {
        let trimmed = self.default_shell.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    }

    /// Clamps numeric fields to safe display bounds.
    pub fn normalized(mut self) -> Self {
        self.font_size = self.font_size.clamp(9.0, 28.0);
        self
    }
}

/// Returns the path to `preferences.json` in the user's OS data directory.
pub fn preferences_file_path() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("dev", "switchboard", "Switchboard")?;
    Some(dirs.data_dir().join("preferences.json"))
}

/// Loads `preferences.json`, falling back to [`AppPreferences::default`] if missing or unreadable.
pub fn load_preferences() -> AppPreferences {
    let Some(path) = preferences_file_path() else {
        return AppPreferences::default();
    };
    let Ok(data) = fs::read_to_string(path) else {
        return AppPreferences::default();
    };
    serde_json::from_str::<AppPreferences>(&data)
        .map(AppPreferences::normalized)
        .unwrap_or_default()
}

/// Atomically writes `prefs` to `preferences.json` (write temp file -> rename).
pub fn save_preferences(prefs: &AppPreferences) -> Result<(), String> {
    let path =
        preferences_file_path().ok_or_else(|| "Could not resolve data directory".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create data dir: {e}"))?;
    }

    let json = serde_json::to_string_pretty(prefs)
        .map_err(|e| format!("Failed to serialize preferences: {e}"))?;

    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|e| format!("Failed to write temp preferences: {e}"))?;
    fs::rename(&tmp_path, &path).map_err(|e| format!("Failed to commit preferences file: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_preferences_json() {
        let prefs = AppPreferences {
            theme: ThemePreset::TokyoNight,
            font_family: "JetBrains Mono".to_string(),
            font_size: 15.0,
            default_shell: "/opt/homebrew/bin/fish".to_string(),
            confirm_close_busy_tab: false,
            option_click_moves_cursor: true,
        };

        let json = serde_json::to_string(&prefs).expect("serialize preferences");
        let decoded: AppPreferences = serde_json::from_str(&json).expect("deserialize preferences");
        assert_eq!(decoded, prefs);
        assert_eq!(decoded.shell_override(), Some("/opt/homebrew/bin/fish"));
    }

    #[test]
    fn fills_defaults_for_partial_preferences_json() {
        let partial = r#"{"theme": "nord", "font_size": 42.0}"#;
        let decoded = serde_json::from_str::<AppPreferences>(partial)
            .expect("deserialize partial preferences")
            .normalized();
        assert_eq!(decoded.theme, ThemePreset::Nord);
        assert_eq!(decoded.font_size, 28.0);
        assert!(decoded.confirm_close_busy_tab);
        assert!(decoded.option_click_moves_cursor);
        assert_eq!(decoded.shell_override(), None);
    }
}
