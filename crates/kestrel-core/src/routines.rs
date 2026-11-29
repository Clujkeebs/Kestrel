//! Routines — scheduled work per realm that keeps going without you.
//!
//! A routine is either a Ghost-Tab recipe with fixed inputs or an agent
//! prompt, on a schedule ("every 30 min", "daily at 08:00"), assigned to a
//! runner: this computer (while Kestrel is open) or Metal — the headless
//! `kestrel-runner` on any always-on Linux box, fed by encrypted sync.
//!
//! Unattended runs obey the realm's autonomy dial with one twist: anything
//! that would ask for approval is declined and reported as "needs you"
//! (agent::AgentCtx::unattended). Hard-deny rules always apply.

use crate::agent::{self, AgentCtx, AgentEvents, ApprovalRegistry};
use crate::files::Files;
use crate::gateway::{ChatMessage, Gateway, Role};
use crate::ghost::GhostManager;
use crate::realms::{now_ms, RealmError, RealmStore, Reply};
use crate::risk::Autonomy;
use crate::vault::Vault;
use crate::{persona, Provider};
use chrono::{Local, NaiveTime, TimeZone};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
pub use tokio_util::sync::CancellationToken;

pub const MIN_EVERY_MINUTES: i64 = 15;
pub const MAX_ROUTINES: i64 = 100;
const RUN_TIMEOUT_SECS: u64 = 15 * 60;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Routine {
    pub id: String,
    pub realm_id: String,
    pub name: String,
    /// "recipe" | "prompt"
    pub kind: String,
    /// Recipe name, or the prompt text.
    pub target: String,
    pub inputs: HashMap<String, String>,
    /// "every:<minutes>" | "daily:HH:MM" (local time of the runner)
    pub schedule: String,
    /// "desktop" | "metal"
    pub runner: String,
    pub enabled: bool,
    pub provider: String,
    pub model: String,
    pub last_run_at: Option<i64>,
    pub next_run_at: Option<i64>,
    /// "" | "ok" | "error" | "needs_you"
    pub last_status: String,
    pub last_output: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RoutineDraft {
    pub id: Option<String>,
    pub realm_id: String,
    pub name: String,
    pub kind: String,
    pub target: String,
    #[serde(default)]
    pub inputs: HashMap<String, String>,
    pub schedule: String,
    pub runner: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
}

fn yes() -> bool {
    true
}

/// Validated schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schedule {
    Every(i64),
    Daily(u32, u32),
}

