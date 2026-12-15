//! TOML workflow configuration loader, repo discovery, and template persistence.
//!
//! Global config path:
//! - macOS: `~/Library/Application Support/dev.switchboard.Switchboard/workflows.toml`
//! - Linux: `~/.local/share/switchboard/workflows.toml`
//!
//! Per-repo overrides/extensions:
//! - `.switchboard/workflows.toml` in the active tab's working directory or an ancestor
//!   up to the repository root (`.git`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::models::{LoadedWorkflowTemplate, WorkflowSource, WorkflowTemplate};

/// Relative path checked inside repositories for project-specific workflows.
pub const REPO_WORKFLOWS_REL_PATH: &str = ".switchboard/workflows.toml";

/// Starter `workflows.toml` written the first time Switchboard creates the global config.
const STARTER_WORKFLOWS_TOML: &str = r#"# Switchboard Workflows
# Edit this file to customize your global workflow templates.
# You can also add `.switchboard/workflows.toml` inside any Git repo for project-specific workflows.
#
# Execution modes:
#   default_mode = "paste"  -> types command into terminal without pressing Enter (safe default)
#   default_mode = "run"    -> executes command immediately with Enter
# Individual steps can override `mode = "paste"` or `mode = "run"`.

[[workflows]]
name = "Agent-Kit: Plan -> Ship"
default_mode = "paste"

[[workflows.steps]]
title = "1. Plan feature"
command = "Use plan-feature to plan "

[[workflows.steps]]
title = "2. Implement (TDD)"
command = "Implement the approved plan using tdd-implement."

[[workflows.steps]]
title = "3. Agent code review"
command = "Run pr-review on this branch."

[[workflows.steps]]
title = "4. Address review issues"
command = "Use address-review to fix the review findings."

[[workflows.steps]]
title = "5. Create Draft PR"
command = "Use create-pr to open a draft PR."

[[workflows.steps]]
title = "6. Manual review on GitHub"

[[workflows.steps]]
title = "7. Mark ready & assign"
command = "Use ship-pr to mark ready and assign @"

[[workflows.steps]]
title = "8. Merge PR"
command = "Use ship-pr to merge this PR."

[[workflows]]
name = "PR Ship Checklist"
default_mode = "paste"

[[workflows.steps]]
title = "Check git status"
command = "git status -s"
mode = "run"

[[workflows.steps]]
title = "Run test suite"
command = "cargo test"
mode = "paste"

[[workflows.steps]]
title = "Review diff"
command = "git diff --stat"
mode = "run"

[[workflows.steps]]
title = "Push & open PR"
command = "gh pr create --fill"

[[workflows]]
name = "Quick Debug"
default_mode = "paste"

[[workflows.steps]]
title = "Check recent commits"
command = "git log -n 5 --oneline"
mode = "run"

[[workflows.steps]]
title = "Reproduce issue"
command = ""

[[workflows.steps]]
title = "Run focused test"
command = "cargo test"
"#;

/// Top-level schema of a `workflows.toml` configuration file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct WorkflowsFile {
    #[serde(default)]
    workflows: Vec<WorkflowTemplate>,
}

/// Merged result of loading global and optional per-repo `workflows.toml` configs.
#[derive(Debug, Clone, Default)]
pub struct WorkflowConfigSnapshot {
    pub templates: Vec<LoadedWorkflowTemplate>,
    pub global_path: Option<PathBuf>,
    pub repo_path: Option<PathBuf>,
    pub error: Option<String>,
}

/// Returns the user's global `workflows.toml` path in the OS app data directory.
pub fn global_workflows_path() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("dev", "switchboard", "Switchboard")?;
    Some(dirs.data_dir().join("workflows.toml"))
}

/// Ensures the global `workflows.toml` file exists, seeding it with starter examples if missing.
pub fn ensure_global_workflows_file() -> Result<PathBuf, String> {
    let path =
        global_workflows_path().ok_or_else(|| "Could not resolve data directory".to_string())?;
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config directory: {e}"))?;
        }
        fs::write(&path, STARTER_WORKFLOWS_TOML)
            .map_err(|e| format!("Failed to write starter workflows.toml: {e}"))?;
    }
    Ok(path)
}

