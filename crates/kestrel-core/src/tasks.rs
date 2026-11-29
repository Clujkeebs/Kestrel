//! Tasks: the operator's to-do list, in the realm database so it follows the account to
//! every device. People add them on the Today screen; agents add them with `add_task`
//! (from a chat, a meeting or a routine) and tick them off with `complete_task`.

use crate::realms::{now_ms, RealmError, RealmStore};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const MAX_OPEN_TASKS: i64 = 500;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub realm_id: String,
    pub title: String,
    pub notes: String,
    /// "YYYY-MM-DD", or "" for no date.
    pub due: String,
    /// "you" or "agent".
    pub source: String,
    pub created_at: i64,
    /// When it was ticked off (None = still open).
    pub done_at: Option<i64>,
}

/// A due date is "" or a real calendar date written YYYY-MM-DD.
pub fn valid_due(due: &str) -> bool {
    if due.is_empty() {
        return true;
    }
    let b = due.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |s: &str| s.parse::<u32>().ok();
    let (Some(y), Some(m), Some(d)) = (num(&due[0..4]), num(&due[5..7]), num(&due[8..10])) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (2000..=2200).contains(&y) && (1..=days).contains(&d)
}

fn clean_title(title: &str) -> Result<String, RealmError> {
    let t: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return Err(RealmError::Invalid("A task needs a title.".into()));
    }
    Ok(t.chars().take(200).collect())
}

fn check_due(due: &str) -> Result<String, RealmError> {
    let due = due.trim();
    if valid_due(due) {
        Ok(due.to_string())
    } else {
        Err(RealmError::Invalid(format!(
            "“{due}” isn't a date. Use YYYY-MM-DD, or leave it empty."
        )))
    }
}

const COLS: &str = "id, realm_id, title, notes, due, source, created_at, done_at";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        realm_id: r.get(1)?,
        title: r.get(2)?,
        notes: r.get(3)?,
        due: r.get(4)?,
        source: r.get(5)?,
        created_at: r.get(6)?,
        done_at: r.get(7)?,
    })
}