pub fn parse_schedule(s: &str) -> Result<Schedule, RealmError> {
    let bad = || {
        RealmError::Invalid(
            "Schedules are \"every:<minutes>\" (15 or more) or \"daily:HH:MM\".".into(),
        )
    };
    if let Some(m) = s.strip_prefix("every:") {
        let m: i64 = m.trim().parse().map_err(|_| bad())?;
        if !(MIN_EVERY_MINUTES..=60 * 24 * 7).contains(&m) {
            return Err(RealmError::Invalid(format!(
                "Routines run at most every {MIN_EVERY_MINUTES} minutes."
            )));
        }
        return Ok(Schedule::Every(m));
    }
    if let Some(t) = s.strip_prefix("daily:") {
        let (h, m) = t.split_once(':').ok_or_else(bad)?;
        let (h, m): (u32, u32) = (h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
        if h > 23 || m > 59 {
            return Err(bad());
        }
        return Ok(Schedule::Daily(h, m));
    }
    Err(bad())
}

/// Next run strictly after `after` (ms). Daily times use the runner's local time zone.
pub fn next_after(s: Schedule, after: i64) -> i64 {
    match s {
        Schedule::Every(m) => after + m * 60_000,
        Schedule::Daily(h, m) => {
            let base = Local
                .timestamp_millis_opt(after)
                .single()
                .unwrap_or_else(Local::now);
            let t = NaiveTime::from_hms_opt(h, m, 0).unwrap_or_default();
            let mut day = base.date_naive();
            for _ in 0..3 {
                if let Some(dt) = Local.from_local_datetime(&day.and_time(t)).earliest() {
                    if dt.timestamp_millis() > after {
                        return dt.timestamp_millis();
                    }
                }
                day = day.succ_opt().unwrap_or(day);
            }
            after + 86_400_000
        }
    }
}

pub fn describe_schedule(s: &str) -> String {
    match parse_schedule(s) {
        Ok(Schedule::Every(m)) if m % 60 == 0 => format!("every {} h", m / 60),
        Ok(Schedule::Every(m)) => format!("every {m} min"),
        Ok(Schedule::Daily(h, m)) => format!("daily at {h:02}:{m:02}"),
        Err(_) => s.to_string(),
    }
}

const COLS: &str = "id, realm_id, name, kind, target, inputs_json, schedule, runner, enabled, provider, model, last_run_at, next_run_at, last_status, last_output, updated_at";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Routine> {
    Ok(Routine {
        id: r.get(0)?,
        realm_id: r.get(1)?,
        name: r.get(2)?,
        kind: r.get(3)?,
        target: r.get(4)?,
        inputs: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
        schedule: r.get(6)?,
        runner: r.get(7)?,
        enabled: r.get(8)?,
        provider: r.get(9)?,
        model: r.get(10)?,
        last_run_at: r.get(11)?,
        next_run_at: r.get(12)?,
        last_status: r.get(13)?,
        last_output: r.get(14)?,
        updated_at: r.get(15)?,
    })
}

impl RealmStore {
    pub fn save_routine(&self, d: &RoutineDraft) -> Result<Routine, RealmError> {
        let name = d.name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(RealmError::Invalid(
                "A routine name must be 1–60 characters.".into(),
            ));
        }
        self.get(&d.realm_id)?;
        let sched = parse_schedule(&d.schedule)?;
        match d.kind.as_str() {
            "recipe" => {
                if self.recipe(&d.realm_id, &d.target)?.is_none() {
                    return Err(RealmError::Invalid(format!(
                        "There's no Ghost-Tab recipe called {} in this realm.",
                        d.target
                    )));
                }
            }
            "prompt" => {
                let n = d.target.trim().chars().count();
                if n == 0 || n > 4000 {
                    return Err(RealmError::Invalid(
                        "A routine prompt must be 1–4000 characters.".into(),
                    ));
                }
                if Provider::parse(&d.provider).is_none() || !crate::gateway::valid_model(&d.model)
                {
                    return Err(RealmError::Invalid(
                        "Pick the model this routine should use.".into(),
                    ));
                }
            }
            _ => {
                return Err(RealmError::Invalid(
                    "Routines run a Ghost-Tab recipe or a prompt.".into(),
                ))
            }
        }
        if !matches!(d.runner.as_str(), "desktop" | "metal") {
            return Err(RealmError::Invalid(
                "Run on \"desktop\" (this computer) or \"metal\" (kestrel-runner).".into(),
            ));
        }
        if d.inputs.len() > 20 || d.inputs.iter().any(|(k, v)| k.len() > 40 || v.len() > 2000) {
            return Err(RealmError::Invalid(
                "Too many or too long routine inputs.".into(),
            ));
        }
        let now = now_ms();
        let db = self.db();
        let id = match &d.id {
            Some(id) => {
                if db
                    .query_row("SELECT 1 FROM routines WHERE id=?1", [id], |_| Ok(()))
                    .optional()?
                    .is_none()
                {
                    return Err(RealmError::NotFound(id.clone()));
                }
                id.clone()
            }
            None => {
                let n: i64 = db.query_row("SELECT COUNT(*) FROM routines", [], |r| r.get(0))?;
                if n >= MAX_ROUTINES {
                    return Err(RealmError::Invalid(format!(
                        "Up to {MAX_ROUTINES} routines — remove one first."
                    )));
                }
                format!("rt_{}", crate::realms::random_hex(8))
            }
        };
        let conflict = if d.id.is_some() {
            "ON CONFLICT(id) DO UPDATE SET name=excluded.name, kind=excluded.kind, target=excluded.target, inputs_json=excluded.inputs_json,
               schedule=excluded.schedule, runner=excluded.runner, enabled=excluded.enabled, provider=excluded.provider, model=excluded.model,
               next_run_at=excluded.next_run_at, updated_at=excluded.updated_at"
        } else {
            "" // new ids are random; a clash errors instead of overwriting
        };
        let sql = format!(
            "INSERT INTO routines (id, realm_id, name, kind, target, inputs_json, schedule, runner, enabled, provider, model, next_run_at, last_status, last_output, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,'','',?13) {conflict}"
        );
        let n = db.execute(
            &sql,
            params![
                id,
                d.realm_id,
                name,
                d.kind,
                d.target.trim(),
                serde_json::to_string(&d.inputs).unwrap_or_else(|_| "{}".into()),
                d.schedule,
                d.runner,
                d.enabled,
                d.provider,
                d.model,
                next_after(sched, now),
                now
            ],
        )?;
        if n == 0 {
            return Err(RealmError::Invalid(
                "Couldn't create the routine (id clash) — try again.".into(),
            ));
        }
        Ok(db.query_row(
            &format!("SELECT {COLS} FROM routines WHERE id=?1"),
            [&id],
            row,
        )?)
    }

    pub fn routines(&self, realm_id: Option<&str>) -> Result<Vec<Routine>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(&format!(
            "SELECT {COLS} FROM routines WHERE ?1 IS NULL OR realm_id=?1 ORDER BY name"
        ))?;
        let v = st
            .query_map([realm_id], row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn routine(&self, id: &str) -> Result<Option<Routine>, RealmError> {
        Ok(self
            .db()
            .query_row(
                &format!("SELECT {COLS} FROM routines WHERE id=?1"),
                [id],
                row,
            )
            .optional()?)
    }

    pub fn delete_routine(&self, id: &str) -> Result<bool, RealmError> {
        Ok(self
            .db()
            .execute("DELETE FROM routines WHERE id=?1", [id])?
            > 0)
    }

    /// Atomically claim every enabled routine for `runner` that is due, pushing its
    /// next run forward first — so two ticks (or a crash mid-run) never double-run it.
    pub fn claim_due(&self, runner: &str, now: i64) -> Result<Vec<Routine>, RealmError> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let due: Vec<Routine> = {
            let mut st = tx.prepare(&format!("SELECT {COLS} FROM routines WHERE enabled=1 AND runner=?1 AND next_run_at IS NOT NULL AND next_run_at<=?2"))?;
            let v = st
                .query_map(params![runner, now], row)?
                .collect::<Result<Vec<_>, _>>()?;
            v
        };
        for r in &due {
            let next = parse_schedule(&r.schedule)
                .map(|s| next_after(s, now))
                .unwrap_or(now + 86_400_000);
            tx.execute(
                "UPDATE routines SET next_run_at=?2, updated_at=?3 WHERE id=?1",
                params![r.id, next, now],
            )?;
        }
        tx.commit()?;
        Ok(due)
    }

    pub fn finish_routine(&self, id: &str, status: &str, output: &str) -> Result<(), RealmError> {
        let out: String = output.chars().take(8000).collect();
        let now = now_ms();
        self.db().execute(
            "UPDATE routines SET last_run_at=?2, last_status=?3, last_output=?4, updated_at=?2 WHERE id=?1",
            params![id, now, status, out],
        )?;
        Ok(())
    }

    /// "Run now": due immediately on its own runner.
    pub fn run_routine_soon(&self, id: &str) -> Result<(), RealmError> {
        let n = self.db().execute(
            "UPDATE routines SET next_run_at=?2, updated_at=?2 WHERE id=?1",
            params![id, now_ms()],
        )?;
        if n == 0 {
            return Err(RealmError::NotFound(id.into()));
        }
        Ok(())
    }
}

