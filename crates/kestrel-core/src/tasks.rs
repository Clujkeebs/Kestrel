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

/// The operator's day from the `localDay` their device sends ("Sunday, 2026-11-29 (…)").
pub fn day_from(local_day: &str) -> Option<chrono::NaiveDate> {
    let b = local_day.as_bytes();
    (0..b.len().saturating_sub(9)).find_map(|i| {
        let part = local_day.get(i..i + 10)?;
        if !valid_due(part) || part.is_empty() {
            return None;
        }
        chrono::NaiveDate::parse_from_str(part, "%Y-%m-%d").ok()
    })
}

/// Turn what a model wrote for a due date into YYYY-MM-DD, doing the calendar math in code
/// (smaller models get it wrong): "", a date, "today", "tomorrow", "friday" / "fri" /
/// "next friday" (the next one after today), "in 3 days", "in 2 weeks", "next week".
/// "Tue Dec 8", with the year when it isn't this year ("Tue Jan 5, 2027").
pub fn day_label(d: chrono::NaiveDate, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    if d.year() == today.year() {
        d.format("%a %b %-d").to_string()
    } else {
        d.format("%a %b %-d, %Y").to_string()
    }
}

/// A day a task's own words name ("pickup Thu Dec 10", "for Friday"): a month and day, else a
/// weekday (the next one after today). None when it names no day.
pub fn named_day(text: &str, today: chrono::NaiveDate) -> Option<chrono::NaiveDate> {
    use chrono::Datelike;
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let lower = text.to_lowercase();
    let words: Vec<String> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect();
    for (i, w) in words.iter().enumerate() {
        let Some(m) = MONTHS
            .iter()
            .position(|m| w.starts_with(m) && (w.len() == 3 || w.len() >= 4 && w.len() <= 9))
        else {
            continue;
        };
        // "may" alone is too often the word, not the month: only with a day number after it.
        let day = words.get(i + 1).and_then(|d| {
            d.trim_end_matches(|c: char| c.is_alphabetic())
                .parse::<u32>()
                .ok()
        });
        if let Some(d) = day.filter(|d| (1..=31).contains(d)) {
            let mut y = today.year();
            let mut date = chrono::NaiveDate::from_ymd_opt(y, m as u32 + 1, d)?;
            // A day well behind us means next year's.
            if date < today - chrono::Duration::days(60) {
                y += 1;
                date = chrono::NaiveDate::from_ymd_opt(y, m as u32 + 1, d)?;
            }
            return Some(date);
        }
    }
    for w in &words {
        if matches!(
            w.as_str(),
            "monday"
                | "tuesday"
                | "wednesday"
                | "thursday"
                | "friday"
                | "saturday"
                | "sunday"
                | "mon"
                | "tue"
                | "wed"
                | "thu"
                | "fri"
                | "sat"
                | "sun"
        ) {
            return resolve_due(w, today)
                .ok()
                .and_then(|d| chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok());
        }
    }
    None
}

