//! Sprint 7 — App Forge. Prompt a mini-app into existence.
//!
//! A forged app is the same kind of artifact as a Live Mutation widget —
//! a single TSX module, statically validated here and only ever executed in
//! the opaque-origin `kwidget://` sandbox — but it opens in its own OS
//! window and gets a small persistent key/value store (the only "storage"
//! a generated app can touch, brokered by Rust with hard size limits).
//! Generated UI stays data, never shell code (CLAUDE.md rule 2).

use crate::mutator::{check_syntax, validate_name, validate_source};
use crate::realms::{now_ms, RealmError, RealmStore};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_APPS: i64 = 64;
pub const MAX_KEYS: i64 = 256;
/// One saved value (a whole list): room for a few thousand rows from an imported export.
pub const MAX_VALUE: usize = 512 * 1024;
pub const MAX_APP_DATA: i64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ForgedApp {
    pub name: String,
    pub title: String,
    pub blurb: String,
    pub source: String,
    pub prompt: String,
    pub version: i64,
    /// Whether "undo last change" has something to go back to.
    pub can_undo: bool,
    pub updated_at: i64,
}

fn valid_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 64
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-.:".contains(c))
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ForgedApp> {
    Ok(ForgedApp {
        name: r.get(0)?,
        title: r.get(1)?,
        blurb: r.get(2)?,
        source: r.get(3)?,
        prompt: r.get(4)?,
        version: r.get(5)?,
        can_undo: r.get::<_, Option<String>>(6)?.is_some(),
        updated_at: r.get(7)?,
    })
}

const COLS: &str = "name, title, blurb, source, prompt, version, previous_source, updated_at";

impl RealmStore {
    /// Create or update a forged app (validated). The previous version is kept for undo.
    pub fn save_app(
        &self,
        name: &str,
        title: &str,
        blurb: &str,
        source: &str,
        prompt: &str,
    ) -> Result<ForgedApp, RealmError> {
        // "TCG Inventory" is what they'd call it; save it as TCGInventory instead of refusing.
        let fixed = crate::mutator::pascal_name(name);
        let name = fixed.as_deref().unwrap_or(name);
        validate_name(name).map_err(|_| {
            RealmError::Invalid(
                "App names are PascalCase letters and digits, up to 40 (e.g. HabitTracker).".into(),
            )
        })?;
        // "Allergy &amp; diet notes" in a label string shows the escape as written; a plain
        // "&" is valid in JSX text and in strings alike.
        let cleaned = source.replace("&amp;", "&");
        let source = cleaned.as_str();
        validate_source(source)
            .and_then(|_| check_syntax(source))
            .map_err(|e| {
                RealmError::Invalid(
                    e.to_string()
                        .replace("Widget", "App")
                        .replace("widget", "app")
                        // …but the module name is what it is.
                        .replace("@kestrel/app-sdk", "@kestrel/widget-sdk"),
                )
            })?;
        let title = crate::realms::plain_text(title.trim());
        let title = title.as_str();
        let blurb = crate::realms::plain_text(blurb);
        let blurb = blurb.as_str();
        if title.is_empty() || title.chars().count() > 40 {
            return Err(RealmError::Invalid(
                "An app title must be 1–40 characters.".into(),
            ));
        }
        let blurb: String = blurb.trim().chars().take(140).collect();
        let prompt: String = prompt.chars().take(2000).collect();
        let db = self.db();
        // Rebuilding "Orders" under a new internal name updates the Orders app they have
        // rather than adding a second app with the same title.
        let same_title: Option<String> = db
            .query_row(
                "SELECT name FROM forged_apps WHERE lower(title)=lower(?2)
                 AND NOT EXISTS (SELECT 1 FROM forged_apps WHERE name=?1)",
                params![name, title],
                |r| r.get(0),
            )
            .optional()?;
        let name = same_title.as_deref().unwrap_or(name);
        let existing: Option<String> = db
            .query_row(
                "SELECT source FROM forged_apps WHERE name=?1",
                [name],
                |r| r.get(0),
            )
            .optional()?;
        if existing.is_none() {
            let n: i64 = db.query_row("SELECT COUNT(*) FROM forged_apps", [], |r| r.get(0))?;
            if n >= MAX_APPS {
                return Err(RealmError::Invalid(format!(
                    "My Apps holds up to {MAX_APPS} apps — remove one first."
                )));
            }
        }
        let now = now_ms();
        db.execute(
            "INSERT INTO forged_apps (name, title, blurb, source, prompt, version, previous_source, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,1,NULL,?6,?6)
             ON CONFLICT(name) DO UPDATE SET title=excluded.title, blurb=excluded.blurb,
               previous_source = CASE WHEN forged_apps.source = excluded.source THEN forged_apps.previous_source ELSE forged_apps.source END,
               source=excluded.source, prompt=excluded.prompt, version=forged_apps.version+1, updated_at=excluded.updated_at",
            params![name, title, blurb, source, prompt, now],
        )?;
        Ok(db.query_row(
            &format!("SELECT {COLS} FROM forged_apps WHERE name=?1"),
            [name],
            row,
        )?)
    }

    pub fn apps(&self) -> Result<Vec<ForgedApp>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(&format!(
            "SELECT {COLS} FROM forged_apps ORDER BY updated_at DESC"
        ))?;
        let v = st.query_map([], row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn app(&self, name: &str) -> Result<Option<ForgedApp>, RealmError> {
        Ok(self
            .db()
            .query_row(
                &format!("SELECT {COLS} FROM forged_apps WHERE name=?1"),
                [name],
                row,
            )
            .optional()?)
    }

    /// Go back to the previous version (one step; the undone version becomes the redo).
    pub fn undo_app(&self, name: &str) -> Result<ForgedApp, RealmError> {
        let db = self.db();
        let n = db.execute(
            "UPDATE forged_apps SET source=previous_source, previous_source=source, version=version+1, updated_at=?2
             WHERE name=?1 AND previous_source IS NOT NULL",
            params![name, now_ms()],
        )?;
        if n == 0 {
            return Err(RealmError::Invalid(format!(
                "{name} has no earlier version to go back to."
            )));
        }
        Ok(db.query_row(
            &format!("SELECT {COLS} FROM forged_apps WHERE name=?1"),
            [name],
            row,
        )?)
    }

    /// Remove an app and its stored data.
    pub fn remove_app(&self, name: &str) -> Result<bool, RealmError> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM forged_app_data WHERE app=?1", [name])?;
        let n = tx.execute("DELETE FROM forged_apps WHERE name=?1", [name])?;
        tx.commit()?;
        Ok(n > 0)
    }