/// Collects an unattended agent turn's text; counts "needs you" declines.
struct Collect {
    text: String,
    needs_you: usize,
}

impl AgentEvents for Collect {
    fn text(&mut self, delta: &str) {
        if self.text.len() < 64 * 1024 {
            self.text.push_str(delta);
        }
    }
    fn tool(&mut self, e: agent::ToolEvent) {
        if e.status == "denied"
            && e.output
                .as_deref()
                .is_some_and(|o| o.starts_with("Needs you"))
        {
            self.needs_you += 1;
        }
    }
    fn approval(&mut self, _a: agent::ApprovalRequest) {}
}

/// Everything a host (the desktop app or kestrel-runner) lends the scheduler.
#[derive(Clone)]
pub struct RoutineHost {
    pub store: Arc<RealmStore>,
    pub vault: Arc<Vault>,
    pub gateway: Arc<Gateway>,
    pub ghost: Option<Arc<GhostManager>>,
    pub files: Option<Arc<Files>>,
    /// Kill Switch: cancelling this stops every running routine.
    pub cancel: CancellationToken,
    /// MCP servers routines may use (desktop only; Metal has none yet).
    pub mcp: Option<Arc<crate::mcp::McpHub>>,
    /// Shared multi-account servers turn the shell tool off.
    pub allow_shell: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RoutineRun {
    pub id: String,
    pub name: String,
    pub realm_id: String,
    pub status: String,
    pub output: String,
}

impl RoutineHost {
    /// Run everything due for `runner` (one routine at a time, each time-boxed).
    pub async fn tick(&self, runner: &str) -> Vec<RoutineRun> {
        let due = match self.store.claim_due(runner, now_ms()) {
            Ok(d) => d,
            Err(_) => return vec![],
        };
        let mut out = Vec::new();
        for r in due {
            if self.cancel.is_cancelled() {
                break;
            }
            let run = tokio::time::timeout(
                std::time::Duration::from_secs(RUN_TIMEOUT_SECS),
                self.run_one(&r),
            )
            .await;
            let (status, output) = match run {
                Ok(Ok(v)) => v,
                Ok(Err(e)) => ("error".to_string(), e),
                Err(_) => (
                    "error".to_string(),
                    "Timed out after 15 minutes.".to_string(),
                ),
            };
            let _ = self.store.finish_routine(&r.id, &status, &output);
            out.push(RoutineRun {
                id: r.id.clone(),
                name: r.name.clone(),
                realm_id: r.realm_id.clone(),
                status,
                output,
            });
        }
        out
    }