pub fn resolve_due(raw: &str, today: chrono::NaiveDate) -> Result<String, RealmError> {
    use chrono::{Datelike, Duration, Weekday};
    let t = raw.trim().to_lowercase();
    let t = t.trim_start_matches("by ").trim_start_matches("on ").trim();
    if t.is_empty() || t == "none" || t == "no date" {
        return Ok(String::new());
    }
    if valid_due(t) {
        return Ok(t.to_string());
    }
    let day = |d: chrono::NaiveDate| Ok(d.format("%Y-%m-%d").to_string());
    match t {
        "today" | "tonight" => return day(today),
        "tomorrow" => return day(today + Duration::days(1)),
        "next week" => {
            let mut d = today + Duration::days(1);
            while d.weekday() != Weekday::Mon {
                d += Duration::days(1);
            }
            return day(d);
        }
        _ => {}
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    if let ["in", n, unit] = words.as_slice() {
        if let Ok(n) = n.parse::<i64>() {
            let days = match unit.trim_end_matches('s') {
                "day" => n,
                "week" => n * 7,
                _ => -1,
            };
            if (0..=3650).contains(&days) {
                return day(today + Duration::days(days));
            }
        }
    }
    let name = t
        .trim_start_matches("next ")
        .trim_start_matches("this ")
        .trim_end_matches('.');
    let wd = match name {
        "monday" | "mon" => Some(Weekday::Mon),
        "tuesday" | "tue" | "tues" => Some(Weekday::Tue),
        "wednesday" | "wed" => Some(Weekday::Wed),
        "thursday" | "thu" | "thur" | "thurs" => Some(Weekday::Thu),
        "friday" | "fri" => Some(Weekday::Fri),
        "saturday" | "sat" => Some(Weekday::Sat),
        "sunday" | "sun" => Some(Weekday::Sun),
        _ => None,
    };
    if let Some(wd) = wd {
        let mut d = today + Duration::days(1);
        while d.weekday() != wd {
            d += Duration::days(1);
        }
        return day(d);
    }
    Err(RealmError::Invalid(format!(
        "“{raw}” isn't a date. Use YYYY-MM-DD, a weekday, today, tomorrow or “in N days”."
    )))
}

/// The one day the operator named in their message ("…on Friday", "tomorrow", "in 3 days"),
/// if exactly one. Used to correct a model's calendar arithmetic with the operator's words.
pub fn day_named_in(ask: &str) -> Option<String> {
    let t = ask.to_lowercase();
    let words: Vec<String> = t
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let mut found: Vec<String> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let phrase = match w.as_str() {
            "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
            | "today" | "tonight" | "tomorrow" => Some(w.clone()),
            "in" => match (words.get(i + 1), words.get(i + 2)) {
                (Some(n), Some(u))
                    if n.parse::<u32>().is_ok()
                        && matches!(u.as_str(), "day" | "days" | "week" | "weeks") =>
                {
                    Some(format!("in {n} {u}"))
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(p) = phrase {
            if !found.contains(&p) {
                found.push(p);
            }
        }
    }
    (found.len() == 1).then(|| found.remove(0))
}

fn clean_title(title: &str) -> Result<String, RealmError> {
    let t: String = crate::realms::plain_text(title)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if t.is_empty() {
        return Err(RealmError::Invalid("A task needs a title.".into()));
    }
    // It's their list: "the operator's" is "my" (a model's word slipping into a to-do).
    let t = t
        .replace("the operator's", "my")
        .replace("the user's", "my")
        .replace("the operator", "me")
        .replace("the user", "me");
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
        // Typed on Today with no date ("Call Max Thursday 10am"): the day is the due date.
        let (title, due) = if due.trim().is_empty() && source == "you" {
            match day_named_in(title) {
                Some(day) => {
                    let today = self.zone().now_wall().date();
                    match resolve_due(&day, today) {
                        Ok(d) if !d.is_empty() => {
                            let mut t = title.to_string();
                            for pre in ["for ", "due ", "on ", "by ", "this ", "next ", ""] {
                                let pat = format!("{pre}{day}");
                                if let Some(at) = t.to_lowercase().rfind(&pat) {
                                    t.replace_range(at..at + pat.len(), "");
                                    break;
                                }
                            }
                            (t, d)
                        }
                        _ => (title.to_string(), due.to_string()),
                    }
                }
                None => (title.to_string(), due.to_string()),
            }
        } else {
            (title.to_string(), due.to_string())
        };
        let (title, due) = (title.as_str(), due.as_str());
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

    /// Open to-dos Kestrel added that are about setting up Kestrel itself (from before that
    /// was refused): cleared off their list. Returns how many.
    pub fn drop_setup_chores(&self) -> Result<usize, RealmError> {
        let mut n = 0;
        for t in self.tasks(0)? {
            if t.done_at.is_none() && t.source == "agent" && is_setup_chore(&t.title) {
                n += usize::from(self.delete_task(&t.id)?);
            }
        }
        Ok(n)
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

/// A to-do about setting up Kestrel rather than the person's own work ("Import eBay orders
/// from CSV export", "Finish signing in to Zapier", "Turn on the ship-day routine").
pub fn is_setup_chore(title: &str) -> bool {
    let t = format!(" {} ", title.to_lowercase());
    [
        " import ",
        " export",
        " csv",
        " connect ",
        " connect your",
        " sign in to ",
        " signing in",
        " log in to ",
        " zapier",
        " kestrel",
        " api key",
        " app password",
        " upload ",
        " install ",
        " routine",
        " widget",
        " configure",
        " turn on the",
        " switch on",
        " enable ",
        " set up your",
        " setup ",
        " connector",
        " integration",
    ]
    .iter()
    .any(|w| t.contains(w))
        // "Add your clients and invoices to the Invoices app": filling in Kestrel itself.
        // "Add cleaning supplies to the Supplies app": filling in an app is Kestrel's job.
        || ([" add ", " enter ", " fill in ", " put ", " log ", " record ", " update "]
            .iter()
            .any(|w| t.starts_with(w))
            && (t.contains(" app ") || t.contains(" apps ")))
}

#[cfg(test)]
mod tests {
    #[test]
    fn lessons_for_different_people_are_different_tasks() {
        assert!(!same_task("Kim's 60-min lesson", "Tom's 60-min lesson"));
        assert!(!same_task("Lesson with Sofia", "Lesson with Maya"));
        assert!(same_task("Kim's 60-min lesson", "Kim's 60 min lesson"));
        assert!(same_task(
            "Greg Hall — Full service",
            "Full service for Greg Hall at 412 Oak St (10am Thu Dec 10)"
        ));
        assert!(same_task(
            "Set a price for the 12oz planters",
            "Price the 12oz planters"
        ));
    }

    #[test]
    fn a_task_names_its_own_day() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let d = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d);
        assert_eq!(
            named_day("Bake Tom's cake (pickup Thu Dec 10)", today),
            d(2026, 12, 10)
        );
        assert_eq!(
            named_day("Deliver order for Friday", today),
            d(2026, 12, 11)
        );
        assert_eq!(named_day("Order flour Jan 3rd", today), d(2027, 1, 3));
        assert_eq!(named_day("You may need more butter", today), None);
        assert_eq!(named_day("Call Ana", today), None);
    }

    #[test]
    fn day_label_adds_the_year_only_when_it_differs() {
        let d = |s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(
            super::day_label(d("2026-12-08"), d("2026-12-03")),
            "Tue Dec 8"
        );
        assert_eq!(
            super::day_label(d("2027-01-05"), d("2026-12-03")),
            "Tue Jan 5, 2027"
        );
    }

    #[test]
    fn setup_chores_are_not_their_work() {
        for t in [
            "Import eBay and Whatnot orders from CSV export",
            "Finish signing in to Zapier",
            "Add your clients and invoices to the Projects and Invoices apps",
            "Add cleaning supplies to the Supplies app",
            "Turn on the ship-day routine",
            "Connect your Stripe account",
            "Upload your price list to Kestrel",
        ] {
            assert!(super::is_setup_chore(t), "{t}");
        }
        for t in [
            "Ship Gengar V",
            "Reply to Card Throne about the Friday show",
            "Send invoice #1042 reminder to Dana",
            "Call the bank",
        ] {
            assert!(!super::is_setup_chore(t), "{t}");
        }
    }

    use super::*;

    #[test]
    fn due_words_become_dates_in_code() {
        let sat = chrono::NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let r = |x: &str| resolve_due(x, sat).unwrap();
        assert_eq!(r("friday"), "2026-12-04");
        assert_eq!(r("Fri"), "2026-12-04");
        assert_eq!(r("next Friday"), "2026-12-04");
        assert_eq!(r("saturday"), "2026-12-05", "a weekday means the next one");
        assert_eq!(r("today"), "2026-11-28");
        assert_eq!(r("tomorrow"), "2026-11-29");
        assert_eq!(r("in 3 days"), "2026-12-01");
        assert_eq!(r("in 2 weeks"), "2026-12-12");
        assert_eq!(r("next week"), "2026-11-30");
        assert_eq!(r("2026-12-24"), "2026-12-24");
        assert_eq!(r(""), "");
        assert!(resolve_due("someday", sat).is_err());
        assert_eq!(
            day_from("Saturday, 2026-11-28 (America/Los_Angeles)"),
            Some(sat)
        );
        assert_eq!(day_from("nope"), None);
        assert_eq!(
            day_named_in("Remind me Friday to order samples").as_deref(),
            Some("friday")
        );
        assert_eq!(
            day_named_in("do it in 3 days please").as_deref(),
            Some("in 3 days")
        );
        assert_eq!(
            day_named_in("Friday or Monday?"),
            None,
            "two days: no guess"
        );
        assert_eq!(day_named_in("buy the domain"), None);
    }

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

/// "Remind me to order hoodie samples Friday" → ("Order hoodie samples", "friday"): a plain
/// one-task ask that needs no model at all. `None` for anything else (two things at once, a
/// question, a schedule, more than one day named…), which goes to the agent as usual.
pub fn quick_task(text: &str) -> Option<(String, String)> {
    let t = text.trim();
    if t.len() > 160 || t.contains('\n') || t.contains('?') {
        return None;
    }
    let lower = t.to_lowercase();
    const STARTS: &[&str] = &[
        "remind me to ",
        "remind me ",
        "add a task to ",
        "add a task: ",
        "add a task ",
        "add task: ",
        "add task ",
        "add a todo: ",
        "add a to-do: ",
        "todo: ",
        "to do: ",
        "to-do: ",
    ];
    let start = STARTS.iter().find(|s| lower.starts_with(*s))?;
    let rest = &t[start.len()..];
    let rest_l = format!(" {}", rest.to_lowercase());
    // Two things, or anything that's really a routine or a build: the agent handles it.
    if [
        " and ", " & ", ", then", " every ", " each ", "daily", "weekly", "routine", " app",
        "widget",
    ]
    .iter()
    .any(|w| rest_l.contains(w))
        || !crate::context::route(&[rest]).is_empty()
    {
        return None;
    }
    let mut title = rest.to_string();
    let due = match day_named_in(rest) {
        Some(day) => {
            for pre in ["for ", "due ", "on ", "by ", "this ", "next ", ""] {
                let pat = format!("{pre}{day}");
                if let Some(at) = title.to_lowercase().rfind(&pat) {
                    title.replace_range(at..at + pat.len(), "");
                    break;
                }
            }
            day
        }
        // No single day: either none was named, or more than one (the agent sorts that out).
        None if [
            "monday",
            "tuesday",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
            "tomorrow",
            "today",
            "tonight",
        ]
        .iter()
        .any(|d| rest_l.contains(d)) =>
        {
            return None
        }
        None => String::new(),
    };
    // "for Friday: deliver the proofs" leaves ": deliver the proofs": no stray colon or dash.
    let title = title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" :", ":")
        .trim_matches(|c: char| {
            matches!(c, '.' | ',' | '!' | ':' | ';' | '-' | '—') || c.is_whitespace()
        })
        .to_string();
    if title.chars().count() < 2 {
        return None;
    }
    let mut c = title.chars();
    let first = c.next()?.to_uppercase().collect::<String>();
    Some((first + c.as_str(), due))
}

#[cfg(test)]
mod quick_task_tests {
    use super::quick_task;

    #[test]
    fn plain_one_task_asks_skip_the_model() {
        let q = quick_task;
        assert_eq!(
            q("Remind me to order hoodie samples Friday"),
            Some(("Order hoodie samples".into(), "friday".into()))
        );
        assert_eq!(
            q("add a task: call the printer on tuesday."),
            Some(("Call the printer".into(), "tuesday".into()))
        );
        assert_eq!(
            q("Add task buy stamps"),
            Some(("Buy stamps".into(), String::new()))
        );
        assert_eq!(
            q("remind me to ship the Charizard in 3 days"),
            Some(("Ship the Charizard".into(), "in 3 days".into()))
        );
        assert_eq!(
            q("Add a task for Friday: deliver the Patel portrait proofs."),
            Some(("Deliver the Patel portrait proofs".into(), "friday".into()))
        );
        assert_eq!(
            q("Add a task: book the venue - due Friday"),
            Some(("Book the venue".into(), "friday".into()))
        );
        // Not plain: the agent takes these.
        assert!(q("Remind me to call mom and buy stamps Friday").is_none());
        assert!(q("Remind me every Monday to check offers").is_none());
        assert!(q("Can you remind me to call?").is_none());
        assert!(q("What's on my list").is_none());
        assert!(q("Remind me to ship Monday or Tuesday").is_none());
    }

    #[test]
    fn a_quick_chase_for_someone_already_chased_adds_nothing() {
        let s = crate::realms::RealmStore::in_memory().unwrap();
        let r = s.list().unwrap()[0].id.clone();
        s.add_task(&r, "Chase Priya for the $90 she owes", "", "", "agent")
            .unwrap();
        let reply = s
            .quick_add_task(
                &r,
                "Remind me Friday to get after Priya about the money",
                None,
            )
            .unwrap();
        assert!(reply.contains("moved it to Fri"), "{reply}");
        assert_eq!(s.tasks(0).unwrap().len(), 1);
        assert!(!s.tasks(0).unwrap()[0].due.is_empty());
        let reply = s
            .quick_add_task(&r, "Remind me Friday to get after Sam about the van", None)
            .unwrap();
        assert!(reply.contains("“Get after Sam about the van”"), "{reply}");
    }
}

impl RealmStore {
    /// [`quick_task`] end to end: add it, put the ask and the answer in the space's chat, and
    /// return the answer. `None` when it isn't a plain one-task ask (or adding failed: the
    /// agent then gets the message and explains).
    pub fn quick_add_task(
        &self,
        realm_id: &str,
        ask: &str,
        local_day: Option<&str>,
    ) -> Option<String> {
        let (title, due) = quick_task(ask)?;
        let today = local_day
            .and_then(day_from)
            .unwrap_or_else(|| chrono::Local::now().date_naive());
        let due = resolve_due(&due, today).ok()?;
        let title = tidy_title(&title);
        let fmt_due = |d: &str| {
            chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")
                .map(|d| format!(" — due {}", day_label(d, today)))
                .unwrap_or_default()
        };
        // Already on the list (the same chase in other words included): say so, add nothing.
        let open = self.tasks(0).ok()?;
        let reply = if let Some(t) = open.iter().find(|t| {
            t.done_at.is_none()
                && t.realm_id == realm_id
                && (t.title.eq_ignore_ascii_case(&title)
                    || same_task(&t.title, &title)
                    || same_followup(&t.title, &title))
        }) {
            if !due.is_empty() && due != t.due {
                // Same chase, new day: move the one they have.
                let moved = self.edit_task(&t.id, None, Some(&due)).ok()?;
                format!(
                    "“{}” was already on your list, so I moved it{} instead of adding a second one.",
                    moved.title,
                    fmt_due(&moved.due).replace(" — due", " to")
                )
            } else {
                format!(
                    "“{}” is already on your list{}, so I didn't add a second one.",
                    t.title,
                    fmt_due(&t.due)
                )
            }
        } else {
            let t = self.add_task(realm_id, &title, &due, "", "you").ok()?;
            format!("Added “{}” to your tasks{}.", t.title, fmt_due(&t.due))
        };
        self.append_user(realm_id, ask).ok()?;
        self.append_reply(
            realm_id,
            crate::realms::Reply {
                content: &reply,
                provider: "kestrel",
                model: "",
                status: "done",
                error: None,
                usage: None,
            },
        )
        .ok()?;
        Some(reply)
    }
}

/// A title's content words: lowercase, no filler, plurals folded ("planters" = "planter").
pub(crate) fn content_words(t: &str) -> std::collections::BTreeSet<String> {
    const FILLER: &[&str] = &[
        "the", "a", "an", "for", "to", "of", "and", "our", "my", "your", "set", "do", "make",
        "get", "on", "in", "at", "with", "about", "up", "out", "new",
    ];
    t.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !FILLER.contains(w))
        .map(|w| {
            if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") {
                w[..w.len() - 1].to_string()
            } else {
                w.to_string()
            }
        })
        .collect()
}

/// Two titles that ask for the same thing ("Set a price for the 12oz planters" and
/// "Price the 12oz planters"): same content words, ignoring filler and plurals.
/// Names in a title: capitalised words after the first, and any "X's", leaving out months,
/// days and words that are often capitalised ("Kim's 60-min lesson" → {kim}).
fn names_in(t: &str) -> std::collections::BTreeSet<String> {
    const NOT: &[&str] = &[
        "jan",
        "january",
        "feb",
        "february",
        "mar",
        "march",
        "apr",
        "april",
        "may",
        "jun",
        "june",
        "jul",
        "july",
        "aug",
        "august",
        "sep",
        "sept",
        "september",
        "oct",
        "october",
        "nov",
        "november",
        "dec",
        "december",
        "mon",
        "monday",
        "tue",
        "tues",
        "tuesday",
        "wed",
        "wednesday",
        "thu",
        "thur",
        "thurs",
        "thursday",
        "fri",
        "friday",
        "sat",
        "saturday",
        "sun",
        "sunday",
        "i",
        "am",
        "pm",
        "today",
        "tomorrow",
    ];
    let words: Vec<&str> = t
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .filter(|w| !w.is_empty())
        .collect();
    words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let poss = w.ends_with("'s") || w.ends_with("’s");
            let base = w.trim_end_matches("'s").trim_end_matches("’s");
            let cap = base.chars().next().is_some_and(char::is_uppercase)
                && base.chars().skip(1).all(char::is_lowercase);
            ((poss || i > 0) && cap).then(|| base.to_lowercase())
        })
        .filter(|w| w.len() > 1 && !NOT.contains(&w.as_str()))
        .collect()
}

