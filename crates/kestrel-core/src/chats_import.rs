//! Bring your Claude history in. claude.ai → Settings → Privacy → Export data emails a
//! `.zip` holding `conversations.json` (every chat), `projects.json` (projects and their
//! files) and, on newer exports, `memories.json`. Kestrel reads it here, in Rust, and keeps:
//!
//! - every conversation and project as a searchable past chat (`past_chats`, FTS5), which
//!   `recall`, Spotlight and the Claude connector's `search_chats` all reach;
//! - what Claude had remembered about you as Kestrel memories (source `claude`).
//!
//! Importing the same export again updates in place (keyed by Claude's ids). Nothing leaves
//! the account; the file is only read.

use crate::memory::fts_query;
use crate::realms::{RealmError, RealmStore};
use rusqlite::params;
use serde::Serialize;
use serde_json::Value;
use std::io::Read;

/// Largest export accepted (the upload limit is lower; this guards unzipped sizes).
const MAX_JSON: u64 = 400 * 1024 * 1024;
/// Per conversation, what is kept for search.
const MAX_BODY: usize = 200 * 1024;
const MAX_MEMORIES: usize = 300;

#[derive(Debug, Default, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub conversations: usize,
    pub messages: usize,
    pub projects: usize,
    pub memories: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastChatHit {
    pub title: String,
    pub started_at: i64,
    pub snippet: String,
}

/// The JSON files in an export: a `.zip`, or a bare `conversations.json`.
fn files_in(bytes: &[u8]) -> Result<Vec<(String, Value)>, RealmError> {
    let bad = |m: &str| RealmError::Invalid(m.to_string());
    if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .map_err(|_| bad("That zip can't be opened. Use the file Claude emailed you."))?;
        let mut out = Vec::new();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|_| bad("That zip is damaged."))?;
            let name = f
                .name()
                .map_err(|_| bad("That zip is damaged."))?
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_string();
            if !matches!(
                name.as_str(),
                "conversations.json" | "projects.json" | "memories.json"
            ) {
                continue;
            }
            if f.size() > MAX_JSON {
                return Err(bad("That export is too large to bring in at once."));
            }
            let mut s = String::new();
            f.by_ref()
                .take(MAX_JSON)
                .read_to_string(&mut s)
                .map_err(|_| bad("That zip is damaged."))?;
            let v = serde_json::from_str(&s)
                .map_err(|_| bad(&format!("{name} in that zip isn't valid JSON.")))?;
            out.push((name, v));
        }
        if !out.iter().any(|(n, _)| n == "conversations.json") {
            return Err(bad(
                "No conversations.json in that zip. Use the export from claude.ai → Settings → Privacy → Export data.",
            ));
        }
        Ok(out)
    } else {
        let v: Value = serde_json::from_slice(bytes).map_err(|_| {
            bad("Pick the .zip Claude emailed you (or the conversations.json inside it).")
        })?;
        Ok(vec![("conversations.json".into(), v)])
    }
}