impl RealmStore {
    /// Open tasks (dated ones first, soonest first, then newest), plus tasks finished in
    /// the last `done_within_ms` so a ticked-off task doesn't vanish the moment you tap it.
    pub fn tasks(&self, done_within_ms: i64) -> Result<Vec<Task>, RealmError> {
        let since = now_ms() - done_within_ms.max(0);
        let db = self.db();
        let mut st = db.prepare(&format!(
            "SELECT {COLS} FROM tasks WHERE done_at IS NULL OR done_at >= ?1
             ORDER BY done_at IS NOT NULL, due = '', due, created_at DESC"
        ))?;
        let rows = st.query_map([since], row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn task(&self, id: &str) -> Result<Option<Task>, RealmError> {
        Ok(self
            .db()
            .query_row(&format!("SELECT {COLS} FROM tasks WHERE id=?1"), [id], row)
            .optional()?)
    }

    pub fn add_task(
        &self,
        realm_id: &str,
        title: &str,
        due: &str,
        notes: &str,
        source: &str,
    ) -> Result<Task, RealmError> {
        let title = clean_title(title)?;
        let due = check_due(due)?;
        let db = self.db();
        let open: i64 = db.query_row(
            "SELECT COUNT(*) FROM tasks WHERE done_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        if open >= MAX_OPEN_TASKS {
            return Err(RealmError::Invalid(format!(
                "You have {MAX_OPEN_TASKS} open tasks — finish or delete some first."
            )));
        }
        let exists: bool = db
            .query_row("SELECT 1 FROM realms WHERE id=?1", [realm_id], |_| Ok(true))
            .optional()?
            .unwrap_or(false);
        if !exists {
            return Err(RealmError::Invalid("That space doesn't exist.".into()));
        }
        let t = Task {
            id: format!("t_{}", crate::realms::random_hex(8)),
            realm_id: realm_id.to_string(),
            title,
            notes: notes.trim().chars().take(2000).collect(),
            due,
            source: if source == "agent" { "agent" } else { "you" }.into(),
            created_at: now_ms(),
            done_at: None,
        };
        db.execute(
            "INSERT INTO tasks (id, realm_id, title, notes, due, source, created_at, done_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL)",
            params![
                t.id,
                t.realm_id,
                t.title,
                t.notes,
                t.due,
                t.source,
                t.created_at
            ],
        )?;
        Ok(t)
    }

    /// Change a task's title and/or date (None leaves it as it is).
    pub fn edit_task(
        &self,
        id: &str,
        title: Option<&str>,
        due: Option<&str>,
    ) -> Result<Task, RealmError> {
        let mut t = self
            .task(id)?
            .ok_or_else(|| RealmError::Invalid("That task is gone.".into()))?;
        if let Some(title) = title {
            t.title = clean_title(title)?;
        }
        if let Some(due) = due {
            t.due = check_due(due)?;
        }
        self.db().execute(
            "UPDATE tasks SET title=?2, due=?3 WHERE id=?1",
            params![id, t.title, t.due],
        )?;
        Ok(t)
    }

    /// Tick a task off (or open it again).
    pub fn set_task_done(&self, id: &str, done: bool) -> Result<Task, RealmError> {
        let at = done.then(now_ms);
        let n = self
            .db()
            .execute("UPDATE tasks SET done_at=?2 WHERE id=?1", params![id, at])?;
        if n == 0 {
            return Err(RealmError::Invalid("That task is gone.".into()));
        }
        Ok(self.task(id)?.expect("just updated"))
    }

    pub fn delete_task(&self, id: &str) -> Result<bool, RealmError> {
        Ok(self.db().execute("DELETE FROM tasks WHERE id=?1", [id])? > 0)
    }

    /// Find an open task by id or by (part of) its title — how agents refer to them.
    pub fn find_open_task(&self, what: &str) -> Result<Option<Task>, RealmError> {
        let what = what.trim();
        if what.is_empty() {
            return Ok(None);
        }
        if let Some(t) = self.task(what)?.filter(|t| t.done_at.is_none()) {
            return Ok(Some(t));
        }
        let needle = what.to_lowercase();
        let open = self.tasks(0)?;
        let mut hits = open
            .into_iter()
            .filter(|t| t.done_at.is_none() && t.title.to_lowercase().contains(&needle));
        let first = hits.next();
        Ok(if hits.next().is_some() { None } else { first })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_real_dates_or_empty() {
        for ok in ["", "2026-12-04", "2028-02-29"] {
            assert!(valid_due(ok), "{ok}");
        }
        for bad in [
            "tomorrow",
            "2026-13-01",
            "2026-02-30",
            "2027-02-29",
            "26-12-04",
            "2026/12/04",
        ] {
            assert!(!valid_due(bad), "{bad}");
        }
    }

    #[test]
    fn add_list_tick_off_and_find() {
        let s = RealmStore::in_memory().unwrap();
        let a = s
            .add_task(
                "realm_ebay",
                "  Order   hoodie samples ",
                "2026-12-04",
                "",
                "agent",
            )
            .unwrap();
        assert_eq!(a.title, "Order hoodie samples");
        assert_eq!(a.source, "agent");
        let b = s
            .add_task("realm_ebay", "Buy wearhalflight.com", "", "", "you")
            .unwrap();
        let c = s
            .add_task("realm_personal", "Latin homework", "2026-12-01", "", "you")
            .unwrap();
        // Dated first (soonest first), then undated.
        let ids: Vec<_> = s.tasks(0).unwrap().into_iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![c.id.clone(), a.id.clone(), b.id.clone()]);

        assert!(s.add_task("realm_ebay", "   ", "", "", "you").is_err());
        assert!(s.add_task("realm_ebay", "x", "Friday", "", "you").is_err());
        assert!(s.add_task("nope", "x", "", "", "you").is_err());

        assert_eq!(s.find_open_task("hoodie").unwrap().unwrap().id, a.id);
        assert!(
            s.find_open_task("o").unwrap().is_none(),
            "ambiguous match finds nothing"
        );

        let done = s.set_task_done(&a.id, true).unwrap();
        assert!(done.done_at.is_some());
        assert_eq!(
            s.tasks(60_000).unwrap().last().unwrap().id,
            a.id,
            "recently done stays, last"
        );
        assert!(s.find_open_task("hoodie").unwrap().is_none());
        s.set_task_done(&a.id, false).unwrap();

        let e = s
            .edit_task(&b.id, Some("Buy the domain"), Some("2026-12-02"))
            .unwrap();
        assert_eq!(
            (e.title.as_str(), e.due.as_str()),
            ("Buy the domain", "2026-12-02")
        );
        assert!(s.delete_task(&c.id).unwrap());
        assert_eq!(s.tasks(0).unwrap().len(), 2);
    }
}
