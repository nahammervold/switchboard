//! OS-specific process inspection helpers.
//!
//! Using `#[cfg(target_os = ...)]` isolates platform-specific code behind a
//! single clean function signature — a standard Rust cross-platform pattern.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

/// Returns the current working directory of process `pid`, if accessible.
///
/// This complements `OSC 7` so Switchboard tracks `cd` changes even in shells
/// that don't have an `OSC 7` prompt hook configured.
#[cfg(target_os = "macos")]
pub fn process_cwd(pid: u32) -> Option<PathBuf> {
    use std::process::Command;

    let output = Command::new("lsof")
        .args(["-a", "-d", "cwd", "-Fn", "-p", &pid.to_string()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        if let Some(path) = line.strip_prefix('n') {
            let p = PathBuf::from(path);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub fn process_cwd(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn process_cwd(_pid: u32) -> Option<PathBuf> {
    None
}

/// Inspects the OS process tree once and returns a map of `shell_pid -> resume_command`
/// for any shell currently running an interactive coding agent CLI (`agy`, `claude`,
/// `codex`, or `gemini`).
#[cfg(unix)]
pub fn active_agent_resume_commands(shell_pids: &[u32]) -> HashMap<u32, String> {
    use std::process::Command;

    let mut result = HashMap::new();
    if shell_pids.is_empty() {
        return result;
    }

    let Ok(output) = Command::new("ps")
        .args(["-axo", "pid=,ppid=,args="])
        .output()
    else {
        return result;
    };
    if !output.status.success() {
        return result;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut children_by_ppid: HashMap<u32, Vec<(u32, &str)>> = HashMap::new();

    for line in stdout.lines() {
        if let Some((pid, ppid, args)) = parse_ps_line(line) {
            children_by_ppid.entry(ppid).or_default().push((pid, args));
        }
    }

    for &shell_pid in shell_pids {
        let mut queue = VecDeque::new();
        queue.push_back(shell_pid);

        while let Some(parent) = queue.pop_front() {
            let Some(children) = children_by_ppid.get(&parent) else {
                continue;
            };
            let mut found = None;
            for &(child_pid, args) in children {
                if let Some(cmd) = build_agent_resume_command(args) {
                    found = Some(cmd);
                    break;
                }
                queue.push_back(child_pid);
            }
            if let Some(cmd) = found {
                result.insert(shell_pid, cmd);
                break;
            }
        }
    }

    result
}

#[cfg(not(unix))]
pub fn active_agent_resume_commands(_shell_pids: &[u32]) -> HashMap<u32, String> {
    HashMap::new()
}

/// Returns a short description of an active child process running under `shell_pid`,
/// or `None` if the shell is idle at its prompt.
///
/// Used by Switchboard's busy-tab close confirmation before terminating a tab.
#[cfg(unix)]
pub fn foreground_child_command(shell_pid: u32) -> Option<String> {
    use std::process::Command;

    let output = Command::new("ps")
        .args(["-axo", "pid=,ppid=,args="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    find_busy_child_in_ps(shell_pid, &stdout)
}

#[cfg(not(unix))]
pub fn foreground_child_command(_shell_pid: u32) -> Option<String> {
    None
}

/// Extracts a concise command label for the first active child process of `shell_pid`
/// from `ps -axo pid=,ppid=,args=` output.
#[cfg(unix)]
pub(crate) fn find_busy_child_in_ps(shell_pid: u32, ps_output: &str) -> Option<String> {
    for line in ps_output.lines() {
        if let Some((pid, ppid, args)) = parse_ps_line(line)
            && ppid == shell_pid
            && pid != shell_pid
        {
            let trimmed = args.trim();
            if trimmed.is_empty() {
                continue;
            }
            // Show basename of the executable plus its first arguments for readability.
            let mut parts = trimmed.split_whitespace();
            let exe = parts.next().map(basename).unwrap_or(trimmed);
            let rest: Vec<&str> = parts.collect();
            let summary = if rest.is_empty() {
                exe.to_string()
            } else {
                format!("{exe} {}", rest.join(" "))
            };
            const MAX_LEN: usize = 52;
            if summary.chars().count() > MAX_LEN {
                let clipped: String = summary.chars().take(MAX_LEN - 1).collect();
                return Some(format!("{clipped}…"));
            }
            return Some(summary);
        }
    }
    None
}

/// Parses a single line of `ps -axo pid=,ppid=,args=` into `(pid, ppid, args)`.
#[cfg(unix)]
fn parse_ps_line(line: &str) -> Option<(u32, u32, &str)> {
    let s = line.trim_start();
    let pid_end = s.find(char::is_whitespace)?;
    let pid: u32 = s[..pid_end].parse().ok()?;

    let s = s[pid_end..].trim_start();
    let ppid_end = s.find(char::is_whitespace)?;
    let ppid: u32 = s[..ppid_end].parse().ok()?;

    let args = s[ppid_end..].trim_start();
    if args.is_empty() {
        return None;
    }
    Some((pid, ppid, args))
}

/// Given a raw process command line, returns a shell command that will resume the
/// interactive agent session if the process is a supported coding agent CLI.
pub fn build_agent_resume_command(raw_args: &str) -> Option<String> {
    let tokens: Vec<&str> = raw_args.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    let (agent_name, arg_start) = identify_agent(&tokens)?;
    let args = &tokens[arg_start..];

    match agent_name {
        "agy" => build_agy_resume(args),
        "claude" => build_claude_resume(args),
        "codex" => build_codex_resume(args),
        "gemini" => build_gemini_resume(args),
        _ => None,
    }
}

fn identify_agent<'a>(tokens: &[&'a str]) -> Option<(&'static str, usize)> {
    let first = basename(tokens[0]);
    if let Some(agent) = match_agent_name(first) {
        return Some((agent, 1));
    }

    // Handle runtime wrappers such as `node /path/to/gemini ...` or `env agy ...`.
    if matches!(first, "node" | "bun" | "deno" | "env") {
        for (idx, &tok) in tokens.iter().enumerate().skip(1) {
            if tok.starts_with('-') {
                continue;
            }
            if let Some(agent) = match_agent_name(basename(tok)) {
                return Some((agent, idx + 1));
            }
            break;
        }
    }

    None
}

fn match_agent_name(name: &str) -> Option<&'static str> {
    match name {
        "agy" => Some("agy"),
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        "gemini" => Some("gemini"),
        _ => None,
    }
}

fn basename(token: &str) -> &str {
    Path::new(token)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(token)
}

fn build_agy_resume(args: &[&str]) -> Option<String> {
    const NON_INTERACTIVE_SUBCOMMANDS: &[&str] = &[
        "acp",
        "agent",
        "agents",
        "changelog",
        "conversations",
        "help",
        "install",
        "login",
        "logout",
        "mcp",
        "mic-serve",
        "models",
        "plugin",
        "plugins",
    ];

    if let Some(&first) = args.first() {
        if NON_INTERACTIVE_SUBCOMMANDS.contains(&first) {
            return None;
        }
    }

    let mut filtered = Vec::new();
    let mut has_resume = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i];
        if matches!(arg, "-p" | "--print" | "--prompt" | "-h" | "--help" | "-v" | "--version")
            || arg.starts_with("--print=")
            || arg.starts_with("--prompt=")
        {
            return None;
        }
        if matches!(arg, "-i" | "--prompt-interactive") {
            // Skip the initial interactive prompt value so it isn't re-sent on resume.
            i += if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                2
            } else {
                1
            };
            continue;
        }
        if arg.starts_with("--prompt-interactive=") {
            i += 1;
            continue;
        }
        if matches!(arg, "-c" | "--continue" | "-r" | "--resume" | "--conversation")
            || arg.starts_with("--resume=")
            || arg.starts_with("--conversation=")
        {
            has_resume = true;
        }
        filtered.push(arg);
        i += 1;
    }

    let mut out = vec!["agy".to_string()];
    out.extend(filtered.into_iter().map(shell_escape));
    if !has_resume {
        out.push("--continue".to_string());
    }
    Some(out.join(" "))
}

fn build_claude_resume(args: &[&str]) -> Option<String> {
    const NON_INTERACTIVE_SUBCOMMANDS: &[&str] =
        &["config", "doctor", "login", "logout", "mcp", "update"];

    if let Some(&first) = args.first() {
        if NON_INTERACTIVE_SUBCOMMANDS.contains(&first) {
            return None;
        }
    }

    let mut filtered = Vec::new();
    let mut has_resume = false;
    for &arg in args {
        if matches!(arg, "-p" | "--print" | "-h" | "--help" | "-v" | "--version")
            || arg.starts_with("--print=")
        {
            return None;
        }
        if matches!(arg, "-c" | "--continue" | "-r" | "--resume") || arg.starts_with("--resume=") {
            has_resume = true;
        }
        filtered.push(arg);
    }

    let mut out = vec!["claude".to_string()];
    out.extend(filtered.into_iter().map(shell_escape));
    if !has_resume {
        out.push("--continue".to_string());
    }
    Some(out.join(" "))
}

fn build_codex_resume(args: &[&str]) -> Option<String> {
    if let Some(&first) = args.first() {
        if matches!(first, "exec" | "login" | "logout" | "help") {
            return None;
        }
    }
    if args.iter().any(|&a| matches!(a, "-h" | "--help" | "-V" | "--version")) {
        return None;
    }

    let mut out = vec!["codex".to_string()];
    if args.contains(&"resume") {
        out.extend(args.iter().copied().map(shell_escape));
    } else {
        out.push("resume".to_string());
        out.push("--last".to_string());
        out.extend(args.iter().copied().map(shell_escape));
    }
    Some(out.join(" "))
}

fn build_gemini_resume(args: &[&str]) -> Option<String> {
    let mut filtered = Vec::new();
    let mut has_resume = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i];
        if matches!(
            arg,
            "-p" | "--prompt" | "-h" | "--help" | "-v" | "--version" | "--list-sessions" | "--delete-session"
        ) || arg.starts_with("--prompt=")
        {
            return None;
        }
        if matches!(arg, "-i" | "--prompt-interactive") {
            i += if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                2
            } else {
                1
            };
            continue;
        }
        if arg.starts_with("--prompt-interactive=") {
            i += 1;
            continue;
        }
        if matches!(arg, "-r" | "--resume") || arg.starts_with("--resume=") {
            has_resume = true;
        }
        filtered.push(arg);
        i += 1;
    }

    let mut out = vec!["gemini".to_string()];
    out.extend(filtered.into_iter().map(shell_escape));
    if !has_resume {
        out.push("--resume".to_string());
        out.push("latest".to_string());
    }
    Some(out.join(" "))
}