    /// One unattended agent turn in a realm (routines, the phone bridge).
    /// Anything that would need approval is declined and reported as "needs you".
    /// Returns ("ok" | "needs_you", reply). Both sides land in the realm's history.
    pub async fn ask(
        &self,
        realm_id: &str,
        p: Provider,
        model: &str,
        prompt: &str,
        context: &str,
        history_label: &str,
    ) -> Result<(String, String), String> {
        let realm = self.store.get(realm_id).map_err(|e| e.to_string())?;
        let cred = self
            .vault
            .credential(p)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("No {p} key on this runner."))?;
        let budget_left = match self.store.budget_left(realm_id, p) {
            Ok(b) => b,
            Err(why) => return Ok(("needs_you".into(), why)),
        };
        let mut system = persona::system_prompt(Some(&realm.name), Some(&realm.system_rules));
        system.push_str("\n\n");
        system.push_str(context);
        let user = match self.store.memory_context(realm_id, prompt).ok().flatten() {
            Some(m) => format!("{m}\n\n{prompt}"),
            None => prompt.to_string(),
        };
        let ctx = AgentCtx {
            files: self.files.clone(),
            memory: Some((self.store.clone(), realm_id.to_string())),
            ghost: self.ghost.clone(),
            approvals: Arc::new(ApprovalRegistry::default()),
            autonomy: Autonomy::parse(&realm.autonomy).unwrap_or_default(),
            unattended: true,
            model: Some((p.id().to_string(), model.to_string())),
            mcp: self.mcp.clone(),
            tainted: Default::default(),
            secrets: self.vault.secret_values(),
            budget_left,
            allow_shell: self.allow_shell,
            wallet: Some(self.vault.clone()),
            tools: None,
            today: None,
        };
        let mut ev = Collect {
            text: String::new(),
            needs_you: 0,
        };
        let history = vec![ChatMessage {
            role: Role::User,
            content: user,
        }];
        let res = agent::run(
            &self.gateway,
            p,
            model,
            &system,
            history,
            &cred,
            &self.cancel,
            &ctx,
            &mut ev,
        )
        .await;
        let _ = self.store.append_user(realm_id, history_label);
        match res {
            Ok((_, usage)) => {
                let _ = self.store.append_reply(
                    realm_id,
                    Reply {
                        content: &ev.text,
                        provider: p.id(),
                        model,
                        status: "done",
                        error: None,
                        usage: Some(usage),
                    },
                );
                Ok((
                    if ev.needs_you > 0 { "needs_you" } else { "ok" }.into(),
                    ev.text,
                ))
            }
            Err(e) => {
                let msg = e.to_string();
                let _ = self.store.append_reply(
                    realm_id,
                    Reply {
                        content: &ev.text,
                        provider: p.id(),
                        model,
                        status: "error",
                        error: Some(&msg),
                        usage: None,
                    },
                );
                Err(msg)
            }
        }
    }

