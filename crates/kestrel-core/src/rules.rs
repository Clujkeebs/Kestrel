//! Rule cards: the operator's own limits, as strict data enforced in Rust.
//!
//! The operator writes a rule in plain words; the agent asks what's unclear and
//! *proposes* a compiled card (`propose_rule`). A proposal is only a draft: it takes
//! effect when the operator approves it in the UI, and the agent can never approve,
//! edit or delete a card. Every tool call is described by deterministic facts
//! (`facts_of`): action labels like `shell.run` or `trade.order` plus fields like
//! `amount_usd`, `venue`, `domain`. Active cards are checked against those facts before
//! anything runs; the strictest result wins (block > ask > allow).
//!
//! Conservative by design: a `require` condition on a field the call doesn't carry
//! counts as *not met* — if Kestrel can't prove a trade is under your cap, it isn't.

use crate::realms::{now_ms, random_hex, RealmError, RealmStore};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Allow,
    Ask,
    Block,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cond {
    /// A fact field (`amount_usd`, `venue`, `domain`, `command`, `path`, `recipient`,
    /// `leverage`, …) or a window: `sum_24h:amount_usd`, `count_24h`, `count_1h`.
    pub field: String,
    /// eq | ne | lt | lte | gt | gte | in | not_in | contains | starts_with
    pub op: String,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    /// Action globs this card is about: `trade.*`, `message.send`, `mcp.ebay.*`, `*`.
    pub when: Vec<String>,
    /// Only in this realm (`None` = every realm).
    #[serde(default)]
    pub realm: Option<String>,
    /// Conditions that must all hold. Empty = the card applies to every matching action.
    #[serde(default)]
    pub require: Vec<Cond>,
    /// What happens when a `require` condition fails.
    #[serde(default = "default_violation")]
    pub on_violation: Effect,
    /// What happens when every condition holds (none = no opinion; the autonomy dial decides).
    #[serde(default)]
    pub on_match: Option<Effect>,
}

fn default_violation() -> Effect {
    Effect::Block
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RuleCard {
    pub id: String,
    /// The operator's words (or a short title).
    pub title: String,
    pub rule: Rule,
    /// draft (proposed, waiting for the operator) | active | off
    pub status: String,
    /// Deterministic plain-language reading of `rule`.
    pub reads: String,
    pub created_at: i64,
}

/// What Kestrel knows for sure about one action.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ActionFacts {
    /// The primary label first, then categories it also counts as.
    pub actions: Vec<String>,
    pub fields: Map<String, Value>,
}

const OPS: &[&str] = &[
    "eq",
    "ne",
    "lt",
    "lte",
    "gt",
    "gte",
    "in",
    "not_in",
    "contains",
    "starts_with",
];

fn domain_of(url: &str) -> Option<String> {
    reqwest::Url::parse(url)
        .ok()?
        .host_str()
        .map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
}

fn num_field(input: &Value, keys: &[&str]) -> Option<f64> {
    let o = input.as_object()?;
    keys.iter().find_map(|k| {
        o.get(*k).and_then(|v| {
            v.as_f64().or_else(|| {
                v.as_str()
                    .and_then(|s| s.trim().trim_start_matches('$').parse().ok())
            })
        })
    })
}

