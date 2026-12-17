//! The initiative engine: Kestrel works on your goals on its own.
//!
//! Every few hours (daytime only, local time) an unattended agent turn reads what it knows
//! about you (the `Context` folder, memory, open tasks, what routines found) and moves things
//! forward itself: drafts, research, organizing, small tools, follow-up tasks. It reports in
//! two lists — "Done for you" and "Needs you" — which land on Today.
//!
//! Same limits as every unattended run: the risk engine declines anything that would ask
//! (money, sending as you, deleting, signing in), and those become "Needs you". It never
//! repeats work it already reported (the last reports go into the prompt).

use crate::provider::Provider;
use crate::realms::{now_ms, RealmError, RealmStore};
use crate::routines::RoutineHost;
use chrono::Timelike;
use rusqlite::params;
use serde::Serialize;

/// Hours between runs.
pub const EVERY_HOURS: i64 = 3;
/// No run on its own within this long of their last chat message.
const CHAT_QUIET_MS: i64 = 20 * 60_000;
/// Local hours it may run in (start inclusive, end exclusive).
pub const DAY: (u32, u32) = (7, 23);
/// The first run after it's turned on (or a new account starts).
const FIRST_DELAY_MS: i64 = 15 * 60_000;
const KEEP: i64 = 60;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InitiativeEntry {
    pub id: i64,
    pub at: i64,
    pub realm_id: String,
    /// "ok" | "needs_you" | "error"
    pub status: String,
    pub done: Vec<String>,
    pub needs: Vec<String>,
    pub report: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InitiativeStatus {
    pub enabled: bool,
    pub next_at: Option<i64>,
    pub running: bool,
    pub entries: Vec<InitiativeEntry>,
    /// What routines did in the last day, newest first: Today shows these beside its own runs.
    pub routine_runs: Vec<RoutineReport>,
    /// It has something to work from (open tasks or memory), so it will run.
    pub has_context: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RoutineReport {
    pub id: String,
    pub name: String,
    pub at: i64,
    pub status: String,
    /// The report's first meaningful lines.
    pub summary: String,
}

/// The useful start of a routine's report: headings and narration ("I'll start by…") skipped.
fn summary_of(output: &str) -> String {
    let lines: Vec<&str> = output
        .lines()
        .map(str::trim)
        .filter(|l| {
            let lower = l.to_lowercase();
            !l.is_empty()
                && !l.starts_with('#')
                && !lower.starts_with("i'll ")
                && !lower.starts_with("let me ")
                && !lower.starts_with("now ")
        })
        .collect();
    let more = lines.len() > 3;
    let mut out = lines.into_iter().take(3).collect::<Vec<_>>().join(" ");
    out = out.replace("**", "");
    if more && !out.ends_with('…') {
        out.push_str(" …");
    }
    if out.chars().count() > 280 {
        out = out.chars().take(277).collect::<String>() + "…";
    }
    out
}

/// Split a report into its "Done for you" and "Needs you" bullets. Without those headings,
/// every bullet counts as done.
pub fn parse_report(text: &str) -> (Vec<String>, Vec<String>) {
    // A run that kept going after its first report reports again: the last report wins.
    let lower = text.to_lowercase();
    let text = match lower.rfind("done for you") {
        Some(i) => {
            let start = text[..i].rfind('\n').map(|n| n + 1).unwrap_or(0);
            &text[start..]
        }
        None => text,
    };
    let (mut done, mut needs, mut loose) = (Vec::new(), Vec::new(), Vec::new());
    let mut section = 0; // 0 none, 1 done, 2 needs, 3 other heading
    for line in text.lines() {
        let l = line.trim();
        let head = l
            .trim_start_matches('#')
            .trim()
            .trim_matches('*')
            .trim()
            .trim_end_matches(':')
            .to_lowercase();
        if head.starts_with("done for you") || head == "done" || head.starts_with("what i did") {
            section = 1;
            continue;
        }
        if head.starts_with("needs you") || head.starts_with("needs your") {
            section = 2;
            continue;
        }
        if l.starts_with('#') {
            section = 3;
            continue;
        }
        let Some(item) = l
            .strip_prefix("- ")
            .or_else(|| l.strip_prefix("* "))
            .or_else(|| l.strip_prefix("• "))
        else {
            continue;
        };
        // The template's own "- nothing", echoed with its dash or quotes, is still nothing.
        let item = item
            .trim()
            .trim_start_matches(|c: char| c.is_whitespace() || "-*•\"'“”".contains(c))
            .trim_end_matches(|c: char| c.is_whitespace() || "\"'“”".contains(c))
            .to_string();
        // A bold left open ("…nothing to redo there. **") shows no stray asterisks.
        let item = if item.matches("**").count() % 2 == 1 {
            item.replace("**", "").trim().to_string()
        } else {
            item
        };
        if item.is_empty() || item.eq_ignore_ascii_case("nothing") || item.starts_with("None") {
            continue;
        }
        // Not work: looking around ("Checked for existing app data"), searches that found
        // nothing, or "no changes needed" don't belong on Today.
        let low = item.to_lowercase();
        let noise = (section == 1
            && ([
                "checked ",
                "looked ",
                "read ",
                "i read ",
                "i checked ",
                "i looked ",
                "i reviewed ",
                "listed ",
                "reviewed your",
                "ran ",
                "searched ",
            ]
            .iter()
            .any(|p| low.trim_start_matches("**").starts_with(p))
                && !low.contains("kestrel/")))
            // Not new work either: what it chose not to do, or what was there before this run.
            || (section == 1
                && [
                    "did not ",
                    "didn't ",
                    "answered ",
                    "replied ",
                    "responded ",
                    "skipped",
                    "left ",
                    "kept ",
                    "already ",
                    "confirmed ",
                    "verified ",
                    "no ",
                    "nothing ",
                ]
                .iter()
                .any(|p| low.trim_start_matches("**").starts_with(p)))
            || (section == 2 && (low.starts_with("no ") && low.contains("needed")))
            // Something they asked for in chat ("you asked for this", "you asked at setup") was
            // handled there: it isn't waiting on them.
            || (section == 2 && (low.contains("you asked") || low.contains("you requested")))
            // Its own failed step ("Update the Jobs entry (id 374c7438) notes field … needs to be
            // retried after confirming the app is accessible", review 98) isn't theirs to do.
            || (section == 2
                && ["retried", "retry", "(id ", " field", "accessible", "the tool"]
                    .iter()
                    .any(|w| low.contains(w)))
            // An offer ("if you want cash vs card added, say so") isn't something waiting on them.
            || (section == 2 && (low.starts_with("if you want") || low.contains("say so") || low.starts_with("if you'd like")))
            // "Nothing else — the reminders are ready" isn't waiting on them either.
            || (section == 2
                && ["nothing", "none", "no action", "all set", "n/a"]
                    .iter()
                    .any(|w| low.trim_start_matches(['*', ' ']).starts_with(w)))
            // Not work: restating what's in an app ("Supplies — 5 entries, $314.75 spent") or
            // saying something is already in place.
            || (section == 1
                && (low.contains("already set up")
                    || low.contains("nothing to add")
                    || low.contains("already in place")
                    || (low.contains(" entries")
                        && ![
                            "wrote", "added", "built", "drafted", "created", "updated", "filled",
                            "logged", "fixed", "moved", "made",
                        ]
                        .iter()
                        .any(|v| low.trim_start_matches("**").starts_with(v)))));
        if noise {
            continue;
        }
        match section {
            1 => done.push(item),
            2 => needs.push(item),
            0 => loose.push(item),
            _ => {}
        }
    }
    if done.is_empty() && needs.is_empty() {
        done = loose;
    }
    let tidy = |v: &mut Vec<String>| {
        let mut seen = std::collections::HashSet::new();
        v.retain(|x| seen.insert(x.to_lowercase()));
        for x in v.iter_mut() {
            *x = x.replace("**", "");
        }
    };
    tidy(&mut done);
    tidy(&mut needs);
    done.truncate(8);
    needs.truncate(6);
    (done, needs)
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<InitiativeEntry> {
    let list = |s: String| serde_json::from_str::<Vec<String>>(&s).unwrap_or_default();
    Ok(InitiativeEntry {
        id: r.get(0)?,
        at: r.get(1)?,
        realm_id: r.get(2)?,
        status: r.get(3)?,
        done: list(r.get(4)?),
        needs: list(r.get(5)?),
        report: r.get(6)?,
    })
}

impl RealmStore {
    /// On unless turned off; `default` is the host's choice when it was never set.
    pub fn initiative_enabled(&self, default: bool) -> bool {
        match self.setting("initiative.enabled").ok().flatten().as_deref() {
            Some("1") => true,
            Some("0") => false,
            _ => default,
        }
    }

    pub fn set_initiative(&self, on: bool) -> Result<(), RealmError> {
        self.set_setting("initiative.enabled", if on { "1" } else { "0" })?;
        self.set_setting(
            "initiative.next",
            &if on {
                (now_ms() + FIRST_DELAY_MS).to_string()
            } else {
                String::new()
            },
        )
    }

    pub fn initiative_next(&self) -> Option<i64> {
        self.setting("initiative.next")
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
    }

    /// Ask for a run on the next tick.
    /// "Now" on Today: run at the next tick, even outside the daytime window
    /// (that window only keeps the schedule from running while you sleep).
    pub fn initiative_soon(&self) -> Result<(), RealmError> {
        self.set_setting("initiative.force", "1")?;
        self.set_setting("initiative.next", &now_ms().to_string())
    }

    /// What ran without them in the last two days (runs on its own, routines), so chat can
    /// answer \"who changed this?\" instead of saying there's no record. `None` when nothing ran.
    pub fn background_line(&self) -> Option<String> {
        let since = now_ms() - 2 * 86_400_000;
        let ago = |at: i64| {
            let m = (now_ms() - at).max(0) / 60_000;
            if m < 60 {
                format!("{m} min ago")
            } else if m < 48 * 60 {
                format!("{} h ago", m / 60)
            } else {
                "2 days ago".to_string()
            }
        };
        let mut lines: Vec<String> = Vec::new();
        for e in self.initiative_log(6).unwrap_or_default() {
            if e.at < since || e.done.is_empty() {
                continue;
            }
            lines.push(format!(
                "- On its own ({}): {}",
                ago(e.at),
                e.done.join("; ")
            ));
        }
        for r in self.routines(None).unwrap_or_default() {
            let Some(at) = r.last_run_at.filter(|t| *t >= since) else {
                continue;
            };
            let gist: String = r
                .last_output
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(240)
                .collect();
            if !gist.is_empty() {
                lines.push(format!(
                    "- Routine \"{}\" ran ({}): {gist}",
                    r.name,
                    ago(at)
                ));
            }
        }
        if lines.is_empty() {
            return None;
        }
        Some(format!(
            "Ran without them lately (use this when they ask who changed something; it's the record):\n{}",
            lines.join("\n")
        ))
    }

    pub fn initiative_log(&self, limit: i64) -> Result<Vec<InitiativeEntry>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, at, realm_id, status, done_json, needs_json, report FROM initiative_log ORDER BY id DESC LIMIT ?1",
        )?;
        let v = st.query_map([limit], row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn add_initiative(
        &self,
        realm_id: &str,
        status: &str,
        report: &str,
    ) -> Result<InitiativeEntry, RealmError> {
        let (mut done, mut needs) = parse_report(report);
        // "Updated the Today Appointments widget" when this run changed no widget: that was
        // done in chat, at their request, not on its own.
        let run_start = now_ms() - 20 * 60_000;
        let changed_widget = self
            .mutations(20)
            .unwrap_or_default()
            .iter()
            .any(|m| m.created_at >= run_start);
        if !changed_widget {
            done.retain(|d| !d.to_lowercase().contains("widget"));
        } else {
            // That a widget was built is checked; what it says it shows isn't ("lists Dec 7–13"
            // over a widget showing last week). Today keeps only the checked part.
            for d in done.iter_mut() {
                if let Some(w) = d.find("widget").or_else(|| d.find("Widget")) {
                    let after = w + "widget".len();
                    if let Some(cut) = d[after..].find([':', '—', '(']).map(|i| after + i) {
                        d.truncate(cut);
                        let t = d.trim_end_matches([' ', '-', ',', '.']).len();
                        d.truncate(t);
                    }
                }
            }
        }
        // A step it already put on your task list isn't repeated under Needs you.
        let hour_ago = now_ms() - 3_600_000;
        let added: Vec<String> = self
            .tasks(0)
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.done_at.is_none() && t.source == "agent" && t.created_at > hour_ago)
            .map(|t| t.title)
            .collect();
        needs.retain(|n| !added.iter().any(|t| crate::tasks::mentions_task(n, t)));
        let db = self.db();
        db.execute(
            "INSERT INTO initiative_log (at, realm_id, status, done_json, needs_json, report) VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                now_ms(),
                realm_id,
                status,
                serde_json::to_string(&done).unwrap_or_default(),
                serde_json::to_string(&needs).unwrap_or_default(),
                report.chars().take(16_000).collect::<String>()
            ],
        )?;
        let id = db.last_insert_rowid();
        db.execute(
            "DELETE FROM initiative_log WHERE id <= (SELECT id FROM initiative_log ORDER BY id DESC LIMIT 1 OFFSET ?1)",
            [KEEP],
        )?;
        Ok(db.query_row(
            "SELECT id, at, realm_id, status, done_json, needs_json, report FROM initiative_log WHERE id=?1",
            [id],
            row,
        )?)
    }

    /// A "Needs you" item was handled (done in chat, or answered): it leaves Today instead of
    /// asking again for something already done.
    pub fn resolve_need(&self, id: i64, text: &str) -> Result<(), RealmError> {
        let db = self.db();
        let needs: String = db.query_row(
            "SELECT needs_json FROM initiative_log WHERE id=?1",
            [id],
            |r| r.get(0),
        )?;
        let mut v: Vec<String> = serde_json::from_str(&needs).unwrap_or_default();
        if let Some(i) = v.iter().position(|n| n == text) {
            v.remove(i);
            db.execute(
                "UPDATE initiative_log SET needs_json=?1 WHERE id=?2",
                params![serde_json::to_string(&v).unwrap_or_default(), id],
            )?;
        }
        Ok(())
    }

    pub fn initiative_status(&self, default: bool) -> Result<InitiativeStatus, RealmError> {
        let enabled = self.initiative_enabled(default);
        Ok(InitiativeStatus {
            enabled,
            next_at: if enabled {
                self.initiative_next()
            } else {
                None
            },
            // The start time of the run in progress. A run that died with the server (a crash,
            // a deploy) never cleared it, so anything older than the 15-minute limit isn't running.
            running: self
                .setting("initiative.running")
                .ok()
                .flatten()
                .and_then(|v| v.parse::<i64>().ok())
                .is_some_and(|t| t > 1 && crate::realms::now_ms() - t < 16 * 60_000),
            entries: {
                // "Add real bookings" stays up after they've added them (review 78): a card
                // asking for their data goes once app data changed after that run.
                let data_at: i64 = self
                    .db()
                    .query_row(
                        "SELECT COALESCE(MAX(updated_at), 0) FROM forged_app_data WHERE key NOT LIKE '\\_\\_%' ESCAPE '\\'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let mut v = self.initiative_log(12)?;
                for e in v.iter_mut().filter(|e| e.at < data_at) {
                    e.needs.retain(|n| !asks_for_data(n));
                }
                v
            },
            has_context: !self.tasks(0)?.is_empty()
                || self
                    .list()?
                    .iter()
                    .any(|r| !self.memories(&r.id).unwrap_or_default().is_empty()),
            routine_runs: {
                let day_ago = now_ms() - 86_400_000;
                let mut v: Vec<RoutineReport> = self
                    .routines(None)?
                    .into_iter()
                    .filter_map(|r| {
                        let at = r.last_run_at.filter(|t| *t > day_ago)?;
                        (!r.last_output.trim().is_empty()).then(|| RoutineReport {
                            id: r.id,
                            name: r.name,
                            at,
                            status: r.last_status,
                            summary: summary_of(&r.last_output),
                        })
                    })
                    .collect();
                v.sort_by_key(|r| std::cmp::Reverse(r.at));
                v.truncate(6);
                v
            },
        })
    }
}

/// A "Needs you" card that only asks them to enter their data ("Add real bookings", "Enter
/// your expenses").
fn asks_for_data(n: &str) -> bool {
    let l = n.trim().to_lowercase();
    ["add ", "enter ", "log ", "put in ", "fill in "]
        .iter()
        .any(|v| l.starts_with(v))
        && ["real ", "your ", "some ", "first "]
            .iter()
            .any(|w| l.contains(w))
}

/// The next allowed run time at or after `t`: inside the daytime window (machine clock).
pub fn next_slot(t: i64) -> i64 {
    next_slot_in(t, crate::clock::Zone::Machine)
}

/// The same, in the person's own time zone.
pub fn next_slot_in(t: i64, zone: crate::clock::Zone) -> i64 {
    let Some(d) = zone.wall(t) else {
        return t;
    };
    if d.hour() >= DAY.0 && d.hour() < DAY.1 {
        return t;
    }
    let mut day = d.date();
    if d.hour() >= DAY.1 {
        day = day.succ_opt().unwrap_or(day);
    }
    day.and_hms_opt(DAY.0, 5, 0)
        .and_then(|n| zone.instant(n))
        .unwrap_or(t)
}

fn prompt(store: &RealmStore, context_files: &[String], mail: bool) -> String {
    let recent: Vec<String> = store
        .initiative_log(5)
        .unwrap_or_default()
        .into_iter()
        .flat_map(|e| e.done.into_iter().chain(e.needs))
        .take(30)
        .collect();
    let all_routines = store.routines(None).unwrap_or_default();
    // Every routine with its schedule and job, so a run never asks for one that exists
    // under another name ("Bill check" is the weekly bill reminder).
    let routine_list: Vec<String> = all_routines
        .iter()
        .take(12)
        .map(|r| {
            let job: String = if r.kind == "prompt" {
                r.target
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(160)
                    .collect()
            } else {
                format!("recipe {}", r.target)
            };
            format!(
                "- {} ({}{}): {job}",
                r.name,
                crate::routines::describe_schedule(&r.schedule),
                if r.enabled { "" } else { ", off" }
            )
        })
        .collect();
    let routines: Vec<String> = all_routines
        .into_iter()
        .filter(|r| !r.last_output.is_empty())
        .take(6)
        .map(|r| {
            format!(
                "- {} ({}): {}",
                r.name,
                r.last_status,
                r.last_output
                    .chars()
                    .rev()
                    .take(500)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
                    .replace('\n', " ")
            )
        })
        .collect();
    let mut p = String::from(
        "Work on my goals on your own for a while — I'm not here.\n\n\
         1. Get my context: what you know about me and my open tasks are below; read the files in Context/ you haven't read (About me, my company, my to-dos). Use recall for anything else.\n\
         2. Pick the 1–3 most useful things you can move forward yourself right now, without me, and do the work itself: write the thing a task asks for (descriptions, a post, an email, a plan), research a decision on the web and write up the answer with sources, fill in an app that tracks something I care about, only with facts from my files, email or chat (never a date, amount or entry you'd have to guess). Use what you know about me (where I am, what I sell, how I like to write) instead of saying you don't know it. Prefer finishing one thing fully over starting many.\n\
         Don't split my tasks into sub-tasks or add tasks for work you could do yourself — do it. Add a task only for a real next step only I can take. Don't build a new app unless my tasks or notes ask to track something. Don't write files about research that failed; just drop it.\n\
         Save what you make under Kestrel/ in my files (Kestrel/Drafts, Kestrel/Research, Kestrel/Plans) — Context/ is for what I gave you.\n\
         Quality over volume: one finished, useful thing beats three busy ones. Never write a v2 or v3 of a file you already wrote — leave it, or write one better file. Never mark something overdue, shipped, paid or done unless their own data says so, and never add test or sample entries to their apps. Never invent prices, terms, deadlines, models, materials or product details in what you write: use [bracketed blanks] for anything their notes, files or apps don't say, and list those blanks under Needs you. Ignore files they tried to move to the Trash. Don't list something under Needs you that you also added as a task (the task is enough). If a web search comes back with nothing relevant, drop that idea. Needs you is only for things they must decide or do themselves (never something they asked for in chat: that was handled there): never about what this run didn't read or check, your tools, or code names (BalanceOwed).\n\
         Before writing a draft or adding a task, check my open tasks and Kestrel/Drafts: if one is already about the same person or thing, leave it exactly as it is (a run on its own never rewrites a draft) and don't make another. Never tick off a task unless what it asks for is really done. Facts I gave in chat or memory are known: never call them missing or leave them as blanks.\n\
         Only report what you did in THIS run, exactly as your tool calls did it: something already set up (see \"Already set up\") or done before this run (like a look applied during setup) is not new work, never list what you chose not to do, and a write that failed isn't done, and never ask me to set up a routine or app that's already listed there.\n\
         3. Do them now, fully, with your tools. Don't ask me questions — choose sensibly and note the choice. Never send, post, buy, delete or sign in: if a step needs that, stop there and list it under Needs you.\n\
         Also look after my Kestrel itself: if a routine above failed or keeps needing me, or a routine would clearly save me time (a ship-day reminder, a weekly check), say exactly what to change or set up under Needs you (in Routines, or by asking in chat) — but first check \"My routines\": never suggest one that already does that job.\n\
         4. End with exactly this report, short, in plain words:\n\
         ## Done for you\n- what you did — where it is (file, app or task)\n\
         ## Needs you\n- only decisions or steps that truly need me (or \"- nothing\")\n",
    );
    let mut known: Vec<String> = Vec::new();
    for r in store.list().unwrap_or_default() {
        for m in store
            .memories(&r.id)
            .unwrap_or_default()
            .into_iter()
            .take(12)
        {
            known.push(format!("- {}", m.content.replace('\n', " ")));
        }
    }
    if !known.is_empty() {
        p.push_str("\nWhat you know about me:\n");
        p.push_str(&known.into_iter().take(20).collect::<Vec<_>>().join("\n"));
        p.push('\n');
    }
    let open: Vec<String> = store
        .tasks(0)
        .unwrap_or_default()
        .into_iter()
        .filter(|t| t.done_at.is_none())
        .take(25)
        .map(|t| {
            if t.due.is_empty() {
                format!("- {}", t.title)
            } else {
                format!("- {} (due {})", t.title, t.due)
            }
        })
        .collect();
    if !open.is_empty() {
        p.push_str("\nMy open tasks:\n");
        p.push_str(&open.join("\n"));
        p.push('\n');
    }
    // What they said in chat lately: facts given there ("invoice #1042, 2,400 EUR, due Nov 18")
    // are known, so drafts use them instead of [blanks].
    let since = now_ms() - 3 * 86_400_000;
    let mut said: Vec<(i64, String)> = Vec::new();
    for r in store.list().unwrap_or_default() {
        for m in store.messages(&r.id, 40).unwrap_or_default() {
            if m.role == "user" && m.at > since && !m.content.starts_with("Work on my goals") {
                let t: String = m.content.replace('\n', " ").chars().take(300).collect();
                said.push((m.at, t));
            }
        }
    }
    said.sort_by_key(|(at, _)| -at);
    if !said.is_empty() {
        p.push_str("\nWhat I told you in chat lately (newest first; these are facts you know):\n");
        for (_, t) in said.into_iter().take(12) {
            p.push_str(&format!("- {t}\n"));
        }
    }
    if mail {
        p.push_str(
            "\nMy email is connected (read-only). Use search_email (days 2) to find mail from real people that needs an answer from me (skip newsletters, receipts and notifications). For each, write a short reply draft in my voice to Kestrel/Drafts/ and list it under Needs you as \"Reply to <who> about <what> — draft in Kestrel/Drafts/<file>\". You can't send email; never claim you did.\n",
        );
    }
    if !context_files.is_empty() {
        p.push_str(&format!(
            "\nFiles in Context/: {}\n",
            context_files.join(", ")
        ));
    }
    if !routine_list.is_empty() {
        p.push_str("\nMy routines (all of them; one may already do what you'd suggest under another name):\n");
        p.push_str(&routine_list.join("\n"));
        p.push('\n');
    }
    if !routines.is_empty() {
        p.push_str("\nWhat my routines reported lately (use it, don't redo it):\n");
        p.push_str(&routines.join("\n"));
        p.push('\n');
    }
    // Chat jobs that hit the step limit ("Paused after 30 tool steps"): finish them.
    let day_ago = now_ms() - 86_400_000;
    let mut paused: Vec<String> = Vec::new();
    for r in store.list().unwrap_or_default() {
        for h in store
            .search_messages(&r.id, "paused tool steps continue", 3)
            .unwrap_or_default()
        {
            if h.at > day_ago && h.role == "assistant" && h.snippet.contains("Paused") {
                paused.push(format!("- [{}] {}", r.name, h.snippet.replace('\n', " ")));
            }
        }
    }
    if !paused.is_empty() {
        p.push_str(
            "\nUnfinished chat jobs (they hit the step limit) — finishing these comes first:\n",
        );
        p.push_str(&paused.join("\n"));
        p.push('\n');
    }
    if !recent.is_empty() {
        p.push_str(
            "\nAlready done or raised in earlier runs — don't repeat these; build on them:\n",
        );
        for r in recent {
            p.push_str(&format!("- {r}\n"));
        }
    }
    p
}

impl RoutineHost {
    /// Run the initiative engine if it's on and due. `default_on` is the host's default;
    /// `(p, model)` the model unattended runs use. Returns the new entry when it ran.
    pub async fn initiative_tick(
        &self,
        default_on: bool,
        p: Provider,
        model: &str,
    ) -> Option<InitiativeEntry> {
        if !self.store.initiative_enabled(default_on) || self.cancel.is_cancelled() {
            return None;
        }
        let now = now_ms();
        // The first run, too, waits for the daytime: Today never says "next at 1:39 AM".
        let first = next_slot_in(now + FIRST_DELAY_MS, self.store.zone());
        let next = match self.store.initiative_next() {
            Some(n) => n,
            None => {
                let _ = self
                    .store
                    .set_setting("initiative.next", &first.to_string());
                return None;
            }
        };
        if now < next {
            return None;
        }
        let zone = self.store.zone();
        let forced = self
            .store
            .setting("initiative.force")
            .ok()
            .flatten()
            .as_deref()
            == Some("1");
        if forced {
            let _ = self.store.set_setting("initiative.force", "0");
        }
        // They're talking to Kestrel right now: a run on its own would save the same things
        // chat is saving (review 108: a second Garcias row and a second $180 invoice).
        if !forced && now - self.store.last_user_message_ms() < CHAT_QUIET_MS {
            let _ = self
                .store
                .set_setting("initiative.next", &(now + CHAT_QUIET_MS).to_string());
            return None;
        }
        let slot = next_slot_in(now, zone);
        if slot > now && !forced {
            let _ = self.store.set_setting("initiative.next", &slot.to_string());
            return None;
        }
        let realm = self.store.list().ok()?.into_iter().next()?;
        // Nothing to go on yet (a brand-new account, before setup): don't invent work.
        let has_context = !self.store.tasks(0).unwrap_or_default().is_empty()
            || !self
                .store
                .memories(&realm.id)
                .unwrap_or_default()
                .is_empty()
            || self.files.as_ref().is_some_and(|f| {
                std::fs::read_dir(f.root().join("Context"))
                    .map(|mut d| d.next().is_some())
                    .unwrap_or(false)
            });
        if !has_context {
            let _ = self
                .store
                .set_setting("initiative.next", &first.to_string());
            return None;
        }
        let _ = self.store.set_setting(
            "initiative.next",
            &next_slot_in(now + EVERY_HOURS * 3_600_000, zone).to_string(),
        );
        let _ = self
            .store
            .set_setting("initiative.running", &crate::realms::now_ms().to_string());
        let files: Vec<String> = self
            .files
            .as_ref()
            .and_then(|f| std::fs::read_dir(f.root().join("Context")).ok())
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| e.file_name().into_string().ok())
                    .filter(|n| !n.starts_with('.'))
                    .take(30)
                    .collect()
            })
            .unwrap_or_default();
        let context = format!(
            "You are running on your own (the initiative engine), at {}. Nobody is watching. Actions that need approval are declined automatically: list them under \"Needs you\".",
            self.store.zone().now_wall().format("%A %Y-%m-%d %H:%M")
        );
        let run = tokio::time::timeout(
            std::time::Duration::from_secs(15 * 60),
            self.ask(
                &realm.id,
                p,
                model,
                &prompt(
                    &self.store,
                    &files,
                    self.vault
                        .named_secret(crate::mail::VAULT_NAME)
                        .ok()
                        .flatten()
                        .is_some(),
                ),
                &context,
                "",
            ),
        )
        .await;
        let _ = self.store.set_setting("initiative.running", "0");
        let (status, report) = match run {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => ("error".into(), e),
            Err(_) => ("error".into(), "Timed out after 15 minutes.".into()),
        };
        self.store.add_initiative(&realm.id, &status, &report).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    #[test]
    fn restating_data_is_not_work() {
        let (d, n) = parse_report("## Done for you\n- Supplies — 5 entries, $314.75 spent total\n- Your routines are already set up, so nothing to add there\n- Drafted the permit renewal email — Kestrel/Drafts/permit.md\n## Needs you\n- If you want cash vs card added to the home screen box, say so\n- Renew the Riverside Park permit by Dec 18");
        assert_eq!(
            d,
            vec!["Drafted the permit renewal email — Kestrel/Drafts/permit.md".to_string()]
        );
        assert_eq!(
            n,
            vec!["Renew the Riverside Park permit by Dec 18".to_string()]
        );
    }

    #[test]
    fn reports_drop_what_isnt_work() {
        let (d, n) = parse_report(
            "## Done for you\n- Wrote mug descriptions — Kestrel/Drafts/mugs.md\n- Did not re-add the Dana task — it's there.\n- Already applied your look.\n- Checked for existing app data — none exists.\n- Ran multiple web searches — nothing useful; dropped.\n## Needs you\n- Price the planters — I need your costs.\n- No Kestrel routine changes needed.",
        );
        assert_eq!(
            d,
            vec!["Wrote mug descriptions — Kestrel/Drafts/mugs.md".to_string()]
        );
        assert_eq!(
            n,
            vec!["Price the planters — I need your costs.".to_string()]
        );
    }

    #[test]
    fn its_own_failed_step_isnt_theirs() {
        let (_, n) = parse_report("## Done for you\n- Drafted the Morrisons text\n## Needs you\n- Update the Jobs app entry for Morrisons (id 374c7438) notes field. This step needs to be retried after confirming the app is accessible.\n- Send the Morrisons text");
        assert_eq!(n, vec!["Send the Morrisons text".to_string()]);
    }

    #[test]
    fn a_card_asking_for_their_data_is_recognised() {
        assert!(super::asks_for_data("Add real bookings to Groomings"));
        assert!(super::asks_for_data("Enter your expenses"));
        assert!(!super::asks_for_data("Reply to Tom about Friday"));
    }

    #[test]
    fn reports_split_into_done_and_needs() {
        let (d, n) = parse_report(
            "Worked on the launch.\n\n## Done for you\n- Drafted the launch post — Drafts/launch.md\n- Added 3 tasks for the hoodie samples\n\n## Needs you\n- Pick the hoodie blank (I compared both in Research/blanks.md)\n",
        );
        assert_eq!(d.len(), 2);
        assert!(d[0].starts_with("Drafted the launch post"));
        assert_eq!(
            n,
            vec!["Pick the hoodie blank (I compared both in Research/blanks.md)"]
        );
        let (d, n) =
            parse_report("**Done for you:**\n* Built the **Leads** app\n**Needs you:**\n- nothing");
        assert_eq!((d.len(), n.len()), (1, 0));
        assert_eq!(d[0], "Built the Leads app");
        let (_, n) =
            parse_report("## Done for you\n- A\n## Needs you\n- - nothing\n- \"- nothing\"");
        assert!(n.is_empty(), "{n:?}");
        // Two reports in one run: only the last counts.
        let (d, n) = parse_report(
            "## Done for you\n- A\n## Needs you\n- X\nLet me do more.\n## Done for you\n- A\n- B\n## Needs you\n- X",
        );
        assert_eq!(
            (d, n),
            (vec!["A".to_string(), "B".into()], vec!["X".to_string()])
        );
        let (d, _) = parse_report("- one\n- two");
        assert_eq!(d, vec!["one", "two"]);
    }

    #[test]
    fn a_built_widget_keeps_only_what_was_checked() {
        let s = RealmStore::in_memory().unwrap();
        let realm = s.list().unwrap()[0].id.clone();
        s.apply_widget(
            "ThisWeeksLessons",
            "import React from \"react\";\nexport default function A() { return null; }\n",
            "lessons",
        )
        .unwrap();
        let e = s
            .add_initiative(
                &realm,
                "ok",
                "## Done for you\n- Built the This Week's Lessons widget — lists Dec 7–13: Leo Mon, Ava Fri\n- Drafted the recital email — Kestrel/Drafts/recital.md",
            )
            .unwrap();
        assert_eq!(e.done[0], "Built the This Week's Lessons widget");
        assert!(e.done[1].contains("Kestrel/Drafts/recital.md"));
    }

    #[test]
    fn a_handled_need_leaves_today() {
        let s = RealmStore::in_memory().unwrap();
        let realm = s.list().unwrap()[0].id.clone();
        let e = s
            .add_initiative(
                &realm,
                "needs_you",
                "## Needs you\n- Move Wei Chen's groom to Dec 15\n- Renew the van insurance by Dec 20",
            )
            .unwrap();
        assert_eq!(e.needs.len(), 2);
        s.resolve_need(e.id, "Move Wei Chen's groom to Dec 15")
            .unwrap();
        s.resolve_need(e.id, "not one of them").unwrap();
        assert_eq!(
            s.initiative_log(1).unwrap()[0].needs,
            vec!["Renew the van insurance by Dec 20".to_string()]
        );
    }

    #[test]
    fn log_status_and_switch() {
        let s = RealmStore::in_memory().unwrap();
        assert!(s.initiative_enabled(true) && !s.initiative_enabled(false));
        s.set_initiative(false).unwrap();
        assert!(!s.initiative_enabled(true));
        s.set_initiative(true).unwrap();
        assert!(s.initiative_next().unwrap() > now_ms());
        let realm = s.list().unwrap()[0].id.clone();
        for i in 0..(KEEP + 5) {
            s.add_initiative(&realm, "ok", &format!("## Done for you\n- thing {i}"))
                .unwrap();
        }
        let st = s.initiative_status(true).unwrap();
        assert!(st.enabled && !st.running);
        assert_eq!(st.entries[0].done, vec![format!("thing {}", KEEP + 4)]);
        assert_eq!(s.initiative_log(1000).unwrap().len() as i64, KEEP);
        // The prompt carries what was already done, so it isn't repeated.
        assert!(prompt(&s, &["About me.md".into()], false).contains("thing 64"));
        // What it knows about you and your open list are in the prompt, not left to recall.
        s.remember(
            &realm,
            "fact",
            "Runs a ceramics studio in Portland.",
            "operator",
        )
        .unwrap();
        s.add_task(&realm, "Price the 12oz planters", "", "", "you")
            .unwrap();
        // A Needs-you line that repeats a task it just added is dropped; others stay.
        s.add_task(
            &realm,
            "Visit 3 Portland cafes about stocking mugs",
            "",
            "",
            "agent",
        )
        .unwrap();
        let e = s
            .add_initiative(
                &realm,
                "ok",
                "## Done for you\n- wrote it\n## Needs you\n- Visit or email 3 Portland cafes about stocking mugs\n- Confirm the market date",
            )
            .unwrap();
        assert_eq!(e.needs, vec!["Confirm the market date".to_string()]);
        let p = prompt(&s, &[], false);
        assert!(!p.contains("search_email"));
        assert!(prompt(&s, &[], true).contains("search_email"));
        assert!(
            p.contains("ceramics studio in Portland") && p.contains("- Price the 12oz planters")
        );
        // A chat job that hit the step limit is picked up first.
        s.append_user(&realm, "build my whole shop setup").unwrap();
        s.append_reply(
            &realm,
            crate::realms::Reply {
                content: "Built the inventory app.\n\n_Paused after 30 tool steps. Say \"continue\" to keep going._",
                provider: "kilo",
                model: "m",
                status: "done",
                error: None,
                usage: None,
            },
        )
        .unwrap();
        assert!(prompt(&s, &[], false).contains("Unfinished chat jobs"));
    }

    #[test]
    fn routine_reports_skip_narration() {
        assert_eq!(
            summary_of("I'll start by checking.\n\n## Find leads\n**3 leads** added to Leads.\nTask added."),
            "3 leads added to Leads. Task added."
        );
    }

    #[test]
    fn runs_only_in_the_daytime() {
        let at = |h: u32| {
            Local
                .from_local_datetime(
                    &chrono::NaiveDate::from_ymd_opt(2030, 1, 10)
                        .unwrap()
                        .and_hms_opt(h, 30, 0)
                        .unwrap(),
                )
                .earliest()
                .unwrap()
                .timestamp_millis()
        };
        assert_eq!(next_slot(at(12)), at(12));
        let night = Local.timestamp_millis_opt(next_slot(at(2))).unwrap();
        assert_eq!((night.hour(), night.minute()), (7, 5));
        let late = Local.timestamp_millis_opt(next_slot(at(23))).unwrap();
        assert_eq!(late.hour(), 7);
        assert!(next_slot(at(23)) > at(23));
    }

    #[test]
    fn a_run_that_died_with_the_server_is_not_running() {
        let s = crate::realms::RealmStore::in_memory().unwrap();
        s.set_setting("initiative.running", "1").unwrap();
        assert!(!s.initiative_status(true).unwrap().running);
        let old = crate::realms::now_ms() - 30 * 60_000;
        s.set_setting("initiative.running", &old.to_string())
            .unwrap();
        assert!(!s.initiative_status(true).unwrap().running);
        s.set_setting("initiative.running", &crate::realms::now_ms().to_string())
            .unwrap();
        assert!(s.initiative_status(true).unwrap().running);
    }

    #[test]
    fn a_chat_message_is_seen_so_runs_wait_while_they_talk() {
        // Review 108: a run on its own saved the same clean and invoice chat was saving.
        let s = crate::realms::RealmStore::in_memory().unwrap();
        assert_eq!(s.last_user_message_ms(), 0);
        let realm = s.list().unwrap().into_iter().next().unwrap();
        s.append_user(&realm.id, "Garcias cancelled").unwrap();
        assert!(crate::realms::now_ms() - s.last_user_message_ms() < CHAT_QUIET_MS);
    }
}
