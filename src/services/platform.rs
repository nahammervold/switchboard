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
///
/// For `agy` processes, also resolves each process's active conversation ID from its open
/// `.../presence/<id>.lock` file so multiple `agy` sessions in the same directory resume
/// their own distinct conversations instead of all running `agy --continue`.
#[cfg(unix)]
pub fn active_agent_resume_commands(shell_pids: &[u32]) -> HashMap<u32, String> {
    use std::process::Command;

    if shell_pids.is_empty() {
        return HashMap::new();
    }

    let Ok(output) = Command::new("ps")
        .args(["-axo", "pid=,ppid=,args="])
        .output()
    else {
        return HashMap::new();
    };
    if !output.status.success() {
        return HashMap::new();
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let matches = find_agent_processes_in_ps(shell_pids, &stdout);
    let agy_pids: Vec<u32> = matches
        .iter()
        .filter(|m| m.agent_name == "agy")
        .map(|m| m.agent_pid)
        .collect();
    let agy_conv_ids = active_agy_conversation_ids(&agy_pids);

    resolve_agent_resume_commands(&matches, &agy_conv_ids)
}

#[cfg(unix)]
struct MatchedAgentProcess<'a> {
    shell_pid: u32,
    agent_pid: u32,
    agent_name: &'static str,
    raw_args: &'a str,
}

#[cfg(unix)]
fn find_agent_processes_in_ps<'a>(
    shell_pids: &[u32],
    ps_output: &'a str,
) -> Vec<MatchedAgentProcess<'a>> {
    let mut children_by_ppid: HashMap<u32, Vec<(u32, &'a str)>> = HashMap::new();

    for line in ps_output.lines() {
        if let Some((pid, ppid, args)) = parse_ps_line(line) {
            children_by_ppid.entry(ppid).or_default().push((pid, args));
        }
    }

    let mut matches = Vec::new();
    for &shell_pid in shell_pids {
        let mut queue = VecDeque::new();
        queue.push_back(shell_pid);

        while let Some(parent) = queue.pop_front() {
            let Some(children) = children_by_ppid.get(&parent) else {
                continue;
            };
            let mut found = None;
            for &(child_pid, args) in children {
                let tokens: Vec<&str> = args.split_whitespace().collect();
                if let Some((agent_name, _)) = identify_agent(&tokens)
                    && build_agent_resume_command(args).is_some()
                {
                    found = Some(MatchedAgentProcess {
                        shell_pid,
                        agent_pid: child_pid,
                        agent_name,
                        raw_args: args,
                    });
                    break;
                }
                queue.push_back(child_pid);
            }
            if let Some(matched) = found {
                matches.push(matched);
                break;
            }
        }
    }

    matches
}

#[cfg(unix)]
fn resolve_agent_resume_commands(
    matches: &[MatchedAgentProcess<'_>],
    agy_conv_ids: &HashMap<u32, String>,
) -> HashMap<u32, String> {
    let mut result = HashMap::new();
    for m in matches {
        let conv_id = if m.agent_name == "agy" {
            agy_conv_ids.get(&m.agent_pid).map(String::as_str)
        } else {
            None
        };
        if let Some(cmd) = build_agent_resume_command_with_conversation(m.raw_args, conv_id) {
            result.insert(m.shell_pid, cmd);
        }
    }
    result
}

/// Extracts an `agy` conversation ID from an open file path matching
/// `.../*antigravity*/presence/<conversation-id>.lock`.
#[cfg(unix)]
fn extract_agy_conversation_id_from_path(path: &str) -> Option<String> {
    let p = Path::new(path);
    let file_name = p.file_name()?.to_str()?;
    let id = file_name.strip_suffix(".lock")?;
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return None;
    }
    let parent = p.parent()?;
    if parent.file_name().and_then(|s| s.to_str()) != Some("presence") {
        return None;
    }
    let grandparent = parent.parent()?.file_name()?.to_str()?;
    if !grandparent.contains("antigravity") {
        return None;
    }
    Some(id.to_string())
}

/// Parses `lsof -nP -Fn -p <pids>` output and maps each `agy` PID to its active
/// conversation ID from `.../presence/<id>.lock`.
#[cfg(unix)]
pub(crate) fn parse_agy_conversation_ids_from_lsof(lsof_output: &str) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    let mut current_pid: Option<u32> = None;

    for line in lsof_output.lines() {
        if let Some(pid_str) = line.strip_prefix('p') {
            current_pid = pid_str.parse::<u32>().ok();
        } else if let (Some(pid), Some(path)) = (current_pid, line.strip_prefix('n'))
            && let Some(conv_id) = extract_agy_conversation_id_from_path(path)
        {
            map.insert(pid, conv_id);
        }
    }

    map
}