/// Describe a tool call as facts. Pure and deterministic.
pub fn facts_of(tool: &str, input: &Value) -> ActionFacts {
    let s = |k: &str| {
        input
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let mut fields = Map::new();
    let mut put = |k: &str, v: Value| {
        fields.insert(k.to_string(), v);
    };
    let primary = match tool {
        "run_command" => {
            put("command", Value::String(s("command")));
            "shell.run".to_string()
        }
        "read_file" | "list_files" => {
            put("path", Value::String(s("path")));
            "file.read".into()
        }
        "write_file" | "create_folder" => {
            put(
                "path",
                Value::String(if tool == "write_file" {
                    s("path")
                } else {
                    s("parent")
                }),
            );
            "file.write".into()
        }
        "move_to_trash" => {
            put("path", Value::String(s("path")));
            "file.delete".into()
        }
        "web_search" | "sold_prices" => {
            put("query", Value::String(s("query")));
            "web.browse".into()
        }
        "browse" => {
            put("url", Value::String(s("url")));
            if let Some(d) = domain_of(&s("url")) {
                put("domain", Value::String(d));
            }
            "web.browse".into()
        }
        "run_ghost_tab" => {
            put("recipe", Value::String(s("name")));
            "web.act".into()
        }
        "save_ghost_tab" => "web.recipe".into(),
        "list_ghost_tabs" => "web.read".into(),
        "search_email" => "email.read".into(),
        // Sending as them: one card ("never message anyone as me") covers it like any connector.
        "send_email" => {
            put("recipient", Value::String(s("to")));
            if let Some(d) = s("to").rsplit('@').next().filter(|d| d.contains('.')) {
                put("domain", Value::String(d.trim().to_ascii_lowercase()));
            }
            "message.send".into()
        }
        // A link on their own Stripe moves no money until a client pays it, so it's not
        // `money.pay` (which would ask before every link).
        "create_payment_link" => "payment.link".into(),
        "create_widget" | "remove_widget" => "os.widget".into(),
        "create_app" => "os.app".into(),
        "set_appearance" => "os.appearance".into(),
        "remember" => "memory.save".into(),
        "recall" => "memory.read".into(),
        "schedule_routine" => "routine.schedule".into(),
        "propose_rule" | "list_rules" => "rules.draft".into(),
        other => {
            if let Some(rest) = other.strip_prefix("mcp__") {
                let (server, name) = rest.split_once("__").unwrap_or((rest, ""));
                format!(
                    "mcp.{}.{}",
                    server.to_ascii_lowercase(),
                    name.to_ascii_lowercase()
                )
            } else {
                format!("tool.{other}")
            }
        }
    };
    // Plain scalar inputs of connector tools become fields too (venue, symbol, to, leverage…).
    if primary.starts_with("mcp.") {
        if let Some(o) = input.as_object() {
            for (k, v) in o {
                if v.is_string() || v.is_number() || v.is_boolean() {
                    fields.entry(k.to_ascii_lowercase()).or_insert(v.clone());
                }
            }
        }
    }
    // A billing period makes a cost recurring ("$20 / month").
    if let Some(p) = [
        "period",
        "interval",
        "billing_period",
        "billing_cycle",
        "recurring",
    ]
    .iter()
    .find_map(|k| input.get(*k).and_then(Value::as_str))
    {
        fields.insert("period".into(), Value::String(p.to_ascii_lowercase()));
    }
    if let Some(a) = num_field(
        input,
        &[
            "amount_usd",
            "amount",
            "usd",
            "price",
            "total",
            "cost",
            "notional",
            "value",
        ],
    ) {
        fields.insert("amount_usd".into(), serde_json::json!(a));
    }
    // Categories, so one card covers every connector that does the same kind of thing.
    let name = tool.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let mut actions = vec![primary.clone()];
    if primary.starts_with("mcp.") || primary.starts_with("tool.") {
        if has(&["trade", "order", "buy", "sell", "swap", "position"]) {
            actions.push("trade.order".into());
        }
        if has(&[
            "pay",
            "charge",
            "transfer",
            "payout",
            "refund",
            "invoice",
            "checkout",
            "purchase",
            "subscription",
        ]) {
            actions.push("money.pay".into());
        }
        if tool == "fill_saved_card" && !actions.iter().any(|a| a == "money.pay") {
            actions.push("money.pay".into());
        }
        if has(&[
            "send", "email", "message", "reply", "post", "tweet", "publish", "dm", "comment",
        ]) {
            actions.push("message.send".into());
        }
        if has(&["delete", "remove", "cancel", "destroy", "drop", "archive"]) {
            actions.push("data.delete".into());
        }
        if has(&[
            "signup",
            "sign_up",
            "register",
            "create_account",
            "subscribe",
            "subscription",
            "enroll",
            "start_trial",
            "upgrade_plan",
        ]) {
            actions.push("account.signup".into());
        }
    }
    if primary == "file.delete" {
        actions.push("data.delete".into());
    }
    ActionFacts { actions, fields }
}

/// `trade.*` matches `trade.order`; `*` matches everything; otherwise exact.
pub fn glob_match(pattern: &str, action: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some("") => true,
        Some(prefix) => action.starts_with(prefix),
        None => pattern == action,
    }
}