/// Walks upward from `cwd` looking for `.switchboard/workflows.toml`, stopping at the
/// repository root (directory containing `.git`) or filesystem root.
pub fn find_repo_workflows_path(cwd: &Path) -> Option<PathBuf> {
    let mut current = if cwd.is_dir() {
        Some(cwd)
    } else {
        cwd.parent()
    };

    while let Some(dir) = current {
        let candidate = dir.join(REPO_WORKFLOWS_REL_PATH);
        if candidate.is_file() {
            return Some(candidate);
        }
        // Stop once we've checked the enclosing Git repo root.
        if dir.join(".git").exists() {
            break;
        }
        current = dir.parent();
    }
    None
}

/// Parses a `workflows.toml` string into a list of `WorkflowTemplate`s.
pub fn parse_workflows_toml(content: &str) -> Result<Vec<WorkflowTemplate>, String> {
    let parsed: WorkflowsFile =
        toml::from_str(content).map_err(|e| format!("TOML parse error: {e}"))?;
    Ok(parsed.workflows)
}

/// Merges global and repo workflow templates.
///
/// Repo templates appear first and override any global template with the same
/// case-insensitive name.
pub fn merge_templates(
    global: Vec<WorkflowTemplate>,
    repo: Vec<WorkflowTemplate>,
) -> Vec<LoadedWorkflowTemplate> {
    let mut merged = Vec::with_capacity(global.len() + repo.len());

    for tmpl in repo {
        merged.push(LoadedWorkflowTemplate {
            template: tmpl,
            source: WorkflowSource::Repo,
        });
    }

    for tmpl in global {
        let overridden = merged
            .iter()
            .any(|existing| existing.template.name.eq_ignore_ascii_case(&tmpl.name));
        if !overridden {
            merged.push(LoadedWorkflowTemplate {
                template: tmpl,
                source: WorkflowSource::Global,
            });
        }
    }

    merged
}

/// Loads and merges global `workflows.toml` and optional repo `.switchboard/workflows.toml`
/// for the given working directory.
pub fn load_workflows_for_cwd(cwd: Option<&Path>) -> WorkflowConfigSnapshot {
    let mut errors = Vec::new();

    let global_path = ensure_global_workflows_file().ok();
    let global_templates = match &global_path {
        Some(path) => match fs::read_to_string(path) {
            Ok(text) => match parse_workflows_toml(&text) {
                Ok(list) => list,
                Err(err) => {
                    errors.push(format!("Global workflows.toml: {err}"));
                    Vec::new()
                }
            },
            Err(err) => {
                errors.push(format!("Could not read global workflows.toml: {err}"));
                Vec::new()
            }
        },
        None => parse_workflows_toml(STARTER_WORKFLOWS_TOML).unwrap_or_default(),
    };

    let repo_path = cwd.and_then(find_repo_workflows_path);
    let repo_templates = match &repo_path {
        Some(path) => match fs::read_to_string(path) {
            Ok(text) => match parse_workflows_toml(&text) {
                Ok(list) => list,
                Err(err) => {
                    errors.push(format!("Repo .switchboard/workflows.toml: {err}"));
                    Vec::new()
                }
            },
            Err(err) => {
                errors.push(format!("Could not read repo workflows.toml: {err}"));
                Vec::new()
            }
        },
        None => Vec::new(),
    };

    WorkflowConfigSnapshot {
        templates: merge_templates(global_templates, repo_templates),
        global_path,
        repo_path,
        error: (!errors.is_empty()).then(|| errors.join(" · ")),
    }
}