pub fn same_task(a: &str, b: &str) -> bool {
    // "Kim's 60-min lesson" and "Tom's 60-min lesson" share every word but the person: two
    // tasks (review 76 moved Kim's three times instead of adding the others).
    let (na, nb) = (names_in(a), names_in(b));
    if !na.is_empty() && !nb.is_empty() && na.is_disjoint(&nb) {
        return false;
    }
    let (x, y) = (content_words(a), content_words(b));
    if x.is_empty() || y.is_empty() {
        return a.trim().eq_ignore_ascii_case(b.trim());
    }
    let common = x.intersection(&y).count();
    let (small, big) = (x.len().min(y.len()), x.len().max(y.len()));
    (common == small && small >= 2 && big - small <= 1)
        // Every word of one in the other: "Greg Hall — Full service" and "Full service for
        // Greg Hall at 412 Oak St (10am Thu Dec 10)" are one job (review 106).
        || (common == small && small >= 4)
        || common * 4 >= big * 3
        || same_followup(a, b)
}

/// The subject of a chase or a draft, with the wording stripped: "Send payment reminder to
/// Dana at Halcyon Co (invoice #1042)" → {remind, dana, halcyon, 1042}. Chase, nudge and
/// follow-up all read as "remind"; send/draft/payment/invoice/overdue are carriers, not subject.
pub(crate) fn subject_words(t: &str) -> std::collections::BTreeSet<String> {
    const CARRIER: &[&str] = &[
        "send", "draft", "write", "email", "mail", "note", "message", "payment", "invoice",
        "overdue", "late", "unpaid", "co", "inc", "ltd", "llc", "re", "txt", "md", "polite",
        "firm", "friendly", "short",
    ];
    content_words(t)
        .into_iter()
        .filter(|w| !CARRIER.contains(&w.as_str()))
        .map(|w| match w.as_str() {
            "chase" | "remind" | "reminder" | "nudge" | "follow" | "followup" => "remind".into(),
            _ => w,
        })
        .collect()
}