impl Rule {
    pub fn validate(&self) -> Result<(), String> {
        if self.when.is_empty() || self.when.len() > 20 {
            return Err("A rule needs 1–20 action patterns in `when`.".into());
        }
        for w in &self.when {
            let ok = !w.is_empty()
                && w.len() <= 80
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '*'))
                && w.find('*').is_none_or(|i| i == w.len() - 1);
            if !ok {
                return Err(format!(
                    "\"{w}\" isn't an action pattern (like trade.* or message.send)."
                ));
            }
        }
        if self.require.len() > 12 {
            return Err("Keep a rule to 12 conditions or fewer.".into());
        }
        for c in &self.require {
            if !OPS.contains(&c.op.as_str()) {
                return Err(format!(
                    "Unknown comparison \"{}\" (use {}).",
                    c.op,
                    OPS.join(", ")
                ));
            }
            let window =
                c.field.starts_with("sum_24h:") || c.field == "count_24h" || c.field == "count_1h";
            if window && !matches!(c.op.as_str(), "lt" | "lte" | "gt" | "gte" | "eq") {
                return Err(
                    "Windows (sum_24h, count_24h, count_1h) compare with lt, lte, gt, gte or eq."
                        .into(),
                );
            }
            if matches!(c.op.as_str(), "lt" | "lte" | "gt" | "gte") && !c.value.is_number() {
                return Err(format!("\"{}\" compares with a number.", c.field));
            }
            if matches!(c.op.as_str(), "in" | "not_in") && !c.value.is_array() {
                return Err(format!("\"{}\" {} needs a list.", c.field, c.op));
            }
            if c.field.is_empty() || c.field.len() > 60 {
                return Err("Every condition needs a field.".into());
            }
        }
        if self.require.is_empty() && self.on_match.is_none() {
            return Err(
                "This rule doesn't do anything: add conditions or say what happens on a match."
                    .into(),
            );
        }
        if self.on_violation == Effect::Allow {
            return Err("Breaking a rule can ask or block, not allow.".into());
        }
        Ok(())
    }

    /// A deterministic, plain-language reading of the card ("For payments: only if the amount
    /// is at most $500 and the place is one of Coinbase, Kraken"), never field keys (review 142:
    /// "amount_usd is at most 500 and venue is one of" was shown to a handyman).
    pub fn reads(&self) -> String {
        let scope = match &self.realm {
            Some(r) => format!(" in the space {r}"),
            None => String::new(),
        };
        let effect = |e: Effect| match e {
            Effect::Allow => "do it without asking",
            Effect::Ask => "ask you first",
            Effect::Block => "block it",
        };
        let cond = |c: &Cond| {
            let field = if let Some(f) = c.field.strip_prefix("sum_24h:") {
                format!(
                    "the last 24 hours' total of {} (including this one)",
                    field_words(f).trim_start_matches("the ")
                )
            } else if c.field == "count_24h" {
                "the number of these in 24 hours (including this one)".into()
            } else if c.field == "count_1h" {
                "the number of these in an hour (including this one)".into()
            } else {
                field_words(&c.field)
            };
            let op = match c.op.as_str() {
                "eq" => "is",
                "ne" => "is not",
                "lt" => "is under",
                "lte" => "is at most",
                "gt" => "is over",
                "gte" => "is at least",
                "in" => "is one of",
                "not_in" => "is none of",
                "contains" => "contains",
                _ => "starts with",
            };
            format!("{field} {op} {}", value_words(&c.field, &c.value))
        };
        let mut out = format!(
            "For {}{scope}: ",
            self.when
                .iter()
                .map(|k| action_words(k))
                .collect::<Vec<_>>()
                .join(", ")
        );
        if self.require.is_empty() {
            out.push_str(effect(self.on_match.unwrap_or(Effect::Ask)));
        } else {
            out.push_str(&format!(
                "only if {}; otherwise {}",
                self.require
                    .iter()
                    .map(cond)
                    .collect::<Vec<_>>()
                    .join(" and "),
                effect(self.on_violation)
            ));
            if let Some(m) = self.on_match {
                out.push_str(&format!("; when it fits, {}", effect(m)));
            }
        }
        out.push('.');
        out
    }
}

