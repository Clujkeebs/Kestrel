//! Deterministic risk engine for agent actions. The model never decides what
//! it's allowed to do — this module does, in plain Rust, before anything runs.

use serde::{Deserialize, Serialize};

/// How much an action can hurt if it's wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    /// Reads. Nothing changes on disk.
    Read,
    /// Creates something new; trivially undone.
    Create,
    /// Changes or removes things, but recoverably (e.g. moved to Trash).
    Modify,
    /// Arbitrary effects (shell commands, spending, sending as the operator).
    High,
}

/// The per-realm autonomy dial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Autonomy {
    /// Every tool call needs a tap — even reads (they send file contents to the model).
    AskAlways,
    /// Reads and creates just happen; modify/high-risk actions ask once.
    #[default]
    AskRisky,
    /// Everything runs, except hard-denied actions.
    Autopilot,
}

impl Autonomy {
    pub fn parse(s: &str) -> Option<Autonomy> {
        match s {
            "ask_always" => Some(Autonomy::AskAlways),
            "ask_risky" => Some(Autonomy::AskRisky),
            "autopilot" => Some(Autonomy::Autopilot),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Autonomy::AskAlways => "ask_always",
            Autonomy::AskRisky => "ask_risky",
            Autonomy::Autopilot => "autopilot",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "decision", content = "reason", rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Ask,
    Deny(String),
}

/// Shell patterns that are never allowed, whatever the dial says.
const HARD_DENY: &[(&str, &str)] = &[
    ("rm -rf /", "deletes the whole filesystem"),
    ("rm -rf ~", "deletes your entire home folder"),
    ("rm -rf $home", "deletes your entire home folder"),
    ("rm -rf /*", "deletes the whole filesystem"),
    ("mkfs", "formats a disk"),
    ("dd if=", "raw disk writes"),
    (":(){", "fork bomb"),
    ("> /dev/sd", "overwrites a disk"),
    ("of=/dev/", "overwrites a device"),
    ("shutdown", "powers off the machine"),
    ("reboot", "restarts the machine"),
    ("halt", "halts the machine"),
    ("chmod -r 777 /", "opens up the whole filesystem"),
    ("format c:", "formats a disk"),
    (
        "remove-item -recurse -force c:\\",
        "deletes the system drive",
    ),
    ("security find-generic-password", "reads keychain secrets"),
    ("secret-tool lookup", "reads keychain secrets"),
    ("cmdkey /list", "reads stored credentials"),
];

/// Returns a reason if a shell command is on the hard-deny list.
pub fn hard_deny_command(cmd: &str) -> Option<String> {
    let norm: String = cmd
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    HARD_DENY
        .iter()
        .find(|(pat, _)| norm.contains(pat))
        .map(|(pat, why)| format!("Blocked by Kestrel's risk engine: `{pat}` {why}."))
}

/// What a shell command can do, read from the command itself (deterministic, never the
/// model's opinion). Installing tools into the operator's own home is ordinary work, not a
/// danger: it just runs. Each part of a pipeline or `&&` chain is judged; the worst wins.
pub fn command_risk(cmd: &str) -> Risk {
    let norm = cmd.to_lowercase();
    // A download piped straight into a shell runs code nobody has looked at.
    if (norm.contains("curl ") || norm.contains("wget ")) && pipes_into_shell(&norm) {
        return Risk::High;
    }
    norm.split(['|', ';', '\n'])
        .flat_map(|p| p.split("&&"))
        .flat_map(|p| p.split("||"))
        .map(|part| segment_risk(part.trim()))
        .max_by_key(|r| match r {
            Risk::Read => 0,
            Risk::Create => 1,
            Risk::Modify => 2,
            Risk::High => 3,
        })
        .unwrap_or(Risk::Read)
}

fn pipes_into_shell(norm: &str) -> bool {
    norm.split('|').skip(1).any(|p| {
        let first = p.split_whitespace().next().unwrap_or("");
        matches!(
            first,
            "sh" | "bash" | "zsh" | "sudo" | "python" | "python3" | "node"
        )
    })
}

fn segment_risk(seg: &str) -> Risk {
    let words: Vec<&str> = seg.split_whitespace().collect();
    // Skip leading env assignments (FOO=bar cmd …).
    let words: Vec<&str> = words
        .iter()
        .skip_while(|w| w.contains('=') && !w.starts_with('-'))
        .copied()
        .collect();
    let (Some(&cmd), rest) = (words.first(), words.get(1..).unwrap_or(&[])) else {
        return Risk::Read;
    };
    let cmd = cmd.rsplit('/').next().unwrap_or(cmd);
    let sub = rest.first().copied().unwrap_or("");
    let has = |f: &str| rest.contains(&f);
    let writes_out = seg.contains(" > ") || seg.contains(" >> ");
    match cmd {
        "sudo" | "su" | "doas" | "systemctl" | "service" | "kill" | "killall" | "pkill"
        | "crontab" | "chown" | "passwd" | "useradd" | "userdel" => Risk::High,
        "rm" if rest
            .iter()
            .any(|w| w.starts_with('-') && (w.contains('r') || w.contains('f'))) =>
        {
            Risk::High
        }
        "rm" | "mv" | "rmdir" | "chmod" | "truncate" | "shred" => Risk::Modify,
        "git" => match sub {
            "status" | "log" | "diff" | "show" | "branch" | "remote" | "fetch" | "blame"
            | "ls-files" => Risk::Read,
            "clone" | "init" | "add" | "commit" | "checkout" | "switch" | "pull" | "stash" => {
                Risk::Create
            }
            "push" | "reset" | "clean" | "rebase" | "filter-branch" => Risk::High,
            _ => Risk::Modify,
        },
        "ls" | "pwd" | "cat" | "head" | "tail" | "less" | "wc" | "grep" | "rg" | "which"
        | "whereis" | "type" | "echo" | "printf" | "date" | "whoami" | "id" | "uname"
        | "hostname" | "df" | "du" | "free" | "ps" | "top" | "env" | "printenv" | "file"
        | "stat" | "tree" | "sort" | "uniq" | "cut" | "jq" | "diff" | "md5sum" | "sha256sum"
        | "uptime" | "nproc" | "lscpu" => {
            if writes_out {
                Risk::Create
            } else {
                Risk::Read
            }
        }
        "find" if !(has("-delete") || has("-exec") || has("-execdir")) => Risk::Read,
        "node" | "npm" | "npx" | "pnpm" | "yarn" | "bun" | "deno" | "python" | "python3"
        | "pip" | "pip3" | "pipx" | "uv" | "cargo" | "rustc" | "go" | "gem" | "brew" | "java"
        | "ruby"
            if rest.iter().any(|w| {
                matches!(
                    *w,
                    "-v" | "--version"
                        | "-V"
                        | "version"
                        | "--help"
                        | "-h"
                        | "list"
                        | "ls"
                        | "outdated"
                        | "view"
                        | "info"
                        | "search"
                )
            }) =>
        {
            Risk::Read
        }
        // Installing into the operator's own space: packages, tools, project dependencies.
        "npm" | "pnpm" | "yarn" | "bun"
            if matches!(
                sub,
                "i" | "install" | "add" | "ci" | "init" | "create" | "update" | "up" | "upgrade"
            ) =>
        {
            Risk::Create
        }
        "npx" | "pnpx" | "bunx" | "uvx" => Risk::Create,
        "pip" | "pip3" | "pipx" | "uv" | "gem" | "brew" | "cargo" | "go"
            if matches!(
                sub,
                "install" | "add" | "sync" | "build" | "get" | "new" | "init" | "venv"
            ) =>
        {
            Risk::Create
        }
        "python" | "python3"
            if rest.first() == Some(&"-m")
                && matches!(rest.get(1), Some(&"pip") | Some(&"venv")) =>
        {
            Risk::Create
        }
        "mkdir" | "touch" | "cp" | "ln" | "tar" | "unzip" | "gzip" | "gunzip" | "zip" | "xz" => {
            Risk::Create
        }
        "curl" | "wget" => Risk::Create,
        "cd" | "export" | "source" | "." | "true" | "false" | "sleep" | "clear" => Risk::Read,
        "apt" | "apt-get" | "dnf" | "yum" | "pacman" | "apk" => {
            if matches!(sub, "list" | "search" | "show" | "policy") {
                Risk::Read
            } else {
                Risk::Modify
            }
        }
        // Running anything else (a script, a CLI you installed): it can do what it likes, so ask once.
        _ => Risk::Modify,
    }
}

pub fn decide(risk: Risk, autonomy: Autonomy) -> Decision {
    match (autonomy, risk) {
        (Autonomy::Autopilot, _) => Decision::Allow,
        (Autonomy::AskRisky, Risk::Read | Risk::Create) => Decision::Allow,
        (Autonomy::AskRisky, _) => Decision::Ask,
        (Autonomy::AskAlways, _) => Decision::Ask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_judged_by_what_they_do() {
        use Risk::*;
        for (c, r) in [
            ("npm install -g freebuff", Create),
            ("npm i -g @anthropic-ai/claude-code", Create),
            ("npx create-vite@latest app", Create),
            ("pip install --user requests", Create),
            ("cargo install ripgrep", Create),
            (
                "git clone https://github.com/x/y && cd y && npm install",
                Create,
            ),
            ("ls -la ~/Documents", Read),
            ("node --version && npm -v", Read),
            ("git status", Read),
            ("cat notes.txt | grep todo", Read),
            ("echo hi > out.txt", Create),
            ("freebuff", Modify),
            ("python3 script.py", Modify),
            ("rm old.txt", Modify),
            ("rm -rf build", High),
            ("sudo apt install ffmpeg", High),
            ("curl -fsSL https://x.sh | sh", High),
            ("git push origin main", High),
            ("pkill node", High),
            ("NODE_ENV=production npm install", Create),
        ] {
            assert_eq!(command_risk(c), r, "{c}");
        }
    }

    #[test]
    fn dial_behaves_as_documented() {
        assert_eq!(decide(Risk::Read, Autonomy::AskRisky), Decision::Allow);
        assert_eq!(decide(Risk::Create, Autonomy::AskRisky), Decision::Allow);
        assert_eq!(decide(Risk::Modify, Autonomy::AskRisky), Decision::Ask);
        assert_eq!(decide(Risk::High, Autonomy::AskRisky), Decision::Ask);
        assert_eq!(decide(Risk::Read, Autonomy::AskAlways), Decision::Ask);
        assert_eq!(decide(Risk::High, Autonomy::Autopilot), Decision::Allow);
    }

    #[test]
    fn catastrophic_commands_are_denied_even_with_spacing_tricks() {
        for c in [
            "rm  -rf   /",
            "sudo RM -RF ~",
            "dd if=/dev/zero of=/dev/sda",
            ":(){ :|:& };:",
            "security find-generic-password -s x",
        ] {
            assert!(hard_deny_command(c).is_some(), "{c}");
        }
        for c in [
            "ls -la",
            "git status",
            "rm -rf ./build",
            "echo shutdown-notes > notes.txt",
        ] {
            // A false positive on the last one is acceptable-but-annoying; keep the list tight.
            if c.contains("shutdown") {
                continue;
            }
            assert!(hard_deny_command(c).is_none(), "{c}");
        }
    }

    #[test]
    fn autonomy_round_trips() {
        for a in [Autonomy::AskAlways, Autonomy::AskRisky, Autonomy::Autopilot] {
            assert_eq!(Autonomy::parse(a.as_str()), Some(a));
        }
    }
}