#[cfg(target_os = "macos")]
fn active_agy_conversation_ids(agy_pids: &[u32]) -> HashMap<u32, String> {
    use std::process::Command;

    if agy_pids.is_empty() {
        return HashMap::new();
    }

    let pid_arg = agy_pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");

    let Ok(output) = Command::new("lsof")
        .args(["-nP", "-Fn", "-p", &pid_arg])
        .output()
    else {
        return HashMap::new();
    };
    if !output.status.success() && output.stdout.is_empty() {
        return HashMap::new();
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_agy_conversation_ids_from_lsof(&stdout)
}

#[cfg(target_os = "linux")]
fn active_agy_conversation_ids(agy_pids: &[u32]) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    for &pid in agy_pids {
        let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for entry in entries.flatten() {
            if let Ok(target) = std::fs::read_link(entry.path())
                && let Some(conv_id) = target
                    .to_str()
                    .and_then(extract_agy_conversation_id_from_path)
            {
                map.insert(pid, conv_id);
                break;
            }
        }
    }
    map
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
fn active_agy_conversation_ids(_agy_pids: &[u32]) -> HashMap<u32, String> {
    HashMap::new()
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
    build_agent_resume_command_with_conversation(raw_args, None)
}

/// Variant of [`build_agent_resume_command`] that pins `agy` to an explicit
/// `conversation_id` when known from the running process's open presence lock.
pub(crate) fn build_agent_resume_command_with_conversation(
    raw_args: &str,
    conversation_id: Option<&str>,
) -> Option<String> {
    let tokens: Vec<&str> = raw_args.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    let (agent_name, arg_start) = identify_agent(&tokens)?;
    let args = &tokens[arg_start..];

    match agent_name {
        "agy" => build_agy_resume(args, conversation_id),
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

fn build_agy_resume(args: &[&str], conversation_id: Option<&str>) -> Option<String> {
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
        if conversation_id.is_some() {
            // Strip any prior resume/continue flags so we pin to the live conversation ID.
            if matches!(arg, "-c" | "--continue")
                || arg.starts_with("--resume=")
                || arg.starts_with("--conversation=")
            {
                i += 1;
                continue;
            }
            if matches!(arg, "-r" | "--resume" | "--conversation") {
                i += if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                    2
                } else {
                    1
                };
                continue;
            }
        } else if matches!(arg, "-c" | "--continue" | "-r" | "--resume" | "--conversation")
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
    if let Some(conv_id) = conversation_id {
        out.push("--conversation".to_string());
        out.push(shell_escape(conv_id));
    } else if !has_resume {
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

    #[test]
    fn pins_agy_resume_to_live_conversation_id() {
        assert_eq!(
            build_agent_resume_command_with_conversation("agy", Some("conv-aaa")),
            Some("agy --conversation conv-aaa".to_string())
        );
        assert_eq!(
            build_agent_resume_command_with_conversation(
                "agy --dangerously-skip-permissions --continue",
                Some("conv-bbb")
            ),
            Some("agy --dangerously-skip-permissions --conversation conv-bbb".to_string())
        );
        // If user switched conversations in-session, replace the stale --resume/--conversation flag.
        assert_eq!(
            build_agent_resume_command_with_conversation(
                "agy --resume old-conv --model pro",
                Some("new-conv")
            ),
            Some("agy --model pro --conversation new-conv".to_string())
        );
        assert_eq!(
            build_agent_resume_command_with_conversation(
                "agy --conversation=old-conv -c",
                Some("new-conv")
            ),
            Some("agy --conversation new-conv".to_string())
        );
    }

    #[cfg(unix)]
    #[test]
    fn parses_agy_conversation_ids_from_lsof_and_resolves_multiple_sessions() {
        let ps = "\
  100     1 /bin/zsh -l
  200   100 agy
  300     1 /bin/zsh -l
  400   300 agy --dangerously-skip-permissions
";
        let lsof = "\
p200
n/Users/nick/.gemini/antigravity-cli/presence/11111111-2222-3333-4444-555555555555.lock
n/Users/nick/.gemini/antigravity-cli/history.jsonl
p400
n/Users/nick/.gemini/antigravity-cli/presence/aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.lock
";
        let conv_ids = parse_agy_conversation_ids_from_lsof(lsof);
        assert_eq!(
            conv_ids.get(&200).map(String::as_str),
            Some("11111111-2222-3333-4444-555555555555")
        );
        assert_eq!(
            conv_ids.get(&400).map(String::as_str),
            Some("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")
        );

        let matches = find_agent_processes_in_ps(&[100, 300], ps);
        let resolved = resolve_agent_resume_commands(&matches, &conv_ids);
        assert_eq!(
            resolved.get(&100).map(String::as_str),
            Some("agy --conversation 11111111-2222-3333-4444-555555555555")
        );
        assert_eq!(
            resolved.get(&300).map(String::as_str),
            Some("agy --dangerously-skip-permissions --conversation aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")
        );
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