/// An action kind ("message.send", "mcp.zapier.*") in words for the rule card.
pub fn action_words(kind: &str) -> String {
    let fixed = match kind {
        "*" => "everything",
        "message.send" => "sending messages as you",
        "money.pay" | "money.*" => "spending money",
        "trade.order" | "trade.*" => "placing trades",
        "account.signup" => "signing up for accounts",
        "data.delete" | "file.delete" => "deleting things",
        "file.write" => "writing files",
        "file.read" => "reading files",
        "email.read" => "reading your email",
        "shell.run" => "running commands",
        "web.browse" | "web.read" => "reading the web",
        "web.act" => "clicking and typing on websites",
        "web.recipe" => "saving web routines",
        "os.app" => "building apps",
        "os.widget" => "changing widgets",
        "os.appearance" => "changing the look",
        "routine.schedule" => "scheduling routines",
        "memory.save" => "saving memories",
        "memory.read" => "reading memories",
        "rules.draft" => "drafting rules",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_string();
    }
    if let Some(rest) = kind.strip_prefix("mcp.") {
        let (server, tool) = rest.split_once('.').unwrap_or((rest, "*"));
        let server = server.trim_end_matches('*');
        let name = if server.is_empty() {
            "a connected service".to_string()
        } else {
            let mut c = server.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        };
        return if tool == "*" || tool.is_empty() {
            format!("anything through {name}")
        } else {
            format!("{} on {name}", tool.replace('_', " "))
        };
    }
    kind.replace(['.', '_'], " ")
}

fn cmp(field: Option<&Value>, op: &str, want: &Value) -> bool {
    let Some(have) = field else {
        return op == "ne" || op == "not_in"; // unknown is "not equal", never "under the cap"
    };
    let num = |v: &Value| v.as_f64();
    let text = |v: &Value| match v {
        Value::String(s) => s.to_ascii_lowercase(),
        other => other.to_string().to_ascii_lowercase(),
    };
    match op {
        "eq" => num(have)
            .zip(num(want))
            .map_or(text(have) == text(want), |(a, b)| a == b),
        "ne" => num(have)
            .zip(num(want))
            .map_or(text(have) != text(want), |(a, b)| a != b),
        "lt" => num(have).zip(num(want)).is_some_and(|(a, b)| a < b),
        "lte" => num(have).zip(num(want)).is_some_and(|(a, b)| a <= b),
        "gt" => num(have).zip(num(want)).is_some_and(|(a, b)| a > b),
        "gte" => num(have).zip(num(want)).is_some_and(|(a, b)| a >= b),
        "in" => want
            .as_array()
            .is_some_and(|l| l.iter().any(|w| text(w) == text(have))),
        "not_in" => want
            .as_array()
            .is_some_and(|l| !l.iter().any(|w| text(w) == text(have))),
        "contains" => text(have).contains(&text(want)),
        "starts_with" => text(have).starts_with(&text(want)),
        _ => false,
    }
}

/// Past actions (in a window) for counters and totals.
pub trait Ledger {
    /// (count, sum of `field`) of executed actions matching any of `when` since `since_ms`.
    fn window(&self, realm: &str, when: &[String], field: &str, since_ms: i64) -> (f64, f64);
}

/// One card's verdict on one action: `None` = the card doesn't apply or has no opinion.
pub fn evaluate(
    rule: &Rule,
    realm: &str,
    facts: &ActionFacts,
    ledger: &dyn Ledger,
) -> Option<Effect> {
    if rule.realm.as_deref().is_some_and(|r| r != realm) {
        return None;
    }
    if !rule
        .when
        .iter()
        .any(|w| facts.actions.iter().any(|a| glob_match(w, a)))
    {
        return None;
    }
    let now = now_ms();
    let ok = rule.require.iter().all(|c| {
        let value = if let Some(f) = c.field.strip_prefix("sum_24h:") {
            let this = facts.fields.get(f).and_then(Value::as_f64);
            this.map(|t| {
                let (_, past) = ledger.window(realm, &rule.when, f, now - 86_400_000);
                serde_json::json!(past + t)
            })
        } else if c.field == "count_24h" || c.field == "count_1h" {
            let span = if c.field == "count_1h" {
                3_600_000
            } else {
                86_400_000
            };
            let (n, _) = ledger.window(realm, &rule.when, "", now - span);
            Some(serde_json::json!(n + 1.0))
        } else {
            facts.fields.get(&c.field).cloned()
        };
        cmp(value.as_ref(), &c.op, &c.value)
    });
    if ok {
        rule.on_match
    } else {
        Some(rule.on_violation)
    }
}