/// Saves or updates `template` inside the global `workflows.toml` file atomically.
pub fn save_template_to_global(template: &WorkflowTemplate) -> Result<PathBuf, String> {
    let path = ensure_global_workflows_file()?;
    let existing = fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read global workflows.toml: {e}"))?;
    let mut file: WorkflowsFile = toml::from_str(&existing)
        .map_err(|e| format!("Cannot save while workflows.toml has a syntax error: {e}"))?;

    if let Some(slot) = file
        .workflows
        .iter_mut()
        .find(|w| w.name.eq_ignore_ascii_case(&template.name))
    {
        *slot = template.clone();
    } else {
        file.workflows.push(template.clone());
    }

    let serialized = toml::to_string_pretty(&file)
        .map_err(|e| format!("Failed to serialize workflows.toml: {e}"))?;
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, serialized).map_err(|e| format!("Failed to write temp workflows file: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("Failed to commit workflows.toml: {e}"))?;
    Ok(path)
}

/// Opens a `workflows.toml` file in the user's default OS editor/application.
pub fn open_config_in_editor(path: &Path) {
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg("-t").arg(path).spawn();

    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open").arg(path).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::StepExecutionMode;
    use crate::models::workflow::WorkflowTemplateStep;

    #[test]
    fn parses_starter_workflows_toml() {
        let templates = parse_workflows_toml(STARTER_WORKFLOWS_TOML).expect("valid starter toml");
        assert!(templates.len() >= 3);
        assert_eq!(templates[0].name, "Agent-Kit: Plan -> Ship");
        assert_eq!(templates[0].default_mode, StepExecutionMode::Paste);
        assert_eq!(templates[0].steps.len(), 8);
        assert_eq!(templates[1].name, "PR Ship Checklist");
        assert_eq!(templates[1].steps[0].mode, Some(StepExecutionMode::Run));
    }

    #[test]
    fn reports_error_on_invalid_toml() {
        let err = parse_workflows_toml("[[workflows]\nname = 123").unwrap_err();
        assert!(err.contains("TOML parse error"));
    }

    #[test]
    fn repo_templates_override_global_by_name_case_insensitively() {
        let global = vec![
            WorkflowTemplate {
                name: "Deploy".to_string(),
                default_mode: StepExecutionMode::Paste,
                steps: vec![WorkflowTemplateStep {
                    title: "Global deploy".to_string(),
                    command: Some("echo global".to_string()),
                    mode: None,
                }],
            },
            WorkflowTemplate {
                name: "Lint".to_string(),
                default_mode: StepExecutionMode::Run,
                steps: vec![],
            },
        ];
        let repo = vec![WorkflowTemplate {
            name: "deploy".to_string(),
            default_mode: StepExecutionMode::Run,
            steps: vec![WorkflowTemplateStep {
                title: "Repo deploy".to_string(),
                command: Some("echo repo".to_string()),
                mode: Some(StepExecutionMode::Run),
            }],
        }];

        let merged = merge_templates(global, repo);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].source, WorkflowSource::Repo);
        assert_eq!(merged[0].template.steps[0].title, "Repo deploy");
        assert_eq!(merged[1].source, WorkflowSource::Global);
        assert_eq!(merged[1].template.name, "Lint");
    }

    #[test]
    fn finds_repo_workflows_in_ancestor_and_stops_at_git_root() {
        let base = std::env::temp_dir().join(format!(
            "switchboard-wf-test-{}",
            uuid::Uuid::new_v4()
        ));
        let repo_root = base.join("repo");
        let nested = repo_root.join("src/ui");
        fs::create_dir_all(&nested).unwrap();
        fs::create_dir_all(repo_root.join(".git")).unwrap();

        // Config above repo root should NOT be discovered across .git boundary.
        fs::create_dir_all(base.join(".switchboard")).unwrap();
        fs::write(base.join(REPO_WORKFLOWS_REL_PATH), "workflows = []\n").unwrap();
        assert_eq!(find_repo_workflows_path(&nested), None);

        // Config inside repo root SHOULD be discovered from nested CWD.
        fs::create_dir_all(repo_root.join(".switchboard")).unwrap();
        let expected = repo_root.join(REPO_WORKFLOWS_REL_PATH);
        fs::write(&expected, "workflows = []\n").unwrap();
        assert_eq!(find_repo_workflows_path(&nested), Some(expected));

        let _ = fs::remove_dir_all(&base);
    }
}
