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
            let t = crate::appcalc::totals(&source, &rows, chrono::Local::now().date_naive());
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
mod tests {
    use super::*;

    const APP: &str = "import { useAppStorage } from \"@kestrel/widget-sdk\";\nexport default function Tally() { const [n, setN] = useAppStorage(\"n\", 0); return <button onClick={() => setN(n + 1)}>{n}</button>; }";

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
            s.save_app("evil", "Evil", "", APP, "").is_err(),
            "names are PascalCase"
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
