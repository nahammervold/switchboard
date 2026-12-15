//! Live workspace context models (Git repository status).

/// Snapshot of a Git repository's current branch and working-tree cleanliness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitStatus {
    pub branch: String,
    pub dirty: bool,
}

impl GitStatus {
    /// Formats the branch for compact UI display (e.g. `main*` or `feat/nav`).
    pub fn display_label(&self) -> String {
        if self.dirty {
            format!("{}*", self.branch)
        } else {
            self.branch.clone()
        }
    }
}