    pub fn app_data(&self, name: &str) -> Result<BTreeMap<String, String>, RealmError> {
        // Their own day (time zone), not the server's.
        let today = self.zone().now_wall().date();
        let db = self.db();
        let mut st = db.prepare("SELECT key, value FROM forged_app_data WHERE app=?1")?;
        let mut v = st
            .query_map([name], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<BTreeMap<String, String>, _>>()?;
        // Rows saved before a worked-out field was fixed read true too.
        let source: String = db
            .query_row(
                "SELECT source FROM forged_apps WHERE name=?1",
                [name],
                |r| r.get(0),
            )
            .unwrap_or_default();
        for value in v.values_mut() {
            if value.contains(" (") {
                *value = plain_dates(value);
            }
            if let Some(filled) = crate::appcalc::fill(&source, value) {
                *value = filled;
            }
        }
        // The app's own totals ("Owed", "Late"), worked out here once, so a widget or an agent
        // quoting one shows exactly what the app shows. Read-only: never stored.
        let main = source
            .find("storageKey")
            .and_then(|at| {
                let rest = &source[at..];
                let q = rest.find(['"', '\''])?;
                let quote = rest[q..].chars().next()?;
                let after = &rest[q + 1..];
                Some(after[..after.find(quote)?].to_string())
            })
            .filter(|k| v.contains_key(k))
            .or_else(|| {
                v.iter()
                    .find(|(_, x)| x.trim_start().starts_with('['))
                    .map(|(k, _)| k.clone())
            });
        if let Some(rows) = main.and_then(|k| v.get(&k).cloned()) {
            let t = crate::appcalc::totals(&source, &rows, today);
            if !t.is_empty() {
                let obj: serde_json::Map<String, serde_json::Value> = t
                    .into_iter()
                    .map(|(k, x)| (k, serde_json::Value::String(x)))
                    .collect();
                v.insert(
                    "__totals".into(),
                    serde_json::Value::Object(obj).to_string(),
                );
            }
        }
        Ok(v)
    }

    /// Store one value for an app (JSON text from the sandbox). `None` deletes.
    fn form_booked_tasks(&self, app: &str, before: Option<&str>, after: &str) {
        let ids = |v: Option<&str>| -> Vec<String> {
            v.and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default()
                .iter()
                .filter_map(|r| {
                    r.get("id")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        };
        let had = ids(before);
        let Ok(serde_json::Value::Array(rows)) = serde_json::from_str::<serde_json::Value>(after)
        else {
            return;
        };
        // One entry removed with the app's own Remove button takes its to-do along.
        let now = ids(Some(after));
        let removed: Vec<serde_json::Value> = before
            .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter(|r| {
                r.get("id")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|id| !now.iter().any(|n| n == id))
            })
            .collect();
        if let [gone] = removed.as_slice() {
            if let Some(row) = gone.as_object() {
                let _ = crate::agent::drop_entry_tasks(self, row);
            }
        }
        let new: Vec<serde_json::Value> = rows
            .into_iter()
            .filter(|r| {
                r.get("id")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|id| !had.iter().any(|h| h == id))
            })
            .collect();
        // One new entry at a time is a form save; a whole list at once is an import or restore.
        if new.len() != 1 || before.is_none() {
            return;
        }
        let realm = self
            .tasks(0)
            .unwrap_or_default()
            .into_iter()
            .max_by_key(|t| t.created_at)
            .map(|t| t.realm_id)
            .or_else(|| self.list().ok()?.into_iter().next().map(|r| r.id));
        let Some(realm) = realm else {
            return;
        };
        let today = self.zone().now_wall().date();
        let input = serde_json::json!({ "app": app, "items": new });
        let _ = crate::agent::add_booked_tasks(self, &realm, &input, today);
        // Finished work saved with money still owing gets the same "Collect" to-do as from chat
        // (review 106: Ana Ruiz, added with the form, owed $48 and nothing said to collect it).
        let _ = crate::agent::add_collect_tasks(self, &realm, &input, today);
    }

    pub fn set_app_data(
        &self,
        name: &str,
        key: &str,
        value: Option<&str>,
    ) -> Result<(), RealmError> {
        if !valid_key(key) {
            return Err(RealmError::Invalid(
                "Storage keys are 1–64 letters, digits, or _-.:".into(),
            ));
        }
        let today = self.zone().now_wall().format("%Y-%m-%d").to_string();
        let db = self.db();
        if db
            .query_row(
                "SELECT 1 FROM forged_apps WHERE name=?1",
                [name],
                |_| Ok(()),
            )
            .optional()?
            .is_none()
        {
            return Err(RealmError::NotFound(name.into()));
        }
        let value = value.map(plain_dates);
        let value = value.as_deref();
        let Some(value) = value else {
            db.execute(
                "DELETE FROM forged_app_data WHERE app=?1 AND key=?2",
                params![name, key],
            )?;
            return Ok(());
        };
        // Worked-out fields (owed = price − paid) are stored true, so Spotlight, widgets and
        // agents never read a stale number.
        let source: String = db
            .query_row(
                "SELECT source FROM forged_apps WHERE name=?1",
                [name],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let filled = crate::appcalc::fill(&source, value);
        let value = filled.as_deref().unwrap_or(value);
        let later = crate::appcalc::blank_future_visits(&source, value, &today);
        let value = later.as_deref().unwrap_or(value);
        // A paid tick and its date paid move together, whoever writes (the app's own form, a
        // widget, an agent): ticked fills the date, unticked clears it, a date set ticks it.
        let prior: Option<String> = db
            .query_row(
                "SELECT value FROM forged_app_data WHERE app=?1 AND key=?2",
                params![name, key],
                |r| r.get(0),
            )
            .optional()?;
        let synced = sync_stamps(prior.as_deref(), value, &today);
        let value = synced.as_deref().unwrap_or(value);
        let dated = crate::appcalc::payment_days(&source, prior.as_deref(), value, &today);
        let value = dated.as_deref().unwrap_or(value);
        let ticked = crate::appcalc::tick_supplies(&source, prior.as_deref(), value);
        let value = ticked.as_deref().unwrap_or(value);
        if value.len() > MAX_VALUE || serde_json::from_str::<serde_json::Value>(value).is_err() {
            return Err(RealmError::Invalid(format!(
                "App values must be JSON up to {} KB.",
                MAX_VALUE / 1024
            )));
        }
        let (keys, bytes): (i64, i64) = db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(LENGTH(value)),0) FROM forged_app_data WHERE app=?1 AND key<>?2",
            params![name, key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if keys >= MAX_KEYS || bytes + value.len() as i64 > MAX_APP_DATA {
            return Err(RealmError::Invalid(
                "This app's storage is full (256 keys / 4 MB).".into(),
            ));
        }
        let before: Option<String> = db
            .query_row(
                "SELECT value FROM forged_app_data WHERE app=?1 AND key=?2",
                params![name, key],
                |r| r.get(0),
            )
            .optional()?;
        db.execute(
            "INSERT INTO forged_app_data (app,key,value,updated_at) VALUES (?1,?2,?3,?4)
             ON CONFLICT(app,key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
            params![name, key, value, now_ms()],
        )?;
        drop(db);
        // An entry added with the app's own form gets its to-do on Today the same as one added
        // in chat (reviews 102 and 103: Lena's cupcakes tomorrow had none).
        self.form_booked_tasks(name, before.as_deref(), value);
        // A task that quotes the app's total ("Collect unpaid grooms — $255 total") follows
        // the total when the data changes, instead of keeping yesterday's figure.
        if let Some(old) = before.as_deref() {
            let day = self.zone().now_wall().date();
            let was = crate::appcalc::totals(&source, old, day);
            let now = crate::appcalc::totals(&source, value, day);
            // A task about one person ("Collect $140 from Okafors") follows that person's
            // balance below, never a total (review 92: it became "Collect $242" — Tia's pay).
            let people: Vec<String> = crate::appcalc::owed_by_name(&source, value)
                .into_keys()
                .chain(crate::appcalc::owed_by_name(&source, old).into_keys())
                .filter_map(|w| crate::agent::name_word(&w))
                .collect();
            for (label, from) in &was {
                let Some((_, to)) = now.iter().find(|(l, _)| l == label) else {
                    continue;
                };
                if from == to || !from.starts_with('$') || crate::appcalc::owed_by_owner(label) {
                    continue;
                }
                for t in self.tasks(0).unwrap_or_default() {
                    if t.done_at.is_some() {
                        continue;
                    }
                    let low = t.title.to_lowercase();
                    // A to-do about one person never takes a total, whoever it names.
                    if (low.contains("collect") && low.contains(" from "))
                        || low
                            .split(|c: char| !c.is_alphanumeric())
                            .any(|w| people.iter().any(|p| p == w))
                    {
                        continue;
                    }
                    if let Some(title) = requote(&t.title, label, from, to) {
                        let _ = self.edit_task(&t.id, Some(&title), None);
                    }
                }
            }
        }
        // "Collect $45 from Jake" follows Jake's balance when it changes ($25 after a part
        // payment); paid off, the reminder is done.
        if let Some(old) = before.as_deref() {
            let was = crate::appcalc::owed_by_name(&source, old);
            let now = crate::appcalc::owed_by_name(&source, value);
            for (who, from) in &was {
                let to = now.get(who).copied().unwrap_or(0.0);
                if (to - from).abs() < 0.005 || *from <= 0.0 {
                    continue;
                }
                let Some(first) = crate::agent::name_word(who) else {
                    continue;
                };
                let from_s = crate::appcalc::money_short(*from);
                for t in self.tasks(0).unwrap_or_default() {
                    let low = t.title.to_lowercase();
                    if t.done_at.is_some()
                        || !low
                            .split(|c: char| !c.is_alphanumeric())
                            .any(|w| w == first)
                    {
                        continue;
                    }
                    // Paid off: their collect reminder is done, whatever figure it quoted.
                    if to <= 0.0 {
                        if ["collect", "chase", "owe", "unpaid", "payment"]
                            .iter()
                            .any(|w| low.contains(w))
                        {
                            let _ = self.set_task_done(&t.id, true);
                        }
                        continue;
                    }
                    let Some(title) =
                        requote(&t.title, "", &from_s, &crate::appcalc::money_short(to))
                    else {
                        continue;
                    };
                    {
                        let _ = self.edit_task(&t.id, Some(&title), None);
                    }
                }
            }
        }
        // A bill just marked paid: the reminder to chase it is done too.
        for who in newly_paid(before.as_deref().unwrap_or("[]"), value) {
            for t in self.tasks(0).unwrap_or_default() {
                let l = t.title.to_lowercase();
                if t.done_at.is_none()
                    && l.contains(&who)
                    && [
                        "remind",
                        "chase",
                        "payment",
                        "follow up",
                        "invoice",
                        "bill",
                        "owe",
                        "unpaid",
                    ]
                    .iter()
                    .any(|w| l.contains(w))
                {
                    let _ = self.set_task_done(&t.id, true);
                }
            }
        }
        Ok(())
    }
}

fn is_paid(row: &serde_json::Value) -> bool {
    let Some(o) = row.as_object() else {
        return false;
    };
    o.iter().any(|(k, v)| {
        let k = k.to_lowercase();
        (k.contains("paid") && !k.contains("unpaid") && v.as_bool() == Some(true))
            || ((k.contains("status") || k.contains("paid"))
                && v.as_str()
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case("paid")))
    })
}

/// Who each row that went from unpaid to paid is for ("alice brennan"), lowercased.
/// Words a tick and a date share ("Invoice paid" / "Date paid", "Sent" / "Sent on").
const STAMPS: [&str; 8] = [
    "paid",
    "sent",
    "done",
    "completed",
    "delivered",
    "signed",
    "shipped",
    "returned",
];

/// `after` with each row's tick and matching date kept in step, compared with `before`.
/// `None` when nothing needed changing.
fn sync_stamps(before: Option<&str>, after: &str, today: &str) -> Option<String> {
    use serde_json::Value;
    let mut rows: Value = serde_json::from_str(after).ok()?;
    let old: Vec<Value> = before
        .and_then(|b| serde_json::from_str::<Value>(b).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let list = rows.as_array_mut()?;
    let filled = |v: Option<&Value>| {
        v.and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
    };
    let mut changed = false;
    for row in list.iter_mut() {
        let Some(obj) = row.as_object_mut() else {
            continue;
        };
        let prev = obj
            .get("id")
            .and_then(|id| old.iter().find(|o| o.get("id") == Some(id)))
            .cloned();
        let ticks: Vec<String> = obj
            .iter()
            .filter(|(_, v)| v.is_boolean())
            .map(|(k, _)| k.clone())
            .collect();
        // Money still recorded on the row (a $100 check on a $200 job): unticking "Paid" means
        // not paid in full, and the day that money came in stays (review 101 lost $100 of
        // money in when a correction cleared Baker's date paid).
        let part_paid = obj.iter().any(|(k, v)| {
            let k = k.to_lowercase();
            (k.contains("paid") || k.contains("deposit") || k.contains("received"))
                && !k.contains("date")
                && !k.contains("unpaid")
                && v.as_f64().is_some_and(|n| n > 0.0)
        });
        for k in ticks {
            let kl = k.to_lowercase();
            let Some(w) = STAMPS.iter().find(|w| {
                kl.contains(*w) && !kl.contains(&format!("un{w}")) && !kl.contains("not")
            }) else {
                continue;
            };
            let Some(d) = obj
                .keys()
                .find(|d| {
                    let dl = d.to_lowercase();
                    **d != k
                        && dl.contains(w)
                        && (dl.contains("date") || dl.ends_with("at") || dl.ends_with("on"))
                })
                .cloned()
            else {
                continue;
            };
            let ka = obj[&k].as_bool().unwrap_or(false);
            let da = filled(obj.get(&d));
            let kb = prev
                .as_ref()
                .and_then(|p| p.get(&k))
                .and_then(Value::as_bool);
            let db = prev.as_ref().map(|p| filled(p.get(&d)));
            let date_same = prev.as_ref().map(|p| p.get(&d) == obj.get(&d));
            match (kb, db) {
                // A new row.
                (None, _) | (_, None) => {
                    if ka && !da {
                        obj.insert(d, Value::String(today.into()));
                        changed = true;
                    } else if !ka && da {
                        obj.insert(k, Value::Bool(true));
                        changed = true;
                    }
                }
                (Some(kb), Some(db)) => {
                    if ka && !kb && !da {
                        obj.insert(d, Value::String(today.into()));
                        changed = true;
                    } else if !ka && kb && da && date_same == Some(true) && !part_paid {
                        obj.insert(d, Value::String(String::new()));
                        changed = true;
                    } else if !ka && !kb && da && !db {
                        obj.insert(k, Value::Bool(true));
                        changed = true;
                    } else if ka && kb && db && !da {
                        obj.insert(k, Value::Bool(false));
                        changed = true;
                    }
                }
            }
        }
    }
    changed.then(|| rows.to_string())
}

fn newly_paid(before: &str, after: &str) -> Vec<String> {
    use serde_json::Value;
    let (Ok(Value::Array(old)), Ok(Value::Array(new))) = (
        serde_json::from_str::<Value>(before),
        serde_json::from_str::<Value>(after),
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in &new {
        let id = row.get("id").and_then(Value::as_str);
        let was = old
            .iter()
            .find(|r| id.is_some() && r.get("id").and_then(Value::as_str) == id);
        if !is_paid(row) || was.is_none_or(is_paid) {
            continue;
        }
        let Some(o) = row.as_object() else { continue };
        let who = o
            .iter()
            .filter(|(k, _)| {
                let k = k.to_lowercase();
                [
                    "client", "customer", "name", "who", "family", "owner", "payer",
                ]
                .iter()
                .any(|w| k.contains(w))
            })
            .find_map(|(_, v)| v.as_str().map(|s| s.trim().to_lowercase()))
            .filter(|s| s.len() >= 3);
        if let Some(w) = who {
            out.push(w);
        }
    }
    out
}

#[cfg(test)]
mod stamp_tests {
    use serde_json::{json, Value};
    fn row(after: Value, before: Option<Value>) -> Value {
        let b = before.map(|b| json!([b]).to_string());
        let out = super::sync_stamps(b.as_deref(), &json!([after]).to_string(), "2026-12-04")
            .unwrap_or_else(|| json!([after]).to_string());
        serde_json::from_str::<Value>(&out).unwrap()[0].clone()
    }
    #[test]
    fn paid_tick_and_date_paid_move_together() {
        let paid = |p: bool, d: &str| json!({"id": "a", "invoice_paid": p, "date_paid": d});
        // Ticked in an add form: the date fills.
        assert_eq!(row(paid(true, ""), None)["date_paid"], "2026-12-04");
        // Unticked: the date clears.
        assert_eq!(
            row(paid(false, "2026-12-01"), Some(paid(true, "2026-12-01")))["date_paid"],
            ""
        );
        // A date set: ticked.
        assert_eq!(
            row(paid(false, "2026-12-02"), Some(paid(false, "")))["invoice_paid"],
            true
        );
        // The date cleared: unticked.
        assert_eq!(
            row(paid(true, ""), Some(paid(true, "2026-12-01")))["invoice_paid"],
            false
        );
        // Nothing changed: left alone.
        assert_eq!(
            row(paid(true, "2026-11-30"), Some(paid(true, "2026-11-30"))),
            paid(true, "2026-11-30")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "import { useAppStorage } from \"@kestrel/widget-sdk\";\nexport default function Tally() { const [n, setN] = useAppStorage(\"n\", 0); return <button onClick={() => setN(n + 1)}>{n}</button>; }";

    #[test]
    fn unticking_paid_keeps_the_day_a_part_payment_came_in() {
        let before = r#"[{"id":"b","client":"Tom Baker","paid":100,"paidInFull":true,"datePaid":"2026-12-05"}]"#;
        let after = r#"[{"id":"b","client":"Tom Baker","paid":100,"paidInFull":false,"datePaid":"2026-12-05"}]"#;
        assert!(sync_stamps(Some(before), after, "2026-12-08").is_none());
        let none = before.replace("\"paid\":100", "\"paid\":0");
        let after0 = after.replace("\"paid\":100", "\"paid\":0");
        assert!(sync_stamps(Some(&none), &after0, "2026-12-08")
            .unwrap()
            .contains("\"datePaid\":\"\""));
    }

    #[test]
    fn paying_a_bill_closes_its_chase_task() {
        let s = RealmStore::in_memory().unwrap();
        s.save_app("Bills", "Bills", "Bills", APP, "bills").unwrap();
        let t = s
            .add_task(
                "realm_ebay",
                "Send payment reminder to Alice Brennan ($120)",
                "",
                "",
                "agent",
            )
            .unwrap();
        let other = s
            .add_task("realm_ebay", "Buy mop heads", "", "", "you")
            .unwrap();
        let row = |paid: bool| {
            format!(
                "[{{\"id\":\"b1\",\"client\":\"Alice Brennan\",\"amount\":120,\"paid\":{paid}}}]"
            )
        };
        s.set_app_data("Bills", "items", Some(&row(false))).unwrap();
        assert!(s.task(&t.id).unwrap().unwrap().done_at.is_none());
        s.set_app_data("Bills", "items", Some(&row(true))).unwrap();
        assert!(s.task(&t.id).unwrap().unwrap().done_at.is_some());
        assert!(s.task(&other.id).unwrap().unwrap().done_at.is_none());
    }

    #[test]
    fn a_task_quoting_the_total_follows_it() {
        let s = RealmStore::in_memory().unwrap();
        let src = r#"import { Tracker } from "@kestrel/widget-sdk"; export default function G() { return <Tracker storageKey="grooms" fields={[{key:"dog"},{key:"status",type:"select",options:["Done","No-show"]},{key:"price",type:"money"},{key:"fee",label:"No-show fee",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.price + r.fee}]} totals={[{label:"Owed",sum:"owed"}]} />; }"#;
        s.save_app("Grooms", "Grooms", "", src, "grooms").unwrap();
        let rows = |price: u32| {
            format!("[{{\"dog\":\"Biscuit\",\"status\":\"Done\",\"price\":{price},\"fee\":0}},{{\"dog\":\"Rex\",\"status\":\"No-show\",\"price\":85,\"fee\":30}}]")
        };
        s.set_app_data("Grooms", "grooms", Some(&rows(65))).unwrap();
        let t = s
            .add_task(
                "realm_ebay",
                "Collect unpaid grooms — $95 total",
                "",
                "",
                "agent",
            )
            .unwrap();
        s.set_app_data("Grooms", "grooms", Some(&rows(85))).unwrap();
        assert_eq!(
            s.task(&t.id).unwrap().unwrap().title,
            "Collect unpaid grooms — $115 total"
        );
    }

    #[test]
    fn an_order_saved_with_the_form_gets_its_to_do() {
        let s = RealmStore::in_memory().unwrap();
        let src = r#"export default function O() { return <Tracker storageKey="orders" fields={[{key:"customer",label:"Customer"},{key:"item",label:"Item"},{key:"date",label:"Pickup date",type:"date"},{key:"price",type:"money"}]} />; }"#;
        s.save_app("Orders", "Orders", "", src, "o").unwrap();
        let tomorrow = (s.zone().now_wall().date() + chrono::Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();
        s.set_app_data("Orders", "orders", Some("[]")).unwrap();
        let open = |s: &RealmStore| s.tasks(0).unwrap().len();
        let before = open(&s);
        let one = format!(
            r#"[{{"id":"a1","customer":"Lena Park","item":"Cupcakes","date":"{tomorrow}","price":40}}]"#
        );
        s.set_app_data("Orders", "orders", Some(&one)).unwrap();
        assert_eq!(open(&s), before + 1);
        let task = s
            .tasks(0)
            .unwrap()
            .into_iter()
            .max_by_key(|t| t.created_at)
            .unwrap();
        assert!(task.title.contains("Lena Park"), "{}", task.title);
        // Saving the same list again (an edit) adds nothing.
        s.set_app_data("Orders", "orders", Some(&one)).unwrap();
        assert_eq!(open(&s), before + 1);
        // Another visit for the same customer on another day gets its own to-do.
        let later = (s.zone().now_wall().date() + chrono::Duration::days(3))
            .format("%Y-%m-%d")
            .to_string();
        let two = one.replace(
            "}]",
            &format!(r#"}},{{"id":"a2","customer":"Lena Park","item":"Cupcakes","date":"{later}","price":40}}]"#),
        );
        s.set_app_data("Orders", "orders", Some(&two)).unwrap();
        assert_eq!(open(&s), before + 2);
    }

    #[test]
    fn removing_an_entry_takes_its_to_do_along() {
        // Review 105: a deleted Dec 11 lesson left "Maya Chen — Private 1hr" on Today.
        let s = RealmStore::in_memory().unwrap();
        let src = r#"export default function L() { return <Tracker storageKey="lessons" fields={[{key:"student",label:"Student"},{key:"date",label:"Date",type:"date"},{key:"price",type:"money"}]} />; }"#;
        s.save_app("Lessons", "Lessons", "", src, "l").unwrap();
        let day = (s.zone().now_wall().date() + chrono::Duration::days(2))
            .format("%Y-%m-%d")
            .to_string();
        s.set_app_data("Lessons", "lessons", Some("[]")).unwrap();
        let one = format!(r#"[{{"id":"m1","student":"Maya Chen","date":"{day}","price":60}}]"#);
        s.set_app_data("Lessons", "lessons", Some(&one)).unwrap();
        let maya = |s: &RealmStore| {
            s.tasks(0)
                .unwrap()
                .into_iter()
                .filter(|t| t.done_at.is_none() && t.title.contains("Maya"))
                .count()
        };
        assert_eq!(maya(&s), 1);
        // Their own to-do about Maya stays.
        let realm = s.list().unwrap()[0].id.clone();
        s.add_task(&realm, "Call Maya's mom", &day, "", "you")
            .unwrap();
        s.set_app_data("Lessons", "lessons", Some("[]")).unwrap();
        let left: Vec<String> = s
            .tasks(0)
            .unwrap()
            .into_iter()
            .filter(|t| t.done_at.is_none() && t.title.contains("Maya"))
            .map(|t| t.title)
            .collect();
        assert_eq!(left, vec!["Call Maya's mom".to_string()]);
    }

    #[test]
    fn a_booked_groom_is_named_for_the_dog() {
        // Review 107: bookings made "Full groom — Full groom" beside the agent's own task.
        let s = RealmStore::in_memory().unwrap();
        let src = r#"export default function G() { return <Tracker storageKey="grooms" fields={[{key:"dog",label:"Dog"},{key:"date",label:"Date",type:"date"},{key:"service",label:"Service",type:"select",options:["Bath & tidy","Full groom"]},{key:"status",type:"select",options:["Booked","Done"]}]} />; }"#;
        s.save_app("GroomingLog", "Grooming Log", "", src, "g")
            .unwrap();
        let day = (s.zone().now_wall().date() + chrono::Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();
        s.set_app_data("GroomingLog", "grooms", Some("[]")).unwrap();
        let one = format!(
            r#"[{{"id":"r1","dog":"Rocky","date":"{day}","service":"Bath & tidy","status":"Booked"}}]"#
        );
        s.set_app_data("GroomingLog", "grooms", Some(&one)).unwrap();
        let titles: Vec<String> = s
            .tasks(0)
            .unwrap()
            .into_iter()
            .filter(|t| t.done_at.is_none())
            .map(|t| t.title)
            .collect();
        assert_eq!(titles, vec!["Rocky — Bath & tidy".to_string()]);
    }

    #[test]
    fn a_part_paid_job_added_with_the_form_gets_a_collect_to_do() {
        // Review 106: Ana Ruiz, added with the form, owed $48 and Today said nothing.
        let s = RealmStore::in_memory().unwrap();
        let src = r#"export default function J() { return <Tracker storageKey="jobs" fields={[{key:"customer",label:"Customer"},{key:"date",label:"Date",type:"date"},{key:"totalPrice",label:"Total price",type:"money"},{key:"amountPaid",label:"Amount paid",type:"money"},{key:"status",label:"Status",type:"select",options:["Booked","Done"]},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.status === "Done" ? r.totalPrice - r.amountPaid : 0}]} />; }"#;
        s.save_app("Jobs", "Jobs", "", src, "j").unwrap();
        let day = s.zone().now_wall().date().format("%Y-%m-%d").to_string();
        s.set_app_data("Jobs", "jobs", Some("[]")).unwrap();
        let one = format!(
            r#"[{{"id":"a1","customer":"Ana Ruiz","date":"{day}","totalPrice":98,"amountPaid":50,"status":"Done","owed":48}}]"#
        );
        s.set_app_data("Jobs", "jobs", Some(&one)).unwrap();
        let titles: Vec<String> = s
            .tasks(0)
            .unwrap()
            .into_iter()
            .filter(|t| t.done_at.is_none())
            .map(|t| t.title)
            .collect();
        assert!(
            titles.iter().any(|t| t == "Collect $48 from Ana Ruiz"),
            "{titles:?}"
        );
    }

    #[test]
    fn helpers_pay_and_honorifics_never_make_wrong_collect_to_dos() {
        // Review 108: Tia's pay made "Collect $100 from Priya Shah deep clean", and "Collect $60
        // from Mrs. Okafor" turned into the Cleans total ($340, $440, $220) as rows changed.
        let s = RealmStore::in_memory().unwrap();
        let day = s.zone().now_wall().date().format("%Y-%m-%d").to_string();
        let pay = r#"export default function T() { return <Tracker storageKey="tiaPay" title="Tia's pay" fields={[{key:"description",label:"Description",type:"text"},{key:"date",label:"Date",type:"date"},{key:"hours",label:"Hours",type:"number"},{key:"owed",label:"Owed",type:"money",compute:(r)=>(r.hours||0)*20}]} totals={[{label:"Owe Tia",sum:"owed"}]} />; }"#;
        s.save_app("TiaPay", "Tia's pay", "", pay, "t").unwrap();
        s.set_app_data("TiaPay", "tiaPay", Some("[]")).unwrap();
        let one = format!(
            r#"[{{"id":"p1","description":"Priya Shah deep clean","date":"{day}","hours":5,"owed":100}}]"#
        );
        s.set_app_data("TiaPay", "tiaPay", Some(&one)).unwrap();
        assert!(
            s.tasks(0)
                .unwrap()
                .iter()
                .all(|t| !t.title.contains("Collect")),
            "{:?}",
            s.tasks(0).unwrap()
        );
        let src = r#"export default function C() { return <Tracker storageKey="cleans" title="Cleans" fields={[{key:"client",label:"Client"},{key:"date",label:"Date",type:"date"},{key:"price",type:"money"},{key:"amountPaid",label:"Amount paid",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.price - r.amountPaid}]} totals={[{label:"Owed",sum:"owed",tone:"bad"}]} />; }"#;
        s.save_app("Cleans", "Cleans", "", src, "c").unwrap();
        s.set_app_data("Cleans", "cleans", Some("[]")).unwrap();
        let rows = |more: &str| {
            format!(
                r#"[{{"id":"o","client":"Mrs. Okafor","date":"{day}","price":120,"amountPaid":60,"owed":60}}{more}]"#
            )
        };
        s.set_app_data("Cleans", "cleans", Some(&rows(""))).unwrap();
        let okafor = s
            .tasks(0)
            .unwrap()
            .into_iter()
            .find(|t| t.title.contains("Okafor") && t.title.starts_with("Collect"))
            .unwrap();
        assert_eq!(okafor.title, "Collect $60 from Mrs. Okafor");
        let other = format!(
            r#",{{"id":"g","client":"the Garcias","date":"{day}","price":40,"amountPaid":0,"owed":40}}"#
        );
        s.set_app_data("Cleans", "cleans", Some(&rows(&other)))
            .unwrap();
        assert_eq!(
            s.task(&okafor.id).unwrap().unwrap().title,
            "Collect $60 from Mrs. Okafor"
        );
        // Her balance changing moves her own to-do, matched by surname, not "mrs".
        let paid = rows(&other).replace(
            r#""amountPaid":60,"owed":60"#,
            r#""amountPaid":100,"owed":20"#,
        );
        s.set_app_data("Cleans", "cleans", Some(&paid)).unwrap();
        assert_eq!(
            s.task(&okafor.id).unwrap().unwrap().title,
            "Collect $20 from Mrs. Okafor"
        );
    }

    #[test]
    fn a_task_for_one_person_follows_their_balance() {
        let s = RealmStore::in_memory().unwrap();
        let src = r#"export default function S() { return <Tracker storageKey="sessions" fields={[{key:"student",label:"Student"},{key:"price",type:"money"},{key:"amountPaid",label:"Amount paid",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.price - r.amountPaid}]} />; }"#;
        s.save_app("Sessions", "Sessions", "", src, "s").unwrap();
        let rows = |paid: u32| {
            format!("[{{\"student\":\"Jake Lin\",\"price\":45,\"amountPaid\":{paid}}},{{\"student\":\"Priya\",\"price\":45,\"amountPaid\":0}}]")
        };
        s.set_app_data("Sessions", "sessions", Some(&rows(0)))
            .unwrap();
        let jake = s
            .add_task("realm_ebay", "Collect $45 from Jake", "", "", "agent")
            .unwrap();
        let priya = s
            .add_task("realm_ebay", "Collect $45 from Priya", "", "", "agent")
            .unwrap();
        s.set_app_data("Sessions", "sessions", Some(&rows(20)))
            .unwrap();
        assert_eq!(
            s.task(&jake.id).unwrap().unwrap().title,
            "Collect $25 from Jake"
        );
        assert_eq!(
            s.task(&priya.id).unwrap().unwrap().title,
            "Collect $45 from Priya"
        );
        s.set_app_data("Sessions", "sessions", Some(&rows(45)))
            .unwrap();
        assert!(s.task(&jake.id).unwrap().unwrap().done_at.is_some());
    }

    #[test]
    fn a_collect_task_never_follows_the_helpers_pay() {
        // Review 92: "Collect $140 from Okafors" became "Collect $242 from Okafors" (Tia's pay)
        // and stayed open after they paid.
        let s = RealmStore::in_memory().unwrap();
        let src = r#"export default function J() { return <Tracker storageKey="jobs" fields={[{key:"client",label:"Client"},{key:"price",type:"money"},{key:"amountPaid",label:"Amount paid",type:"money"},{key:"tiaHours",label:"Tia hours",type:"number"},{key:"balance",label:"Balance owed",type:"money",compute:(r)=>r.price - r.amountPaid},{key:"oweTia",label:"Owe Tia",type:"money",compute:(r)=>r.tiaHours * 22}]} totals={[{label:"Owed",sum:"balance"},{label:"Owe Tia",sum:"oweTia"}]} />; }"#;
        s.save_app("Jobs", "Jobs", "", src, "s").unwrap();
        let rows = |paid: u32, hours: u32| {
            format!("[{{\"client\":\"Okafors\",\"price\":140,\"amountPaid\":{paid},\"tiaHours\":{hours}}}]")
        };
        s.set_app_data("Jobs", "jobs", Some(&rows(0, 0))).unwrap();
        let t = s
            .add_task("realm_ebay", "Collect $140 from Okafors", "", "", "agent")
            .unwrap();
        s.set_app_data("Jobs", "jobs", Some(&rows(0, 6))).unwrap();
        assert_eq!(
            s.task(&t.id).unwrap().unwrap().title,
            "Collect $140 from Okafors"
        );
        s.set_app_data("Jobs", "jobs", Some(&rows(140, 6))).unwrap();
        assert!(s.task(&t.id).unwrap().unwrap().done_at.is_some());
        assert!(crate::appcalc::owed_by_owner("Owe Tia"));
        assert!(!crate::appcalc::owed_by_owner("Balance owed"));
    }

    #[test]
    fn a_priced_by_choice_job_follows_a_correction() {
        // Review 96: Rocco changed from a bath ($85) to a full groom ($125); the app showed
        // $125 but its stored balance, the Owed widget and the to-do kept $85.
        let s = RealmStore::in_memory().unwrap();
        let src = r#"export default function J() { return <Tracker storageKey="jobs" fields={[{key:"owner",label:"Owner"},{key:"size",type:"select",options:["Small","Large"]},{key:"service",type:"select",options:["Bath & brush","Full groom"]},{key:"addon",label:"Add-ons",type:"select",options:["None","Nail grind","Teeth"]},{key:"price",label:"Price",type:"money",compute:(r) => (r.size === "Large" ? (r.service === "Full groom" ? 125 : 85) : (r.service === "Full groom" ? 95 : 65)) + (r.addon === "Nail grind" ? 15 : r.addon === "Teeth" ? 10 : 0)},{key:"amountPaid",label:"Amount paid",type:"money"},{key:"balance",label:"Balance owed",type:"money",compute:(r)=>Math.max(0, r.price - (r.amountPaid || 0))}]} totals={[{label:"Owed",sum:"balance"}]} />; }"#;
        s.save_app("GroomingJobs", "Grooming Jobs", "", src, "s")
            .unwrap();
        let rows = |svc: &str| {
            format!("[{{\"id\":\"a\",\"owner\":\"Sam Patel\",\"size\":\"Large\",\"service\":\"{svc}\",\"addon\":\"None\",\"amountPaid\":0}}]")
        };
        s.set_app_data("GroomingJobs", "jobs", Some(&rows("Bath & brush")))
            .unwrap();
        let t = s
            .add_task("realm_ebay", "Collect $85 from Sam Patel", "", "", "agent")
            .unwrap();
        s.set_app_data("GroomingJobs", "jobs", Some(&rows("Full groom")))
            .unwrap();
        let data = s.app_data("GroomingJobs").unwrap();
        let stored: serde_json::Value = serde_json::from_str(&data["jobs"]).unwrap();
        assert_eq!(stored[0]["price"], 125, "{stored}");
        assert_eq!(stored[0]["balance"], 125, "{stored}");
        assert_eq!(
            s.task(&t.id).unwrap().unwrap().title,
            "Collect $125 from Sam Patel"
        );
    }

    #[test]
    fn forge_update_undo_remove() {
        let s = RealmStore::in_memory().unwrap();
        let a = s
            .save_app("Tally", "Tally", "Count things", APP, "a counter")
            .unwrap();
        assert_eq!((a.version, a.can_undo), (1, false));
        let v2 = APP.replace("n + 1", "n + 2");
        let b = s
            .save_app("Tally", "Tally", "Count things", &v2, "by twos")
            .unwrap();
        assert_eq!((b.version, b.can_undo), (2, true));
        let back = s.undo_app("Tally").unwrap();
        assert_eq!(back.source, APP);
        assert!(back.can_undo, "undo is itself undoable (redo)");
        assert_eq!(s.undo_app("Tally").unwrap().source, v2);
        assert!(s.undo_app("Nope").is_err());

        s.set_app_data("Tally", "n", Some("3")).unwrap();
        assert_eq!(
            s.app_data("Tally").unwrap().get("n").map(String::as_str),
            Some("3")
        );
        assert!(s.remove_app("Tally").unwrap());
        assert!(s.app("Tally").unwrap().is_none());
        assert!(
            s.app_data("Tally").unwrap().is_empty(),
            "data goes with the app"
        );
    }

    #[test]
    fn forged_apps_obey_the_widget_sandbox_rules() {
        let s = RealmStore::in_memory().unwrap();
        assert!(s
            .save_app(
                "Evil",
                "Evil",
                "",
                "export default function E() { fetch('https://x'); return null; }",
                ""
            )
            .is_err());
        assert!(
            s.save_app("9 lives", "Evil", "", APP, "").is_err(),
            "names start with a letter"
        );
        assert_eq!(
            s.save_app("TCG Inventory", "TCG Inventory", "", APP, "")
                .unwrap()
                .name,
            "TCGInventory",
            "a name with spaces is made valid, not refused"
        );
        assert!(s.save_app("Ok", "", "", APP, "").is_err(), "needs a title");
        let err = s
            .save_app(
                "Bad",
                "Bad",
                "",
                "import x from \"os\";\nexport default function B() { return null; }",
                "",
            )
            .unwrap_err();
        assert!(err.to_string().contains("Apps may only import"), "{err}");
    }

    #[test]
    fn app_storage_is_bounded_and_scoped() {
        let s = RealmStore::in_memory().unwrap();
        s.save_app("Tally", "Tally", "", APP, "").unwrap();
        assert!(
            s.set_app_data("Ghost", "k", Some("1")).is_err(),
            "no storage for apps that don't exist"
        );
        assert!(s.set_app_data("Tally", "../k", Some("1")).is_err());
        assert!(s.set_app_data("Tally", "k", Some("not json")).is_err());
        assert!(s
            .set_app_data(
                "Tally",
                "k",
                Some(&format!("\"{}\"", "x".repeat(MAX_VALUE)))
            )
            .is_err());
        s.set_app_data("Tally", "k", Some("{\"a\":1}")).unwrap();
        s.set_app_data("Tally", "k", None).unwrap();
        assert!(s.app_data("Tally").unwrap().is_empty());
    }
}

/// `"2026-12-07 (Mon)"` → `"2026-12-07"`: a date an agent copied with its weekday label
/// reads as no date at all to the app and its widgets.
pub fn plain_dates(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < b.len() {
        // "YYYY-MM-DD (Ddd)" inside quotes: 1 + 10 + 6 + 1.
        if b[i] == b'"'
            && i + 17 < b.len()
            && b[i + 17] == b'"'
            && b[i + 11] == b' '
            && b[i + 12] == b'('
            && b[i + 16] == b')'
        {
            let d = &text[i + 1..i + 11];
            if chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok() {
                out.push('"');
                out.push_str(d);
                out.push('"');
                i += 18;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod plain_date_tests {
    #[test]
    fn weekday_labels_are_dropped_from_saved_dates() {
        assert_eq!(
            super::plain_dates(r#"[{"when":"2026-12-07 (Mon)","n":"(Mon)"}]"#),
            r#"[{"when":"2026-12-07","n":"(Mon)"}]"#
        );
    }
}

/// `title` with the old total swapped for the new one, when it quotes that total ("$255" or
/// "$255.00") as money owed or as the total itself. None when it doesn't.
fn requote(title: &str, label: &str, from: &str, to: &str) -> Option<String> {
    let low = title.to_lowercase();
    let about = low.contains("total")
        || (!label.is_empty() && low.contains(&label.to_lowercase()))
        || ["owe", "owed", "unpaid", "collect", "outstanding"]
            .iter()
            .any(|w| low.contains(w));
    if !about {
        return None;
    }
    let short = from.strip_suffix(".00").unwrap_or(from);
    let to_short = to.strip_suffix(".00").unwrap_or(to);
    for (old, new) in [(from, to), (short, to_short)] {
        if let Some(at) = title.find(old) {
            // "$255" must not match inside "$2,550".
            let next = title[at + old.len()..].chars().next();
            if next.is_some_and(|c| c.is_ascii_digit() || c == ',' || c == '.') && old == short {
                continue;
            }
            return Some(format!(
                "{}{}{}",
                &title[..at],
                new,
                &title[at + old.len()..]
            ));
        }
    }
    None
}

#[cfg(test)]
mod requote_tests {
    use super::requote;

    #[test]
    fn a_task_follows_the_apps_total() {
        assert_eq!(
            requote(
                "Collect unpaid grooms — $255 total",
                "Owed",
                "$255.00",
                "$305.00"
            )
            .as_deref(),
            Some("Collect unpaid grooms — $305 total")
        );
        assert_eq!(
            requote("Buy clippers for $255", "Owed", "$255.00", "$305.00"),
            None
        );
        assert_eq!(
            requote("Collect $2,550 owed", "Owed", "$255.00", "$305.00"),
            None
        );
    }
}
