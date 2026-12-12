//! Kestrel as a connector for Claude (and any MCP client): the Model Context Protocol over
//! plain JSON-RPC. Add the account's private address in claude.ai (Settings → Connectors →
//! Add custom connector) or Claude Code, and the Claude you already use can read and run your
//! Kestrel: tasks, memory, chats, files, apps, routines and the look.
//!
//! Every tool goes through the same risk engine as Kestrel's own agents. Calls arrive with
//! nobody watching inside Kestrel, so anything that would ask for approval is declined with a
//! "needs you" note instead (`AgentCtx::unattended`), and hard limits always apply.

use crate::agent::{self, AgentCtx};
use crate::realms::RealmStore;
use serde_json::{json, Value};
use std::sync::Arc;

pub const PROTOCOL: &str = "2025-06-18";

/// The tools Claude gets: Kestrel's everyday and building tools (no shell, no browser, no
/// saved passwords or cards — those stay inside Kestrel), plus two of its own.
pub const TOOLS: &[&str] = &[
    "add_task",
    "list_tasks",
    "complete_task",
    "move_task",
    "remember",
    "recall",
    "list_files",
    "read_file",
    "write_file",
    "create_folder",
    "create_app",
    "read_app",
    "add_to_app",
    "update_app_item",
    "remove_app_item",
    "import_into_app",
    "create_widget",
    "schedule_routine",
    "set_appearance",
    "propose_rule",
    "list_rules",
    "create_realm",
];