/// Same subject: one side's words are all in the other's (at least two of them).
pub(crate) fn same_subject(a: &str, b: &str) -> bool {
    let (x, y) = (subject_words(a), subject_words(b));
    let (small, big) = if x.len() <= y.len() {
        (&x, &y)
    } else {
        (&y, &x)
    };
    small.len() >= 2 && small.is_subset(big)
}

/// Two chases of the same person or invoice ("Chase Halcyon Co for overdue invoice" and
/// "Send payment reminder to Dana at Halcyon Co (invoice #1042)"): one is enough.
pub(crate) fn same_followup(a: &str, b: &str) -> bool {
    let (x, y) = (subject_words(a), subject_words(b));
    if x.contains("remind") && y.contains("remind") {
        // Two words in common besides the chase itself ("bean", "there") name the same person.
        if same_subject(a, b) || x.intersection(&y).filter(|w| *w != "remind").count() >= 2 {
            return true;
        }
    }
    // Any wording of chasing money ("Chase Tom", "get after Tom about what he owes") for the
    // same named person is the same chase.
    is_chase(a) && is_chase(b) && {
        let (na, nb) = (names(a), names(b));
        !na.is_empty() && na.intersection(&nb).next().is_some()
    }
}

/// A task about getting someone to pay or reply.
fn is_chase(t: &str) -> bool {
    let l = t.to_lowercase();
    [
        "chase",
        "remind",
        "nudge",
        "follow up",
        "follow-up",
        "followup",
        "get after",
        "collect",
        "owes",
        "owed",
        "overdue",
        "unpaid",
        "payment",
        "money",
        "pay ",
    ]
    .iter()
    .any(|w| l.contains(w))
}