/// The combined verdict of every active card: strictest wins, with the card that decided.
pub fn verdict<'a>(
    cards: &'a [RuleCard],
    realm: &str,
    facts: &ActionFacts,
    ledger: &dyn Ledger,
) -> Option<(Effect, &'a RuleCard)> {
    cards
        .iter()
        .filter(|c| c.status == "active")
        .filter_map(|c| evaluate(&c.rule, realm, facts, ledger).map(|e| (e, c)))
        .max_by_key(|(e, _)| *e)
}

/// An example action for testing a draft: an action label and its fields.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Example {
    pub action: String,
    #[serde(default)]
    pub fields: Map<String, Value>,
}

impl RealmStore {
    pub fn rule_cards(&self) -> Result<Vec<RuleCard>, RealmError> {
        let db = self.db();
        let mut st = db.prepare("SELECT json, status FROM rule_cards ORDER BY created_at")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = vec![];
        for row in rows {
            let (json, status) = row?;
            if let Ok(mut c) = serde_json::from_str::<RuleCard>(&json) {
                c.status = status;
                out.push(c);
            }
        }
        Ok(out)
    }

    /// Save a card as a **draft**. Only `set_rule_status` (the operator, in the UI) activates it.
    pub fn propose_rule(&self, title: &str, rule: Rule) -> Result<RuleCard, RealmError> {
        rule.validate().map_err(RealmError::Invalid)?;
        let title: String = title.trim().chars().take(200).collect();
        if title.is_empty() {
            return Err(RealmError::Invalid(
                "Give the rule a short title in plain words.".into(),
            ));
        }
        // The same rule asked for twice ("Ask before sending as me"): keep the one there is,
        // never two cards with one name that do different things.
        if let Some(same) = self
            .rule_cards()?
            .into_iter()
            .find(|c| c.status != "off" && crate::tasks::same_task(&c.title, &title))
        {
            return Ok(same);
        }
        let drafts = self
            .rule_cards()?
            .iter()
            .filter(|c| c.status == "draft")
            .count();
        if drafts >= 10 {
            return Err(RealmError::Invalid(
                "There are already 10 rule drafts waiting — approve or discard some first.".into(),
            ));
        }
        let card = RuleCard {
            id: format!("rule_{}", random_hex(6)),
            reads: rule.reads(),
            title,
            rule,
            status: "draft".into(),
            created_at: now_ms(),
        };
        let json = serde_json::to_string(&card).map_err(|e| RealmError::Invalid(e.to_string()))?;
        self.db().execute(
            "INSERT INTO rule_cards (id, json, status, created_at) VALUES (?1, ?2, 'draft', ?3)",
            params![card.id, json, card.created_at],
        )?;
        Ok(card)
    }

    /// The operator approves (active), pauses (off) or resumes a card.
    pub fn set_rule_status(&self, id: &str, status: &str) -> Result<(), RealmError> {
        if !matches!(status, "active" | "off") {
            return Err(RealmError::Invalid("Status is active or off.".into()));
        }
        let n = self.db().execute(
            "UPDATE rule_cards SET status=?2 WHERE id=?1",
            params![id, status],
        )?;
        if n == 0 {
            return Err(RealmError::Invalid("That rule card doesn't exist.".into()));
        }
        Ok(())
    }

    pub fn delete_rule(&self, id: &str) -> Result<bool, RealmError> {
        Ok(self
            .db()
            .execute("DELETE FROM rule_cards WHERE id=?1", [id])?
            > 0)
    }

    /// A built-in card the operator sets with a slider (e.g. the daily spending limit).
    /// `None` removes it.
    pub fn set_system_rule(
        &self,
        id: &str,
        title: &str,
        rule: Option<Rule>,
    ) -> Result<(), RealmError> {
        if !id.starts_with("sys_") {
            return Err(RealmError::Invalid("System rules start with sys_.".into()));
        }
        match rule {
            None => {
                self.db()
                    .execute("DELETE FROM rule_cards WHERE id=?1", [id])?;
            }
            Some(rule) => {
                rule.validate().map_err(RealmError::Invalid)?;
                let card = RuleCard {
                    id: id.into(),
                    title: title.into(),
                    reads: rule.reads(),
                    rule,
                    status: "active".into(),
                    created_at: now_ms(),
                };
                let json =
                    serde_json::to_string(&card).map_err(|e| RealmError::Invalid(e.to_string()))?;
                self.db().execute(
                    "INSERT INTO rule_cards (id, json, status, created_at) VALUES (?1, ?2, 'active', ?3)
                     ON CONFLICT(id) DO UPDATE SET json=excluded.json, status='active'",
                    params![id, json, card.created_at],
                )?;
            }
        }
        Ok(())
    }

