//! Per-tab workflow checklist and reusable TOML template models.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Strongly-typed identifier for an individual checklist step inside a tab workflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkflowStepId(pub Uuid);

impl WorkflowStepId {
    /// Generates a new random workflow step identifier.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for WorkflowStepId {
    fn default() -> Self {
        Self::new()
    }
}

/// Controls how a runnable workflow step is delivered to the active terminal PTY.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepExecutionMode {
    /// Writes the command into the terminal without pressing Enter so the user can review it.
    #[default]
    Paste,
    /// Writes the command followed by Enter (`\r`) to execute immediately.
    Run,
}

impl StepExecutionMode {
    /// Toggles between `Paste` and `Run`.
    pub fn toggled(self) -> Self {
        match self {
            StepExecutionMode::Paste => StepExecutionMode::Run,
            StepExecutionMode::Run => StepExecutionMode::Paste,
        }
    }

    /// Short display label for buttons and badges.
    pub fn label(self) -> &'static str {
        match self {
            StepExecutionMode::Paste => "Paste",
            StepExecutionMode::Run => "Run",
        }
    }
}

/// Where a reusable workflow template was loaded from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowSource {
    /// Loaded from the user's global `workflows.toml`.
    Global,
    /// Loaded from a repository-local `.switchboard/workflows.toml`.
    Repo,
}

/// A single step definition inside a reusable `workflows.toml` template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowTemplateStep {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<StepExecutionMode>,
}

/// A reusable workflow template defined in `workflows.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowTemplate {
    pub name: String,
    #[serde(default)]
    pub default_mode: StepExecutionMode,
    #[serde(default)]
    pub steps: Vec<WorkflowTemplateStep>,
}

/// A loaded workflow template annotated with its origin (`Global` vs `Repo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedWorkflowTemplate {
    pub template: WorkflowTemplate,
    pub source: WorkflowSource,
}

/// A live checklist step attached to a specific terminal tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowStep {
    #[serde(default)]
    pub id: WorkflowStepId,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<StepExecutionMode>,
    #[serde(default)]
    pub done: bool,
}

impl WorkflowStep {
    /// Creates a new unchecked step with an optional terminal command and execution mode override.
    pub fn new(
        title: impl Into<String>,
        command: Option<String>,
        mode: Option<StepExecutionMode>,
    ) -> Self {
        Self {
            id: WorkflowStepId::new(),
            title: title.into(),
            command: command.filter(|c| !c.trim().is_empty()),
            mode,
            done: false,
        }
    }

    /// Resolves the effective execution mode for this step using the workflow's default fallback.
    pub fn effective_mode(&self, default_mode: StepExecutionMode) -> StepExecutionMode {
        self.mode.unwrap_or(default_mode)
    }
}

/// Per-tab active checklist and runnable step list.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TabWorkflow {
    pub name: String,
    #[serde(default)]
    pub default_mode: StepExecutionMode,
    #[serde(default)]
    pub steps: Vec<WorkflowStep>,
}

impl TabWorkflow {
    /// Instantiates a fresh per-tab workflow from a reusable template.
    pub fn from_template(template: &WorkflowTemplate) -> Self {
        Self {
            name: template.name.clone(),
            default_mode: template.default_mode,
            steps: template
                .steps
                .iter()
                .map(|s| WorkflowStep::new(s.title.clone(), s.command.clone(), s.mode))
                .collect(),
        }
    }

    /// Converts this tab workflow into a reusable template for saving to `workflows.toml`.
    pub fn to_template(&self) -> WorkflowTemplate {
        WorkflowTemplate {
            name: if self.name.trim().is_empty() {
                "Custom Workflow".to_string()
            } else {
                self.name.clone()
            },
            default_mode: self.default_mode,
            steps: self
                .steps
                .iter()
                .map(|s| WorkflowTemplateStep {
                    title: s.title.clone(),
                    command: s.command.clone(),
                    mode: s.mode,
                })
                .collect(),
        }
    }

    /// Returns `(completed_count, total_count)` for progress pills and headers.
    pub fn progress(&self) -> (usize, usize) {
        let done = self.steps.iter().filter(|s| s.done).count();
        (done, self.steps.len())
    }

    /// Returns the index of the next unchecked step (preferring runnable steps when `runnable_only` is true).
    pub fn next_step_index(&self, runnable_only: bool) -> Option<usize> {
        self.steps
            .iter()
            .position(|s| !s.done && (!runnable_only || s.command.is_some()))
    }
}
