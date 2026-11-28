//! Agent teams: specialists the operator (or the base agent) sets up — a Lister, a
//! Researcher, a Bookkeeper — each with a role, a limited set of tool groups and an
//! optional model. Talking to a specialist runs the same agent loop with only its tools,
//! under the same rule cards and autonomy dial; it can never grant itself more.

use crate::realms::{now_ms, random_hex, RealmError, RealmStore};
use rusqlite::params;
use serde::{Deserialize, Serialize};

/// Tool groups a specialist can be given, and the tools in each.
pub const TOOL_GROUPS: &[(&str, &[&str])] = &[
    (
        "files",
        &[
            "list_files",
            "read_file",
            "write_file",
            "create_folder",
            "move_to_trash",
        ],
    ),
    ("shell", &["run_command"]),
    (
        "web",
        &[
            "browse",
            "run_ghost_tab",
            "list_ghost_tabs",
            "save_ghost_tab",
        ],
    ),
    ("memory", &["remember", "recall"]),
    ("build", &["create_widget", "remove_widget", "create_app"]),
    ("routines", &["schedule_routine"]),
    ("rules", &["propose_rule", "list_rules"]),
    ("look", &["set_appearance"]),
    ("connectors", &["mcp__*"]),
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TeamAgent {
    pub id: String,
    pub name: String,
    /// What this specialist does and how (its instructions).
    pub role: String,
    /// Tool groups (see TOOL_GROUPS).
    pub tools: Vec<String>,
    /// Optional provider/model override ("" = whatever the operator picked).
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    pub created_at: i64,
}

impl TeamAgent {
    /// Tool-name patterns this specialist may use.
    pub fn allowed_tools(&self) -> Vec<String> {
        self.tools
            .iter()
            .filter_map(|g| TOOL_GROUPS.iter().find(|(n, _)| n == g))
            .flat_map(|(_, t)| t.iter().map(|s| s.to_string()))
            .collect()
    }

    /// The part of the system prompt that makes the model this specialist.
    pub fn prompt(&self) -> String {
        format!(
            "## You are {name}\n{role}\n\nYou are one of the operator's Kestrel agents. Stay in your role. Your tools are limited to: {tools}. If a request needs something outside your role or tools, say so in one line and name who should do it (Kestrel, the base agent, can do anything the operator allows).",
            name = self.name,
            role = self.role,
            tools = if self.tools.is_empty() { "none (answer from what you know)".into() } else { self.tools.join(", ") },
        )
    }
}

/// Does `tool` match one of the patterns (`mcp__*` style prefix globs)?
pub fn tool_allowed(patterns: &[String], tool: &str) -> bool {
    patterns.iter().any(|p| match p.strip_suffix('*') {
        Some(prefix) => tool.starts_with(prefix),
        None => p == tool,
    })
}

fn validate(name: &str, role: &str, tools: &[String]) -> Result<(), String> {
    let n = name.trim();
    if !(2..=32).contains(&n.chars().count())
        || !n
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
    {
        return Err("Name the agent with 2–32 letters, numbers, spaces or dashes.".into());
    }
    if n.eq_ignore_ascii_case("kestrel") {
        return Err("\"Kestrel\" is the base agent — pick another name.".into());
    }
    if role.trim().is_empty() || role.chars().count() > 4000 {
        return Err("Describe the agent's role (up to 4000 characters).".into());
    }
    for t in tools {
        if !TOOL_GROUPS.iter().any(|(g, _)| g == t) {
            return Err(format!(
                "Unknown tool group \"{t}\" (use {}).",
                TOOL_GROUPS
                    .iter()
                    .map(|(g, _)| *g)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    Ok(())
}

impl RealmStore {
    pub fn team(&self) -> Result<Vec<TeamAgent>, RealmError> {
        let db = self.db();
        let mut st = db.prepare("SELECT json FROM team_agents ORDER BY created_at")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows
            .flatten()
            .filter_map(|j| serde_json::from_str(&j).ok())
            .collect())
    }

    pub fn team_agent(&self, id_or_name: &str) -> Result<Option<TeamAgent>, RealmError> {
        Ok(self
            .team()?
            .into_iter()
            .find(|a| a.id == id_or_name || a.name.eq_ignore_ascii_case(id_or_name.trim())))
    }

    /// Create a specialist, or update the one with the same name.
    pub fn save_team_agent(
        &self,
        name: &str,
        role: &str,
        tools: &[String],
        provider: &str,
        model: &str,
    ) -> Result<TeamAgent, RealmError> {
        validate(name, role, tools).map_err(RealmError::Invalid)?;
        let existing = self.team_agent(name)?;
        if existing.is_none() && self.team()?.len() >= 24 {
            return Err(RealmError::Invalid(
                "A team can have up to 24 agents.".into(),
            ));
        }
        let mut tools: Vec<String> = tools.to_vec();
        tools.sort();
        tools.dedup();
        let agent = TeamAgent {
            id: existing
                .as_ref()
                .map(|a| a.id.clone())
                .unwrap_or_else(|| format!("agent_{}", random_hex(5))),
            name: name.trim().to_string(),
            role: role.trim().to_string(),
            tools,
            provider: provider.trim().to_string(),
            model: model.trim().to_string(),
            created_at: existing.map(|a| a.created_at).unwrap_or_else(now_ms),
        };
        let json = serde_json::to_string(&agent).map_err(|e| RealmError::Invalid(e.to_string()))?;
        self.db().execute(
            "INSERT INTO team_agents (id, json, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET json=excluded.json",
            params![agent.id, json, agent.created_at],
        )?;
        Ok(agent)
    }

    pub fn delete_team_agent(&self, id: &str) -> Result<bool, RealmError> {
        Ok(self
            .db()
            .execute("DELETE FROM team_agents WHERE id=?1", [id])?
            > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specialists_get_only_their_tools() {
        let s = RealmStore::in_memory().unwrap();
        let a = s
            .save_team_agent(
                "Lister",
                "You list cards on eBay.",
                &["web".into(), "memory".into()],
                "",
                "",
            )
            .unwrap();
        assert!(tool_allowed(&a.allowed_tools(), "browse"));
        assert!(!tool_allowed(&a.allowed_tools(), "run_command"));
        let c = s
            .save_team_agent("Connector", "Uses MCP.", &["connectors".into()], "", "")
            .unwrap();
        assert!(tool_allowed(&c.allowed_tools(), "mcp__ebay__list_item"));
        assert!(
            s.save_team_agent("Kestrel", "x", &[], "", "").is_err(),
            "the base agent's name"
        );
        assert!(s
            .save_team_agent("Hacker", "x", &["root".into()], "", "")
            .is_err());
        assert!(s.save_team_agent("<script>", "x", &[], "", "").is_err());
        // Same name updates in place.
        let a2 = s
            .save_team_agent(
                "lister",
                "You list and price cards.",
                &["web".into()],
                "kilo",
                "kilo-auto/free",
            )
            .unwrap();
        assert_eq!(a2.id, a.id);
        assert_eq!(s.team().unwrap().len(), 2);
        assert!(a2.prompt().contains("You are lister") && a2.prompt().contains("web"));
        assert!(s.delete_team_agent(&a.id).unwrap());
        assert_eq!(s.team().unwrap().len(), 1);
    }
}
