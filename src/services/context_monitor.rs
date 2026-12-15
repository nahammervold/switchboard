//! Background Git repository inspection for workspace context badges.

use std::path::Path;
use std::process::Command;

use crate::models::GitStatus;

/// Inspects the Git repository containing `dir`, returning branch name and dirty state.
///
/// Uses a single `git --no-optional-locks status --porcelain=v2 --branch` invocation
/// under `LC_ALL=C` so branch name, detached commit OID, and working-tree cleanliness
/// are retrieved in one locale-independent subprocess without contending for `.git/index.lock`.
pub fn inspect_git_status(dir: &Path) -> Option<GitStatus> {
    if !dir.is_dir() {
        return None;
    }

    let output = Command::new("git")
        .env("LC_ALL", "C")
        .args(["--no-optional-locks", "-C"])
        .arg(dir)
        .args([
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=normal",
        ])
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_git_status_output(&stdout)
}

/// Parses the output of `git status --porcelain=v2 --branch`.
pub fn parse_git_status_output(output: &str) -> Option<GitStatus> {
    let mut head: Option<&str> = None;
    let mut oid: Option<&str> = None;
    let mut dirty = false;

    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("# branch.head ") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                head = Some(trimmed);
            }
        } else if let Some(rest) = line.strip_prefix("# branch.oid ") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                oid = Some(trimmed);
            }
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            dirty = true;
        }
    }

    let branch = match head? {
        "(detached)" => match oid.filter(|o| *o != "(initial)") {
            Some(hash) => {
                let short: String = hash.chars().take(7).collect();
                format!("@{short}")
            }
            None => "HEAD".to_string(),
        },
        name => name.to_string(),
    };

    Some(GitStatus { branch, dirty })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clean_branch_with_upstream() {
        let out = "\
# branch.oid 1234567890abcdef1234567890abcdef12345678
# branch.head main
# branch.upstream origin/main
# branch.ab +2 -0
";
        assert_eq!(
            parse_git_status_output(out),
            Some(GitStatus {
                branch: "main".to_string(),
                dirty: false,
            })
        );
    }

    #[test]
    fn parses_dirty_branch_with_modifications_and_untracked() {
        let out = "\
# branch.oid 1234567890abcdef1234567890abcdef12345678
# branch.head feat/live-context
# branch.upstream origin/feat/live-context
1 .M N... 100644 100644 100644 abcdef1 abcdef1 src/main.rs
? notes.txt
";
        let status = parse_git_status_output(out).unwrap();
        assert_eq!(status.branch, "feat/live-context");
        assert!(status.dirty);
        assert_eq!(status.display_label(), "feat/live-context*");
    }

    #[test]
    fn parses_unborn_branch() {
        let out = "\
# branch.oid (initial)
# branch.head main
";
        let status = parse_git_status_output(out).unwrap();
        assert_eq!(status.branch, "main");
        assert!(!status.dirty);
        assert_eq!(status.display_label(), "main");
    }

    #[test]
    fn parses_detached_head_with_short_oid() {
        let out = "\
# branch.oid 9f8e7d6c5b4a32109f8e7d6c5b4a32109f8e7d6c
# branch.head (detached)
1 .M N... 100644 100644 100644 abcdef1 abcdef1 Cargo.toml
";
        assert_eq!(
            parse_git_status_output(out),
            Some(GitStatus {
                branch: "@9f8e7d6".to_string(),
                dirty: true,
            })
        );
    }

    #[test]
    fn parses_local_only_branch_without_upstream() {
        let out = "\
# branch.oid aabbccddeeff00112233445566778899aabbccdd
# branch.head local-experiment
";
        assert_eq!(
            parse_git_status_output(out),
            Some(GitStatus {
                branch: "local-experiment".to_string(),
                dirty: false,
            })
        );
    }

    #[test]
    fn rejects_empty_or_malformed_output() {
        assert_eq!(parse_git_status_output(""), None);
        assert_eq!(parse_git_status_output("# branch.oid 1234567\n"), None);
        assert_eq!(parse_git_status_output("# branch.head \n"), None);
    }
}