    async fn run_one(&self, r: &Routine) -> Result<(String, String), String> {
        let realm = self.store.get(&r.realm_id).map_err(|e| e.to_string())?;
        match r.kind.as_str() {
            "recipe" => {
                let ghost = self.ghost.clone().ok_or(
                    "No browser on this runner — install Chrome/Chromium for Ghost-Tab routines.",
                )?;
                let recipe = self
                    .store
                    .recipe(&r.realm_id, &r.target)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| format!("Recipe {} no longer exists.", r.target))?;
                if recipe.risk == crate::risk::Risk::High
                    && Autonomy::parse(&realm.autonomy).unwrap_or_default() != Autonomy::Autopilot
                {
                    return Ok(("needs_you".into(), format!("{} clicks or types on the page, so it only runs unattended when the realm is on Autopilot.", recipe.name)));
                }
                let v = ghost
                    .run_recipe(&r.realm_id, &recipe, &r.inputs, Some(&self.cancel))
                    .await?;
                Ok((
                    "ok".into(),
                    serde_json::to_string_pretty(&v).unwrap_or_default(),
                ))
            }
            "prompt" => {
                let p = Provider::parse(&r.provider).ok_or("Unknown provider.")?;
                let context = format!(
                    "This is the scheduled routine \"{}\", running unattended at {}. Nobody is watching: do the task with your tools, then reply with a short report. Actions that need approval will be declined automatically — list them under \"Needs you\". Save durable findings with remember.",
                    r.name,
                    Local::now().format("%A %Y-%m-%d %H:%M")
                );
                self.ask(
                    &r.realm_id,
                    p,
                    &r.model,
                    &r.target,
                    &context,
                    &format!("⏱ Routine · {} — {}", r.name, r.target),
                )
                .await
            }
            other => Err(format!("Unknown routine kind {other}.")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ghost::Step;
    use serde_json::json;

    fn draft(kind: &str, target: &str, schedule: &str) -> RoutineDraft {
        RoutineDraft {
            id: None,
            realm_id: "realm_ebay".into(),
            name: "Morning comps".into(),
            kind: kind.into(),
            target: target.into(),
            inputs: HashMap::from([("query".into(), "blue jacket".into())]),
            schedule: schedule.into(),
            runner: "desktop".into(),
            enabled: true,
            provider: "anthropic".into(),
            model: "claude-haiku-5-5".into(),
        }
    }

    #[test]
    fn schedules_parse_and_advance() {
        assert_eq!(parse_schedule("every:30").unwrap(), Schedule::Every(30));
        assert!(
            parse_schedule("every:5").is_err(),
            "no tighter than 15 minutes"
        );
        assert_eq!(
            parse_schedule("daily:08:05").unwrap(),
            Schedule::Daily(8, 5)
        );
        assert!(parse_schedule("daily:25:00").is_err());
        assert!(parse_schedule("cron * * *").is_err());
        assert_eq!(next_after(Schedule::Every(30), 1_000), 1_000 + 30 * 60_000);
        let now = now_ms();
        let n = next_after(Schedule::Daily(8, 0), now);
        assert!(n > now && n <= now + 86_400_000 + 3_600_000);
        assert_eq!(
            Local
                .timestamp_millis_opt(n)
                .unwrap()
                .format("%H:%M")
                .to_string(),
            "08:00"
        );
        assert_eq!(describe_schedule("every:120"), "every 2 h");
        assert_eq!(describe_schedule("daily:07:30"), "daily at 07:30");
    }

    #[test]
    fn routines_validate_and_claim_once() {
        let s = RealmStore::in_memory().unwrap();
        assert!(
            s.save_routine(&draft("recipe", "missing", "every:30"))
                .is_err(),
            "recipe must exist"
        );
        s.save_recipe(
            "realm_ebay",
            "ebay_sold",
            "",
            &json!({}),
            &[Step::Goto {
                url: "https://www.ebay.com".into(),
            }],
        )
        .unwrap();
        let r = s
            .save_routine(&draft("recipe", "ebay_sold", "every:30"))
            .unwrap();
        assert!(r.next_run_at.unwrap() > now_ms());
        let mut bad = draft("prompt", "do it", "every:30");
        bad.model = "../x".into();
        assert!(s.save_routine(&bad).is_err());
        let mut metal = draft("prompt", "Summarize new eBay messages", "daily:07:00");
        metal.runner = "metal".into();
        s.save_routine(&metal).unwrap();

        // Nothing due yet; "run now" makes it due exactly once.
        assert!(s.claim_due("desktop", now_ms()).unwrap().is_empty());
        s.run_routine_soon(&r.id).unwrap();
        let due = s.claim_due("desktop", now_ms() + 1).unwrap();
        assert_eq!(due.len(), 1);
        assert!(
            s.claim_due("desktop", now_ms() + 2).unwrap().is_empty(),
            "claimed routines don't double-run"
        );
        assert!(
            s.claim_due("metal", now_ms()).unwrap().is_empty(),
            "runners only see their own routines"
        );
        s.finish_routine(&r.id, "ok", "[\"$45\"]").unwrap();
        let after = s.routine(&r.id).unwrap().unwrap();
        assert_eq!(
            (after.last_status.as_str(), after.last_output.as_str()),
            ("ok", "[\"$45\"]")
        );
        assert!(s.delete_routine(&r.id).unwrap());
        assert_eq!(s.routines(Some("realm_ebay")).unwrap().len(), 1);
    }

    #[tokio::test]
    async fn risky_recipes_wait_for_autopilot_and_missing_browser_is_explained() {
        let s = Arc::new(RealmStore::in_memory().unwrap());
        s.save_recipe(
            "realm_ebay",
            "list_item",
            "",
            &json!({}),
            &[
                Step::Goto {
                    url: "https://www.ebay.com".into(),
                },
                Step::Click {
                    selector: "#go".into(),
                },
            ],
        )
        .unwrap();
        let r = s
            .save_routine(&draft("recipe", "list_item", "every:30"))
            .unwrap();
        let host = RoutineHost {
            store: s.clone(),
            vault: Arc::new(Vault::new(Box::new(crate::vault::MemoryStore::default()))),
            gateway: Arc::new(Gateway::new()),
            ghost: None,
            files: None,
            cancel: CancellationToken::new(),
            mcp: None,
            allow_shell: true,
        };
        s.run_routine_soon(&r.id).unwrap();
        let runs = host.tick("desktop").await;
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, "error");
        assert!(runs[0].output.contains("No browser"), "{}", runs[0].output);

        // A prompt routine with no key explains itself instead of crashing.
        let p = s
            .save_routine(&draft("prompt", "Check inbox", "every:60"))
            .unwrap();
        s.run_routine_soon(&p.id).unwrap();
        let runs = host.tick("desktop").await;
        assert_eq!(runs[0].status, "error");
        assert!(
            runs[0].output.contains("No Anthropic key"),
            "{}",
            runs[0].output
        );
        assert_eq!(s.routine(&p.id).unwrap().unwrap().last_status, "error");
    }
}