fn shell_escape(token: &str) -> String {
    let safe = !token.is_empty()
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b'=' | b':' | b'@' | b'+'));
    if safe {
        token.to_string()
    } else {
        format!("'{}'", token.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_agy_resume_commands() {
        assert_eq!(
            build_agent_resume_command("agy"),
            Some("agy --continue".to_string())
        );
        assert_eq!(
            build_agent_resume_command("/Users/nick/.local/bin/agy --dangerously-skip-permissions"),
            Some("agy --dangerously-skip-permissions --continue".to_string())
        );
        assert_eq!(
            build_agent_resume_command("agy --dangerously-skip-permissions --continue"),
            Some("agy --dangerously-skip-permissions --continue".to_string())
        );
        assert_eq!(
            build_agent_resume_command("agy --resume conv-123"),
            Some("agy --resume conv-123".to_string())
        );
        assert_eq!(build_agent_resume_command("agy --print hello"), None);
        assert_eq!(build_agent_resume_command("agy conversations list"), None);
    }

    #[test]
    fn builds_other_agent_resume_commands() {
        assert_eq!(
            build_agent_resume_command("claude --dangerously-skip-permissions"),
            Some("claude --dangerously-skip-permissions --continue".to_string())
        );
        assert_eq!(
            build_agent_resume_command("node /Users/nick/.nvm/bin/gemini --skip-trust"),
            Some("gemini --skip-trust --resume latest".to_string())
        );
        assert_eq!(
            build_agent_resume_command("codex"),
            Some("codex resume --last".to_string())
        );
        assert_eq!(build_agent_resume_command("zsh -l"), None);
    }

    #[cfg(unix)]
    #[test]
    fn detects_busy_child_process_for_shell() {
        let ps = "\
  100     1 /bin/zsh -l
  205   100 /usr/local/bin/cargo test --all
  300     1 /bin/zsh -l
";
        assert_eq!(
            find_busy_child_in_ps(100, ps).as_deref(),
            Some("cargo test --all")
        );
        assert_eq!(find_busy_child_in_ps(300, ps), None);
    }
}