fn extra_specs() -> Vec<Value> {
    vec![
        json!({
            "name": "kestrel_today",
            "description": "Start here. Their Kestrel at a glance: today's date, open tasks (overdue, due, later), their spaces, recent memories and the apps and routines they have. Use it to get their context before helping.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        }),
        json!({
            "name": "search_chats",
            "description": "Search their past conversations — with Kestrel (all spaces) and the Claude chats they brought in — for a word or phrase. Returns matching snippets with dates.",
            "inputSchema": { "type": "object", "properties": { "query": { "type": "string" } }, "required": ["query"], "additionalProperties": false }
        }),
    ]
}

/// The tool list as MCP describes it.
pub fn tool_list() -> Vec<Value> {
    let mut v: Vec<Value> = agent::tool_specs()
        .into_iter()
        .filter(|t| TOOLS.contains(&t.name.as_ref()))
        .map(|t| json!({ "name": t.name, "description": t.description, "inputSchema": t.schema }))
        .collect();
    v.extend(extra_specs());
    v
}

fn today(store: &RealmStore) -> String {
    let realms = store.list().unwrap_or_default();
    let name = |id: &str| {
        realms
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.name.clone())
            .unwrap_or_default()
    };
    let now = chrono::Local::now().date_naive();
    let today = now.format("%Y-%m-%d").to_string();
    let mut out = format!("Today is {} ({today}).\n\n", now.format("%A"));
    let tasks = store.tasks(0).unwrap_or_default();
    let open: Vec<_> = tasks.iter().filter(|t| t.done_at.is_none()).collect();
    out.push_str(&format!("Open tasks ({}):\n", open.len()));
    for t in open.iter().take(40) {
        let when = if t.due.is_empty() {
            String::new()
        } else if t.due < today {
            format!(" — OVERDUE (due {})", t.due)
        } else {
            let day = chrono::NaiveDate::parse_from_str(&t.due, "%Y-%m-%d")
                .map(|d| d.format("%A ").to_string())
                .unwrap_or_default();
            format!(" — due {day}{}", t.due)
        };
        out.push_str(&format!(
            "- {}{when} [{}] (id {})\n",
            t.title,
            name(&t.realm_id),
            t.id
        ));
    }
    if open.is_empty() {
        out.push_str("- none\n");
    }
    out.push_str(&format!(
        "\nSpaces: {}\n",
        realms
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    ));
    let mut mem = Vec::new();
    for r in &realms {
        for m in store
            .memories(&r.id)
            .unwrap_or_default()
            .into_iter()
            .take(15)
        {
            mem.push(format!("- [{}] {}", r.name, m.content));
        }
    }
    if !mem.is_empty() {
        out.push_str("\nWhat Kestrel remembers:\n");
        out.push_str(&mem.into_iter().take(40).collect::<Vec<_>>().join("\n"));
        out.push('\n');
    }
    let apps = store.apps().unwrap_or_default();
    if !apps.is_empty() {
        out.push_str(&format!(
            "\nApps: {}\n",
            apps.iter()
                .map(|a| a.title.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let past = store.past_chat_count().unwrap_or(0);
    if past > 0 {
        out.push_str(&format!(
            "\n{past} past Claude chats are brought in — search them with search_chats.\n"
        ));
    }
    let routines = store.routines(None).unwrap_or_default();
    if !routines.is_empty() {
        out.push_str("\nRoutines:\n");
        for r in routines.iter().take(20) {
            out.push_str(&format!(
                "- {} ({}{})\n",
                r.name,
                crate::routines::describe_schedule(&r.schedule),
                if r.enabled { "" } else { ", paused" }
            ));
        }
    }
    out
}

fn search_chats(store: &RealmStore, query: &str) -> String {
    let mut out = Vec::new();
    for r in store.list().unwrap_or_default() {
        for h in store.search_messages(&r.id, query, 8).unwrap_or_default() {
            let when = chrono::DateTime::from_timestamp_millis(h.at)
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            out.push(format!("- {when} [{}] {}: {}", r.name, h.role, h.snippet));
        }
    }
    let past = store.search_past_chats(query, 10).unwrap_or_default();
    if !past.is_empty() {
        out.push(crate::chats_import::describe(&past));
    }
    if out.is_empty() {
        "No matching conversations.".into()
    } else {
        out.join("\n")
    }
}

fn result(id: &Value, v: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": v })
}

fn error(id: &Value, code: i64, msg: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } })
}

/// Answer one JSON-RPC message. `None` for notifications (the transport replies 202).
/// `ctx` is the account's agent context for its default space, unattended.
pub async fn handle(msg: &Value, ctx: &AgentCtx, store: &Arc<RealmStore>) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL);
            result(
                &id,
                json!({
                    "protocolVersion": if asked.is_empty() { PROTOCOL } else { asked },
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "kestrel", "title": "Kestrel", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": "This is their Kestrel: their tasks, memory, files, apps and routines. Call kestrel_today first for their context. Add to-dos with add_task, save lasting facts with remember, build tools with create_app. Risky actions are declined here and wait for them inside Kestrel."
                }),
            )
        }
        "ping" => result(&id, json!({})),
        "tools/list" => result(&id, json!({ "tools": tool_list() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let (text, is_error) = match name {
                "kestrel_today" => (today(store), false),
                "search_chats" => (
                    search_chats(
                        store,
                        args.get("query").and_then(Value::as_str).unwrap_or(""),
                    ),
                    false,
                ),
                n if TOOLS.contains(&n) => agent::run_tool(n, args, ctx).await,
                other => (format!("Unknown tool {other}."), true),
            };
            result(
                &id,
                json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }),
            )
        }
        "resources/list" => result(&id, json!({ "resources": [] })),
        "prompts/list" => result(&id, json!({ "prompts": [] })),
        _ => error(&id, -32601, "Method not found"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::ApprovalRegistry;
    use crate::risk::Autonomy;

    fn ctx(store: Arc<RealmStore>) -> AgentCtx {
        AgentCtx {
            files: None,
            memory: Some((store, "realm_ebay".into())),
            ghost: None,
            approvals: Arc::new(ApprovalRegistry::default()),
            autonomy: Autonomy::AskRisky,
            unattended: true,
            model: None,
            mcp: None,
            tainted: Default::default(),
            secrets: vec![],
            budget_left: None,
            allow_shell: false,
            wallet: None,
            tools: None,
            today: None,
            connectors: None,
            auto: None,
        }
    }

    #[tokio::test]
    async fn claude_can_list_tools_add_a_task_and_see_it_in_today() {
        let store = Arc::new(RealmStore::in_memory().unwrap());
        let c = ctx(store.clone());
        let init = handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}), &c, &store).await.unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "kestrel");
        assert!(handle(
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            &c,
            &store
        )
        .await
        .is_none());
        let list = handle(
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            &c,
            &store,
        )
        .await
        .unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert!(
            names.contains(&"add_task")
                && names.contains(&"kestrel_today")
                && names.contains(&"search_chats")
        );
        assert!(
            !names.contains(&"run_command") && !names.contains(&"fill_saved_card"),
            "no shell or cards"
        );

        let r = handle(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add_task","arguments":{"title":"Order hoodie samples","due":"2030-01-04"}}}), &c, &store).await.unwrap();
        assert_eq!(r["result"]["isError"], false, "{r}");
        let t = handle(&json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"kestrel_today","arguments":{}}}), &c, &store).await.unwrap();
        let text = t["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("Order hoodie samples — due Friday 2030-01-04"),
            "{text}"
        );
        let bad = handle(&json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"run_command","arguments":{"command":"ls"}}}), &c, &store).await.unwrap();
        assert_eq!(bad["result"]["isError"], true);
        let nf = handle(&json!({"jsonrpc":"2.0","id":6,"method":"nope"}), &c, &store)
            .await
            .unwrap();
        assert_eq!(nf["error"]["code"], -32601);
    }
}
