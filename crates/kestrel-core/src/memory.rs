//! Long-term realm memory. Facts, preferences and notes the operator (or an
//! agent, on their behalf) wants Kestrel to keep. Stored per realm in the
//! realm database, searched with SQLite FTS5 (BM25) — offline and instant.
//! Recall is scoped to one realm, so memory obeys the same hard walls as chat.

use crate::realms::{now_ms, RealmError, RealmStore};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

pub const MAX_CONTENT: usize = 2000;
pub const MAX_PER_REALM: i64 = 5000;
const CONTEXT_BUDGET: usize = 1800;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryItem {
    pub id: i64,
    pub kind: String,
    pub content: String,
    pub pinned: bool,
    pub source: String,
    pub updated_at: i64,
}

const STOP: &[&str] = &[
    "the", "and", "for", "you", "your", "are", "was", "what", "with", "that", "this", "have",
    "from", "can", "how", "but", "not", "all", "any", "about", "into", "just", "please", "tell",
    "me", "my", "is", "it", "to", "of", "in", "on", "a", "an", "do", "does", "did", "i", "we",
    "our",
];

/// Turn free text into a safe FTS5 query: quoted words OR'd together.
pub fn fts_query(text: &str) -> Option<String> {
    let mut words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .map(|w| w.to_lowercase())
        .filter(|w| w.chars().count() >= 2 && !STOP.contains(&w.as_str()))
        .collect();
    words.sort();
    words.dedup();
    words.truncate(24);
    if words.is_empty() {
        None
    } else {
        Some(
            words
                .iter()
                .map(|w| format!("\"{w}\""))
                .collect::<Vec<_>>()
                .join(" OR "),
        )
    }
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryItem> {
    Ok(MemoryItem {
        id: r.get(0)?,
        kind: r.get(1)?,
        content: r.get(2)?,
        pinned: r.get::<_, i64>(3)? != 0,
        source: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

/// Does the saved memory `old` already say everything in `new`? Most of `new`'s content
/// words are in it, and neither adds a "not"/"no longer" the other lacks (a change of fact).
fn covers(old: &str, new: &str) -> bool {
    if old.trim() == new.trim() {
        return false;
    }
    let (o, n) = (
        crate::tasks::content_words(old),
        crate::tasks::content_words(new),
    );
    if n.len() < 3 {
        return false;
    }
    const FLIP: &[&str] = &[
        "not", "no", "never", "don", "doesn", "isn", "won", "stopped", "longer", "now", "instead",
        "anymore",
    ];
    if o.symmetric_difference(&n)
        .any(|w| FLIP.contains(&w.as_str()))
    {
        return false;
    }
    n.intersection(&o).count() * 5 >= n.len() * 4
}

impl RealmStore {
    /// Save a memory. Identical content in the same realm is refreshed, not duplicated.
    pub fn remember(
        &self,
        realm_id: &str,
        kind: &str,
        content: &str,
        source: &str,
    ) -> Result<MemoryItem, RealmError> {
        let content = content.trim();
        if content.is_empty() || content.chars().count() > MAX_CONTENT {
            return Err(RealmError::Invalid(format!(
                "A memory must be 1–{MAX_CONTENT} characters."
            )));
        }
        let kind = match kind {
            "fact" | "preference" | "note" => kind,
            "" => "fact",
            _ => {
                return Err(RealmError::Invalid(
                    "Memory kind must be fact, preference or note.".into(),
                ))
            }
        };
        self.get(realm_id)?;
        // The same fact said again in other words ("Grooms dogs alone in Austin" after
        // "From setup: I groom dogs on my own in Austin…") refreshes the one already saved.
        let covering = self
            .memories(realm_id)?
            .into_iter()
            .find(|m| covers(&m.content, content))
            .map(|m| m.id);
        if let Some(id) = covering {
            let db = self.db();
            db.execute(
                "UPDATE realm_memory SET updated_at=?2 WHERE id=?1",
                params![id, now_ms()],
            )?;
            return Ok(db.query_row(
                "SELECT id, kind, content, pinned, source, updated_at FROM realm_memory WHERE id=?1",
                [id],
                row,
            )?);
        }
        let db = self.db();
        let existing: Option<i64> = db
            .query_row(
                "SELECT id FROM realm_memory WHERE realm_id=?1 AND content=?2",
                params![realm_id, content],
                |r| r.get(0),
            )
            .optional()?;
        let id = if let Some(id) = existing {
            db.execute(
                "UPDATE realm_memory SET updated_at=?2, kind=?3 WHERE id=?1",
                params![id, now_ms(), kind],
            )?;
            id
        } else {
            let count: i64 = db.query_row(
                "SELECT COUNT(*) FROM realm_memory WHERE realm_id=?1",
                [realm_id],
                |r| r.get(0),
            )?;
            if count >= MAX_PER_REALM {
                return Err(RealmError::Invalid(
                    "This realm's memory is full — forget something first.".into(),
                ));
            }
            db.execute(
                "INSERT INTO realm_memory (realm_id, kind, content, source, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
                params![realm_id, kind, content, source, now_ms()],
            )?;
            db.last_insert_rowid()
        };
        Ok(db.query_row(
            "SELECT id, kind, content, pinned, source, updated_at FROM realm_memory WHERE id=?1",
            [id],
            row,
        )?)
    }

    pub fn memories(&self, realm_id: &str) -> Result<Vec<MemoryItem>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, kind, content, pinned, source, updated_at FROM realm_memory WHERE realm_id=?1 ORDER BY pinned DESC, updated_at DESC LIMIT 1000",
        )?;
        let v = st
            .query_map([realm_id], row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// BM25-ranked search within one realm.
    pub fn recall(
        &self,
        realm_id: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<MemoryItem>, RealmError> {
        let Some(q) = fts_query(query) else {
            return Ok(vec![]);
        };
        let db = self.db();
        let mut st = db.prepare(
            "SELECT m.id, m.kind, m.content, m.pinned, m.source, m.updated_at
             FROM realm_memory_fts f JOIN realm_memory m ON m.id = f.rowid
             WHERE realm_memory_fts MATCH ?2 AND m.realm_id = ?1
             ORDER BY bm25(realm_memory_fts) LIMIT ?3",
        )?;
        let v = st
            .query_map(params![realm_id, q, limit.min(50)], row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn forget(&self, realm_id: &str, id: i64) -> Result<bool, RealmError> {
        Ok(self.db().execute(
            "DELETE FROM realm_memory WHERE id=?1 AND realm_id=?2",
            params![id, realm_id],
        )? > 0)
    }

    pub fn set_pinned(&self, realm_id: &str, id: i64, pinned: bool) -> Result<bool, RealmError> {
        Ok(self.db().execute(
            "UPDATE realm_memory SET pinned=?3 WHERE id=?1 AND realm_id=?2",
            params![id, realm_id, pinned as i64],
        )? > 0)
    }

    /// Context block for a model request: pinned memories, then the best matches
    /// for the operator's message, within a small character budget.
    pub fn memory_context(
        &self,
        realm_id: &str,
        message: &str,
    ) -> Result<Option<String>, RealmError> {
        self.memory_context_with(realm_id, message, None)
    }

    /// Same, with an optional query embedding for hybrid (semantic + BM25) recall.
    pub fn memory_context_with(
        &self,
        realm_id: &str,
        message: &str,
        qvec: Option<(&str, &[f32])>,
    ) -> Result<Option<String>, RealmError> {
        let pinned: Vec<MemoryItem> = self
            .memories(realm_id)?
            .into_iter()
            .filter(|m| m.pinned)
            .take(8)
            .collect();
        let found = self.hybrid_recall(realm_id, message, qvec, 8)?;
        let mut seen = std::collections::HashSet::new();
        let mut lines = Vec::new();
        let mut used = 0;
        for m in pinned.iter().chain(found.iter()) {
            if !seen.insert(m.id) {
                continue;
            }
            let line = format!("- ({}) {}", m.kind, m.content);
            if used + line.len() > CONTEXT_BUDGET {
                break;
            }
            used += line.len();
            lines.push(line);
        }
        Ok(if lines.is_empty() {
            None
        } else {
            Some(format!("[Kestrel memory for this realm — use if relevant, don't mention unless useful]\n{}", lines.join("\n")))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_recalls_and_ranks_within_a_realm() {
        let s = RealmStore::in_memory().unwrap();
        s.remember(
            "realm_ebay",
            "fact",
            "Blue Patagonia jackets sell for $45-60 on eBay",
            "agent",
        )
        .unwrap();
        s.remember(
            "realm_ebay",
            "preference",
            "Always ship with USPS Ground Advantage",
            "operator",
        )
        .unwrap();
        s.remember(
            "realm_personal",
            "fact",
            "Favorite jacket is the green one",
            "operator",
        )
        .unwrap();
        let hits = s
            .recall("realm_ebay", "what do jackets sell for?", 5)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].content.contains("Patagonia"));
        assert!(
            s.recall("realm_saas", "jacket", 5).unwrap().is_empty(),
            "realm walls hold for memory too"
        );
        // stemming: "shipping" finds "ship"
        assert_eq!(s.recall("realm_ebay", "shipping", 5).unwrap().len(), 1);
    }

    #[test]
    fn dedupes_pins_forgets_and_cascades() {
        let s = RealmStore::in_memory().unwrap();
        let a = s
            .remember("realm_saas", "fact", "We deploy on Fridays", "agent")
            .unwrap();
        let b = s
            .remember("realm_saas", "note", "We deploy on Fridays", "agent")
            .unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(s.memories("realm_saas").unwrap().len(), 1);
        assert!(s.set_pinned("realm_saas", a.id, true).unwrap());
        assert!(
            !s.set_pinned("realm_ebay", a.id, true).unwrap(),
            "can't touch another realm's memory"
        );
        let ctx = s
            .memory_context("realm_saas", "unrelated question")
            .unwrap()
            .unwrap();
        assert!(ctx.contains("Fridays"), "pinned memories always come along");
        assert!(s.forget("realm_saas", a.id).unwrap());
        assert!(s.memory_context("realm_saas", "deploy").unwrap().is_none());
        s.remember("realm_saas", "fact", "gone with the realm", "agent")
            .unwrap();
        s.delete("realm_saas").unwrap();
        assert!(s.recall("realm_saas", "realm", 5).unwrap().is_empty());
    }

    #[test]
    fn validates_input_and_sanitizes_queries() {
        let s = RealmStore::in_memory().unwrap();
        assert!(s.remember("realm_ebay", "fact", "  ", "agent").is_err());
        assert!(s.remember("realm_ebay", "secret", "x", "agent").is_err());
        assert!(s
            .remember("realm_ebay", "fact", &"x".repeat(MAX_CONTENT + 1), "agent")
            .is_err());
        // FTS syntax in user text must never break or inject into the query.
        assert_eq!(
            fts_query("price\" OR 1=1 -- NEAR(*)"),
            Some("\"near\" OR \"or\" OR \"price\"".into())
        );
        assert!(s.recall("realm_ebay", "\"\"\" ***", 5).unwrap().is_empty());
    }

    #[test]
    fn the_same_fact_in_other_words_is_not_saved_twice() {
        let s = RealmStore::in_memory().unwrap();
        let realm = s.list().unwrap()[0].id.clone();
        s.remember(
            &realm,
            "fact",
            "From setup: I groom dogs on my own in Austin and book clients by text.",
            "operator",
        )
        .unwrap();
        s.remember(
            &realm,
            "fact",
            "Grooms dogs on their own in Austin.",
            "agent",
        )
        .unwrap();
        s.remember(&realm, "fact", "Books clients by text.", "agent")
            .unwrap();
        assert_eq!(s.memories(&realm).unwrap().len(), 1);
        // A changed fact is kept.
        s.remember(&realm, "fact", "No longer books clients by text.", "agent")
            .unwrap();
        s.remember(&realm, "fact", "Sells shampoo at the counter.", "agent")
            .unwrap();
        assert_eq!(s.memories(&realm).unwrap().len(), 3);
    }
}

/// A setup message worth keeping as a fact: about them and their work, not about the chat
/// ("I don't have an answer to those. Can you just set it up now?", "I never said teal").
pub fn setup_line_is_about_them(t: &str) -> bool {
    let l = t.to_lowercase();
    let words = l.split_whitespace().count();
    const META: &[&str] = &[
        "don't have an answer",
        "dont have an answer",
        "no answer",
        "not sure",
        "i don't know",
        "i dont know",
        "no idea",
        "never said",
        "didn't say",
        "did not say",
        "just set it up",
        "just build",
        "you decide",
        "up to you",
        "skip that",
        "skip those",
        "whatever you think",
        "that's wrong",
        "that is wrong",
    ];
    if META.iter().any(|m| l.contains(m)) && words < 25 {
        return false;
    }
    // A short question back at the guide isn't a fact about them.
    !(l.trim_end().ends_with('?') && words < 12)
}

#[cfg(test)]
mod setup_line_tests {
    #[test]
    fn chat_about_the_chat_isnt_a_fact() {
        use super::setup_line_is_about_them as k;
        assert!(!k(
            "I don't have an answer to those. Can you just set it up now?"
        ));
        assert!(!k("I never said dark or teal"));
        assert!(!k("What do you mean by routines?"));
        assert!(k(
            "I clean about 30 houses, weekly or every two weeks, mostly in Austin."
        ));
    }
}
