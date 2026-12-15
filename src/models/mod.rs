//! Pure domain data models for Switchboard.
//!
//! Keeping data structures independent from GPUI views makes them easy to read,
//! serialize with `serde`, and unit-test with `cargo test`.

pub mod context;
pub mod tab;
pub mod workflow;
pub mod workspace;

pub use context::GitStatus;
pub use tab::{TabId, TabMetadata};
pub use workflow::{
    LoadedWorkflowTemplate, StepExecutionMode, TabWorkflow, WorkflowSource, WorkflowStep,
    WorkflowStepId, WorkflowTemplate, WorkflowTemplateStep,
};
pub use workspace::{
    Workspace, WorkspaceColor, WorkspaceGroup, WorkspaceGroupId, WorkspaceIcon, WorkspaceId,
};