/// Capitalized words that name someone ("Tom", "Linda Park"), not the verbs and days that
/// start a task.
fn names(t: &str) -> std::collections::BTreeSet<String> {
    const NOT: &[&str] = &[
        "Chase",
        "Remind",
        "Get",
        "Follow",
        "Ask",
        "Call",
        "Text",
        "Email",
        "Send",
        "Collect",
        "Nudge",
        "To",
        "The",
        "Pay",
        "Check",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
        "Mon",
        "Tue",
        "Wed",
        "Thu",
        "Fri",
        "Sat",
        "Sun",
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
        "Jan",
        "Feb",
        "Mar",
        "Apr",
        "Jun",
        "Jul",
        "Aug",
        "Sep",
        "Sept",
        "Oct",
        "Nov",
        "Dec",
        "I",
        "Re",
        "About",
        "Late",
        "Overdue",
        "Invoice",
        "Payment",
        "Reminder",
    ];
    t.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_end_matches("'s").trim_end_matches('\''))
        .filter(|w| {
            w.chars().count() >= 2
                && w.chars().next().is_some_and(char::is_uppercase)
                && w.chars().skip(1).all(|c| c.is_lowercase())
                && !NOT.contains(w)
        })
        .map(str::to_lowercase)
        .collect()
}

/// "to get after Tom about…" → "Get after Tom about…": a task reads as an action.
pub fn tidy_title(t: &str) -> String {
    let t = t.trim();
    let t = ["To ", "to "]
        .iter()
        .find_map(|p| t.strip_prefix(p))
        .unwrap_or(t)
        .trim_start();
    let mut c = t.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Whether a longer line ("Visit 3 Portland cafes about stocking mugs — I won't contact…")
/// is about this task: most of the task's content words are in it.
pub fn mentions_task(text: &str, title: &str) -> bool {
    let (t, x) = (content_words(title), content_words(text));
    t.len() >= 2 && t.intersection(&x).count() * 4 >= t.len() * 3
}

#[cfg(test)]
mod typed_day_tests {
    use crate::realms::RealmStore;

    #[test]
    fn a_day_typed_in_the_title_becomes_the_due_date() {
        let s = RealmStore::in_memory().unwrap();
        let realm = s.list().unwrap()[0].id.clone();
        let t = s
            .add_task(&realm, "Call Max Thursday 10am", "", "", "you")
            .unwrap();
        assert!(!t.due.is_empty(), "due set");
        assert_eq!(t.title, "Call Max 10am");
        let plain = s.add_task(&realm, "Buy shampoo", "", "", "you").unwrap();
        assert!(plain.due.is_empty());
    }
}

#[cfg(test)]
mod same_task_tests {
    use super::{same_followup, same_task};

    #[test]
    fn matches_rewordings_not_different_steps() {
        assert!(same_task(
            "Set a price for the 12oz planters",
            "Price the 12oz planters"
        ));
        assert!(same_task(
            "Write product descriptions for the mugs",
            "write product description for mugs"
        ));
        assert!(!same_task(
            "Visit 3 Portland cafes about stocking mugs",
            "Find 3 local cafes that might stock our mugs"
        ));
        assert!(!same_task("Price the planters", "Photograph the planters"));
        assert!(!same_task("Call mom", "Call the bank"));
        // Chasing the same client or invoice, worded three ways, is one task.
        assert!(same_followup(
            "Chase Bean There about the November payment",
            "Send payment reminder to Bean There Café"
        ));
        assert!(!same_followup(
            "Remind Dana about rent",
            "Remind Max about rent"
        ));
        assert!(same_followup(
            "Chase Tom for the $240 he owes",
            "To get after Tom about the money he still owes"
        ));
        assert!(!same_followup(
            "Chase Tom for the $240 he owes",
            "Chase Linda for the $120 she owes"
        ));
        assert_eq!(
            super::tidy_title("to get after Tom about the money"),
            "Get after Tom about the money"
        );
        assert!(same_task(
            "Text Priya Shah the $450 payment reminder",
            "Send payment reminder to Priya Shah"
        ));
        assert!(same_task(
            "Chase Halcyon Co for overdue invoice",
            "Send payment reminder to Dana at Halcyon Co (invoice #1042)"
        ));
        assert!(same_task(
            "Send reminder to Dana",
            "Send payment reminder to Dana at Halcyon Co (invoice #1042)"
        ));
        assert!(!same_task(
            "Send reminder to Dana",
            "Send reminder to Ortiz"
        ));
        assert!(!same_task("Remind Ana to pay", "Remind Bob to pay"));
        assert!(super::mentions_task(
            "Visit or email 3 Portland cafes about stocking mugs — I won't contact businesses as you.",
            "Visit 3 Portland cafes about stocking mugs"
        ));
        assert!(!super::mentions_task(
            "Confirm the market booth date",
            "Visit 3 Portland cafes"
        ));
    }
}