fn ms(v: Option<&Value>) -> i64 {
    v.and_then(Value::as_str)
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The words of one message: `text`, else its text content blocks.
fn message_text(m: &Value) -> String {
    let t = str_of(m, "text").trim();
    if !t.is_empty() {
        return t.to_string();
    }
    m.get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn clip(mut s: String, max: usize) -> String {
    if s.len() > max {
        let mut cut = max;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push_str("\n…");
    }
    s
}

/// Everything Claude remembered: every long-enough string under a key with "memory" in it,
/// split into lines.
fn memory_lines(v: &Value, under_memory: bool, out: &mut Vec<String>) {
    match v {
        Value::String(s) if under_memory => {
            for line in s.lines() {
                let l = line
                    .trim()
                    .trim_start_matches(['-', '*', '•', '#'])
                    .trim()
                    .to_string();
                if l.chars().count() >= 12 && l.chars().count() <= 1000 && !out.contains(&l) {
                    out.push(l);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| memory_lines(x, under_memory, out)),
        Value::Object(o) => {
            for (k, x) in o {
                memory_lines(x, under_memory || k.to_lowercase().contains("memor"), out);
            }
        }
        _ => {}
    }
}

impl RealmStore {
    /// Read a Claude data export. `memory_realm` gets what Claude remembered.
    pub fn import_claude_export(
        &self,
        bytes: &[u8],
        memory_realm: &str,
    ) -> Result<ImportSummary, RealmError> {
        let files = files_in(bytes)?;
        let mut sum = ImportSummary::default();
        let mut rows: Vec<(String, String, String, i64, String)> = Vec::new();
        for (name, v) in &files {
            let items = v.as_array().cloned().unwrap_or_default();
            match name.as_str() {
                "conversations.json" => {
                    for c in &items {
                        let msgs = c
                            .get("chat_messages")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let mut body = String::new();
                        let mut n = 0;
                        for m in &msgs {
                            let text = message_text(m);
                            if text.trim().is_empty() {
                                continue;
                            }
                            let who = if str_of(m, "sender") == "human" {
                                "You"
                            } else {
                                "Claude"
                            };
                            body.push_str(&format!("{who}: {}\n\n", text.trim()));
                            n += 1;
                        }
                        if n == 0 {
                            continue;
                        }
                        let id = str_of(c, "uuid");
                        let title = match str_of(c, "name").trim() {
                            "" => "Untitled chat",
                            t => t,
                        };
                        rows.push((
                            "claude".into(),
                            format!("claude:{id}"),
                            title.chars().take(200).collect(),
                            ms(c.get("created_at")),
                            clip(body, MAX_BODY),
                        ));
                        sum.conversations += 1;
                        sum.messages += n;
                    }
                }
                "projects.json" => {
                    for p in &items {
                        let mut body = String::new();
                        for k in ["description", "prompt_template"] {
                            let t = str_of(p, k).trim();
                            if !t.is_empty() {
                                body.push_str(t);
                                body.push_str("\n\n");
                            }
                        }
                        for d in p
                            .get("docs")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default()
                        {
                            body.push_str(&format!(
                                "File {}:\n{}\n\n",
                                str_of(&d, "filename"),
                                str_of(&d, "content")
                            ));
                        }
                        if body.trim().is_empty() {
                            continue;
                        }
                        rows.push((
                            "claude-project".into(),
                            format!("claude-project:{}", str_of(p, "uuid")),
                            format!("Project: {}", str_of(p, "name"))
                                .chars()
                                .take(200)
                                .collect(),
                            ms(p.get("created_at")),
                            clip(body, MAX_BODY),
                        ));
                        sum.projects += 1;
                    }
                }
                _ => {}
            }
        }
        {
            let mut db = self.db();
            let tx = db.transaction()?;
            for (source, ext, title, at, body) in &rows {
                tx.execute(
                    "INSERT INTO past_chats (source, ext_id, title, started_at, body) VALUES (?1,?2,?3,?4,?5)
                     ON CONFLICT(ext_id) DO UPDATE SET title=excluded.title, started_at=excluded.started_at, body=excluded.body",
                    params![source, ext, title, at, body],
                )?;
            }
            tx.commit()?;
        }
        if let Some((_, v)) = files.iter().find(|(n, _)| n == "memories.json") {
            let mut lines = Vec::new();
            memory_lines(v, false, &mut lines);
            for l in lines.into_iter().take(MAX_MEMORIES) {
                if self.remember(memory_realm, "fact", &l, "claude").is_ok() {
                    sum.memories += 1;
                }
            }
        }
        Ok(sum)
    }

    /// [`Self::import_claude_export`] for an upload (base64), into the first space's memory.
    pub fn import_claude_export_base64(&self, b64: &str) -> Result<ImportSummary, RealmError> {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|_| RealmError::Invalid("That upload was damaged — try again.".into()))?;
        let realm = self
            .list()?
            .into_iter()
            .next()
            .ok_or_else(|| RealmError::Invalid("No space yet.".into()))?;
        self.import_claude_export(&bytes, &realm.id)
    }

    pub fn past_chat_count(&self) -> Result<i64, RealmError> {
        Ok(self
            .db()
            .query_row("SELECT COUNT(*) FROM past_chats", [], |r| r.get(0))?)
    }

    /// Full-text search of brought-in conversations, best match first.
    pub fn search_past_chats(
        &self,
        query: &str,
        limit: u32,
    ) -> Result<Vec<PastChatHit>, RealmError> {
        let Some(q) = fts_query(query) else {
            return Ok(vec![]);
        };
        let db = self.db();
        let mut st = db.prepare(
            "SELECT c.title, c.started_at, snippet(past_chats_fts, 1, '', '', '…', 24)
             FROM past_chats_fts f JOIN past_chats c ON c.id = f.rowid
             WHERE past_chats_fts MATCH ?1 ORDER BY bm25(past_chats_fts, 4.0, 1.0) LIMIT ?2",
        )?;
        let v = st
            .query_map(params![q, limit.min(20)], |r| {
                Ok(PastChatHit {
                    title: r.get(0)?,
                    started_at: r.get(1)?,
                    snippet: r.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }
}

/// One line per hit, for tools.
pub fn describe(hits: &[PastChatHit]) -> String {
    hits.iter()
        .map(|h| {
            let when = chrono::DateTime::from_timestamp_millis(h.started_at)
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            format!(
                "- {when} “{}” (past Claude chat): {}",
                h.title,
                h.snippet.replace('\n', " ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const CONVOS: &str = r#"[
      {"uuid":"c1","name":"Hoodie launch plan","created_at":"2026-03-02T10:00:00Z","chat_messages":[
        {"sender":"human","text":"I'm launching a hoodie brand called Northline in May"},
        {"sender":"assistant","text":"","content":[{"type":"text","text":"Start with 3 colorways and a waitlist."}]}
      ]},
      {"uuid":"c2","name":"","created_at":"2026-04-01T10:00:00Z","chat_messages":[]}
    ]"#;

    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            for (n, c) in files {
                z.start_file(*n, o).unwrap();
                z.write_all(c.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn a_claude_export_becomes_searchable_chats_and_memories() {
        let s = RealmStore::in_memory().unwrap();
        let realm = s.list().unwrap()[0].id.clone();
        let z = zip_of(&[
            ("data-2026/conversations.json", CONVOS),
            (
                "data-2026/projects.json",
                r#"[{"uuid":"p1","name":"Northline","description":"Streetwear brand","docs":[{"filename":"brand.md","content":"Colors: bone, forest, black"}]}]"#,
            ),
            (
                "data-2026/memories.json",
                r#"[{"conversations_memory":"- Sam runs Northline, a hoodie brand\n- Prefers short answers","project_memories":{}}]"#,
            ),
            ("data-2026/users.json", "[]"),
        ]);
        let sum = s.import_claude_export(&z, &realm).unwrap();
        assert_eq!(
            sum,
            ImportSummary {
                conversations: 1,
                messages: 2,
                projects: 1,
                memories: 2
            }
        );
        let hits = s.search_past_chats("colorways waitlist", 5).unwrap();
        assert_eq!(hits[0].title, "Hoodie launch plan");
        assert!(describe(&hits).contains("2026-03-02"));
        assert_eq!(
            s.search_past_chats("forest", 5).unwrap()[0].title,
            "Project: Northline"
        );
        assert!(s
            .recall(&realm, "hoodie brand", 5)
            .unwrap()
            .iter()
            .any(|m| m.content.contains("Northline") && m.source == "claude"));
        // Again: updated in place, not doubled.
        s.import_claude_export(&z, &realm).unwrap();
        assert_eq!(s.past_chat_count().unwrap(), 2);
        // A bare conversations.json works too; junk doesn't.
        s.import_claude_export(CONVOS.as_bytes(), &realm).unwrap();
        assert!(s.import_claude_export(b"hello", &realm).is_err());
        assert!(s
            .import_claude_export(&zip_of(&[("x.txt", "hi")]), &realm)
            .is_err());
    }
}