    /// The global spending slider: agents may spend up to `usd_per_day` without asking
    /// (money.* and trade.*); `None` removes the limit (the autonomy dial decides).
    pub fn set_spending_limit(&self, usd_per_day: Option<f64>) -> Result<(), RealmError> {
        let rule = match usd_per_day {
            None => None,
            Some(x) if !(0.0..=1_000_000.0).contains(&x) => {
                return Err(RealmError::Invalid(
                    "Pick a daily amount between $0 and $1,000,000.".into(),
                ))
            }
            Some(x) => Some(Rule {
                when: vec!["money.*".into(), "trade.*".into()],
                realm: None,
                require: vec![Cond {
                    field: "sum_24h:amount_usd".into(),
                    op: "lte".into(),
                    value: serde_json::json!(x),
                }],
                on_violation: Effect::Ask,
                // Under the cap: go ahead without asking (that's what the slider means).
                on_match: Some(Effect::Allow),
            }),
        };
        let title = match usd_per_day {
            Some(x) => format!("Spend up to ${x:.0} a day without asking"),
            None => String::new(),
        };
        self.set_system_rule("sys_spend", &title, rule)
    }

    /// Record an executed action so windows (daily totals, counts) see it.
    pub fn record_action(&self, realm: &str, facts: &ActionFacts) -> Result<(), RealmError> {
        let db = self.db();
        db.execute(
            "INSERT INTO rules_ledger (realm_id, actions, fields, at) VALUES (?1, ?2, ?3, ?4)",
            params![
                realm,
                serde_json::to_string(&facts.actions).unwrap_or_default(),
                serde_json::to_string(&facts.fields).unwrap_or_default(),
                now_ms()
            ],
        )?;
        db.execute(
            "DELETE FROM rules_ledger WHERE at < ?1",
            [now_ms() - 8 * 86_400_000],
        )?;
        Ok(())
    }

    /// Test a rule against example actions (nothing is saved).
    pub fn try_rule(
        &self,
        realm: &str,
        rule: &Rule,
        examples: &[Example],
    ) -> Vec<(Example, Option<Effect>)> {
        examples
            .iter()
            .take(10)
            .map(|e| {
                let mut actions = vec![e.action.clone()];
                // An example labelled with a connector call also counts as its categories.
                if let Some(rest) = e.action.strip_prefix("mcp.") {
                    let tool = format!("mcp__{}", rest.replacen('.', "__", 1));
                    actions = facts_of(&tool, &Value::Object(e.fields.clone())).actions;
                }
                let facts = ActionFacts {
                    actions,
                    fields: e.fields.clone(),
                };
                (e.clone(), evaluate(rule, realm, &facts, self))
            })
            .collect()
    }

    pub fn rule_card(&self, id: &str) -> Result<Option<RuleCard>, RealmError> {
        Ok(self.rule_cards()?.into_iter().find(|c| c.id == id))
    }
}

impl Ledger for RealmStore {
    fn window(&self, realm: &str, when: &[String], field: &str, since_ms: i64) -> (f64, f64) {
        let db = self.db();
        let Ok(mut st) =
            db.prepare("SELECT actions, fields FROM rules_ledger WHERE realm_id=?1 AND at >= ?2")
        else {
            return (0.0, 0.0);
        };
        let rows = st.query_map(params![realm, since_ms], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        });
        let (mut n, mut sum) = (0.0, 0.0);
        if let Ok(rows) = rows {
            for (actions, fields) in rows.flatten() {
                let actions: Vec<String> = serde_json::from_str(&actions).unwrap_or_default();
                if !when
                    .iter()
                    .any(|w| actions.iter().any(|a| glob_match(w, a)))
                {
                    continue;
                }
                n += 1.0;
                if !field.is_empty() {
                    let f: Map<String, Value> = serde_json::from_str(&fields).unwrap_or_default();
                    sum += f.get(field).and_then(Value::as_f64).unwrap_or(0.0);
                }
            }
        }
        (n, sum)
    }
}

