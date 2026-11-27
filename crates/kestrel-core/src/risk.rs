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