/// Does this action spend money or sign up for something (a cost the operator must see)?
pub fn costs_money(facts: &ActionFacts) -> bool {
    facts
        .actions
        .iter()
        .any(|a| a.starts_with("money.") || a.starts_with("trade.") || a == "account.signup")
}

/// The price line shown before a costly action: "$20.00 / month", "$150.00", or a warning
/// when the action doesn't say what it costs.
pub fn cost_line(facts: &ActionFacts) -> Option<String> {
    if !costs_money(facts) {
        return None;
    }
    Some(
        match facts.fields.get("amount_usd").and_then(Value::as_f64) {
            Some(a) => match facts.fields.get("period").and_then(Value::as_str) {
                Some(p) if !p.is_empty() => format!("${a:.2} / {}", p.trim_end_matches("ly")),
                _ => format!("${a:.2}"),
            },
            None => "Cost not stated — check before approving".to_string(),
        },
    )
}

/// Used by tests and the UI to check that nothing is stored for a card id.
pub fn exists(store: &RealmStore, id: &str) -> bool {
    store
        .db()
        .query_row("SELECT 1 FROM rule_cards WHERE id=?1", [id], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some()
}

/// A fact field in words: `amount_usd` → "the amount", `venue` → "the place".
fn field_words(field: &str) -> String {
    match field {
        "amount_usd" => "the amount".into(),
        "venue" => "the place".into(),
        "domain" => "the website".into(),
        "command" => "the command".into(),
        "path" => "the file".into(),
        "recipient" => "who it goes to".into(),
        "leverage" => "the leverage".into(),
        other => format!("the {}", other.replace(['_', '-'], " ")),
    }
}

/// A rule's value in words: dollars for amounts, lists without brackets or quotes.
fn value_words(field: &str, v: &Value) -> String {
    let money = field.ends_with("amount_usd");
    match v {
        Value::Number(n) if money => {
            let f = n.as_f64().unwrap_or_default();
            if f.fract() == 0.0 {
                format!("${f:.0}")
            } else {
                format!("${f:.2}")
            }
        }
        Value::String(t) => t.clone(),
        Value::Array(items) => items
            .iter()
            .map(|i| value_words(field, i))
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn crypto_cap() -> Rule {
        serde_json::from_value(json!({
            "when": ["trade.*"],
            "require": [
                { "field": "venue", "op": "in", "value": ["coinbase"] },
                { "field": "leverage", "op": "eq", "value": 0 },
                { "field": "sum_24h:amount_usd", "op": "lte", "value": 200 }
            ],
            "onViolation": "block"
        }))
        .unwrap()
    }

    #[test]
    fn facts_label_calls_deterministically() {
        let f = facts_of(
            "mcp__coinbase__create_order",
            &json!({ "venue": "Coinbase", "amount": "150", "leverage": 0 }),
        );
        assert_eq!(f.actions[0], "mcp.coinbase.create_order");
        assert!(f.actions.contains(&"trade.order".to_string()));
        assert_eq!(f.fields["amount_usd"], json!(150.0));
        let b = facts_of("browse", &json!({ "url": "https://www.ebay.com/sch?q=x" }));
        assert_eq!(
            (b.actions[0].as_str(), b.fields["domain"].as_str()),
            ("web.browse", Some("ebay.com"))
        );
        assert_eq!(
            facts_of("move_to_trash", &json!({"path": "a"})).actions,
            ["file.delete", "data.delete"]
        );
        assert!(facts_of("mcp__gmail__send_email", &json!({}))
            .actions
            .contains(&"message.send".to_string()));
    }

    #[test]
    fn the_crypto_cap_blocks_what_it_cant_prove() {
        let s = RealmStore::in_memory().unwrap();
        let r = crypto_cap();
        r.validate().unwrap();
        let trade = |amount: f64, venue: &str, lev: i64| {
            facts_of(
                "mcp__coinbase__create_order",
                &json!({ "venue": venue, "amount": amount, "leverage": lev }),
            )
        };
        assert_eq!(
            evaluate(&r, "realm_ebay", &trade(150.0, "coinbase", 0), &s),
            None,
            "under the cap: no opinion"
        );
        s.record_action("realm_ebay", &trade(150.0, "coinbase", 0))
            .unwrap();
        assert_eq!(
            evaluate(&r, "realm_ebay", &trade(90.0, "coinbase", 0), &s),
            Some(Effect::Block),
            "150 + 90 > 200"
        );
        assert_eq!(
            evaluate(&r, "realm_ebay", &trade(10.0, "binance", 0), &s),
            Some(Effect::Block),
            "wrong venue"
        );
        assert_eq!(
            evaluate(&r, "realm_ebay", &trade(10.0, "coinbase", 2), &s),
            Some(Effect::Block),
            "leverage"
        );
        let unknown = facts_of(
            "mcp__coinbase__create_order",
            &json!({ "venue": "coinbase", "leverage": 0 }),
        );
        assert_eq!(
            evaluate(&r, "realm_ebay", &unknown, &s),
            Some(Effect::Block),
            "no amount = can't prove it's under"
        );
        assert_eq!(
            evaluate(&r, "realm_ebay", &facts_of("read_file", &json!({})), &s),
            None,
            "other actions untouched"
        );
        assert!(r.reads().contains("otherwise block it"), "{}", r.reads());
        assert!(
            !r.reads().contains('_') && !r.reads().contains('['),
            "{}",
            r.reads()
        );
    }

    #[test]
    fn drafts_need_the_operator_and_strictest_wins() {
        let s = RealmStore::in_memory().unwrap();
        let never_send: Rule =
            serde_json::from_value(json!({ "when": ["message.send"], "onMatch": "block" }))
                .unwrap();
        let card = s
            .propose_rule("Never send messages as me", never_send)
            .unwrap();
        assert_eq!(card.status, "draft");
        let cards = s.rule_cards().unwrap();
        let send = facts_of("mcp__gmail__send_email", &json!({ "to": "a@b.c" }));
        assert!(
            verdict(&cards, "r", &send, &s).is_none(),
            "a draft doesn't apply"
        );
        s.set_rule_status(&card.id, "active").unwrap();
        let allow_mail: Rule =
            serde_json::from_value(json!({ "when": ["mcp.gmail.*"], "onMatch": "allow" })).unwrap();
        let c2 = s.propose_rule("Gmail is fine", allow_mail).unwrap();
        s.set_rule_status(&c2.id, "active").unwrap();
        let cards = s.rule_cards().unwrap();
        let (e, by) = verdict(&cards, "r", &send, &s).unwrap();
        assert_eq!(
            (e, by.title.as_str()),
            (Effect::Block, "Never send messages as me")
        );
        assert!(
            s.set_rule_status(&card.id, "draft").is_err(),
            "only active/off"
        );
        assert!(s.delete_rule(&card.id).unwrap());
        assert!(!exists(&s, &card.id));
    }

    #[test]
    fn costs_are_shown_before_anything_spends() {
        let sub = facts_of(
            "mcp__stripe__create_subscription",
            &json!({ "price": 20, "interval": "monthly" }),
        );
        assert!(costs_money(&sub));
        assert_eq!(cost_line(&sub).as_deref(), Some("$20.00 / month"));
        let signup = facts_of("mcp__vercel__signup", &json!({}));
        assert!(signup.actions.contains(&"account.signup".to_string()));
        assert_eq!(
            cost_line(&signup).as_deref(),
            Some("Cost not stated — check before approving")
        );
        assert_eq!(cost_line(&facts_of("read_file", &json!({}))), None);
    }

    #[test]
    fn bad_rules_are_refused() {
        let bad = |v: Value| {
            serde_json::from_value::<Rule>(v)
                .map_err(|e| e.to_string())
                .and_then(|r| r.validate())
        };
        assert!(bad(json!({ "when": [], "onMatch": "ask" })).is_err());
        assert!(bad(json!({ "when": ["trade.*"] })).is_err(), "does nothing");
        assert!(bad(json!({ "when": ["tr*de"], "onMatch": "ask" })).is_err());
        assert!(bad(
            json!({ "when": ["trade.*"], "require": [{ "field": "x", "op": "eval", "value": 1 }] })
        )
        .is_err());
        assert!(bad(
            json!({ "when": ["trade.*"], "require": [{ "field": "x", "op": "lt", "value": "a" }] })
        )
        .is_err());
        assert!(bad(json!({ "when": ["trade.*"], "require": [{ "field": "x", "op": "eq", "value": 1 }], "onViolation": "allow" })).is_err());
    }
}
