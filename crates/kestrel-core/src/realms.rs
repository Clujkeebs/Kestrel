//! Hard-walled Context Realms, persisted in SQLite.
//!
//! Each realm owns its rules, model routing and conversation history. The
//! gateway only ever receives history read from *one* realm's rows, so
//! cross-realm leakage is impossible by construction, not by UI discipline.

use crate::gateway::{ChatMessage, Role, Usage};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RealmError {
    #[error("No realm with id '{0}'.")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    #[error("Realm database error: {0}")]
    Db(#[from] rusqlite::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Realm {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub system_rules: String,
    pub default_brain_model: String,
    pub default_hands_model: String,
    pub accent_color: String,
    /// ask_always | ask_risky | autopilot
    pub autonomy: String,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealmPatch {
    pub name: Option<String>,
    pub system_rules: Option<String>,
    pub accent_color: Option<String>,
    pub default_brain_model: Option<String>,
    pub default_hands_model: Option<String>,
    pub autonomy: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoredMessage {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub usage: Option<Usage>,
    pub at: i64,
    /// The steps this reply took ([{name, summary, status, output?}]), oldest first.
    #[serde(default)]
    pub tools: Vec<StoredTool>,
}

/// One step a reply took, as saved with it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoredTool {
    pub name: String,
    pub summary: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

/// Fields for appending an assistant reply.
pub struct Reply<'a> {
    pub content: &'a str,
    pub provider: &'a str,
    pub model: &'a str,
    pub status: &'a str,
    pub error: Option<&'a str>,
    pub usage: Option<Usage>,
}

/// Random lowercase hex (`bytes` × 2 chars) for ids: OS randomness, with a hashed fallback.
/// Text a model escaped for HTML ("Supplies &amp; Restock") back to what it says.
pub fn plain_text(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
}

pub fn random_hex(bytes: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    use std::io::Read;
    let mut buf = vec![0u8; bytes];
    let os = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf));
    if os.is_err() {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        for chunk in buf.chunks_mut(8) {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_i64(now_ms());
            h.write_u64(COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            let v = h.finish().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn slugify(name: &str) -> String {
    let mut s = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-').chars().take(40).collect::<String>();
    if s.is_empty() {
        "realm".into()
    } else {
        s
    }
}

fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|h| h.is_ascii_hexdigit())
}

const MIGRATIONS: &[&str] = &[
    // v1
    "CREATE TABLE realms (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        slug TEXT UNIQUE NOT NULL,
        system_rules TEXT NOT NULL,
        default_brain_model TEXT NOT NULL,
        default_hands_model TEXT NOT NULL,
        accent_color TEXT NOT NULL DEFAULT '#FF5500',
        sort INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
     );
     CREATE TABLE realm_messages (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        realm_id TEXT NOT NULL REFERENCES realms(id) ON DELETE CASCADE,
        role TEXT NOT NULL CHECK (role IN ('user','assistant')),
        content TEXT NOT NULL,
        provider TEXT,
        model_used TEXT,
        status TEXT NOT NULL DEFAULT 'done',
        error TEXT,
        input_tokens INTEGER,
        cached_tokens INTEGER,
        output_tokens INTEGER,
        created_at INTEGER NOT NULL
     );
     CREATE INDEX idx_messages_realm ON realm_messages(realm_id, id);
     CREATE TABLE token_telemetry (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        realm_id TEXT NOT NULL REFERENCES realms(id) ON DELETE CASCADE,
        provider TEXT NOT NULL,
        model TEXT NOT NULL,
        input_tokens INTEGER NOT NULL,
        cached_tokens INTEGER NOT NULL,
        output_tokens INTEGER NOT NULL,
        timestamp INTEGER NOT NULL
     );",
    // v2: per-realm autonomy dial for agent tools.
    "ALTER TABLE realms ADD COLUMN autonomy TEXT NOT NULL DEFAULT 'ask_risky';",
    // v3: long-term realm memory with full-text search.
    "CREATE TABLE realm_memory (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        realm_id TEXT NOT NULL REFERENCES realms(id) ON DELETE CASCADE,
        kind TEXT NOT NULL CHECK (kind IN ('fact','preference','note')),
        content TEXT NOT NULL,
        pinned INTEGER NOT NULL DEFAULT 0,
        source TEXT NOT NULL DEFAULT 'agent',
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
     );
     CREATE INDEX idx_memory_realm ON realm_memory(realm_id, pinned DESC, updated_at DESC);
     CREATE VIRTUAL TABLE realm_memory_fts USING fts5(content, content='realm_memory', content_rowid='id', tokenize='porter unicode61');
     CREATE TRIGGER realm_memory_ai AFTER INSERT ON realm_memory BEGIN
        INSERT INTO realm_memory_fts(rowid, content) VALUES (new.id, new.content);
     END;
     CREATE TRIGGER realm_memory_ad AFTER DELETE ON realm_memory BEGIN
        INSERT INTO realm_memory_fts(realm_memory_fts, rowid, content) VALUES ('delete', old.id, old.content);
     END;
     CREATE TRIGGER realm_memory_au AFTER UPDATE OF content ON realm_memory BEGIN
        INSERT INTO realm_memory_fts(realm_memory_fts, rowid, content) VALUES ('delete', old.id, old.content);
        INSERT INTO realm_memory_fts(rowid, content) VALUES (new.id, new.content);
     END;",
    // v4: Live Mutation Engine — generated desktop widgets + full snapshots for 1-click revert.
    "CREATE TABLE widgets (
        name TEXT PRIMARY KEY,
        source TEXT NOT NULL,
        prompt TEXT NOT NULL DEFAULT '',
        version INTEGER NOT NULL DEFAULT 1,
        updated_at INTEGER NOT NULL
     );
     CREATE TABLE mutation_snapshots (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        widget TEXT NOT NULL,
        before_source TEXT,
        after_source TEXT,
        prompt TEXT NOT NULL DEFAULT '',
        status TEXT NOT NULL DEFAULT 'applied' CHECK (status IN ('applied','reverted')),
        created_at INTEGER NOT NULL
     );",
    // v5: Ghost-Tab recipes (per realm).
    "CREATE TABLE ghost_tab_recipes (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        realm_id TEXT NOT NULL REFERENCES realms(id) ON DELETE CASCADE,
        name TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        site_domain TEXT NOT NULL,
        input_schema_json TEXT NOT NULL,
        steps_json TEXT NOT NULL,
        version INTEGER NOT NULL DEFAULT 1,
        updated_at INTEGER NOT NULL,
        UNIQUE (realm_id, name)
     );",
    // v6: encrypted sync — realm edit times, tombstones (so deletes propagate
    // instead of resurrecting) and per-device sync state.
    "ALTER TABLE realms ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;
     UPDATE realms SET updated_at = created_at;
     CREATE TRIGGER realms_touch AFTER UPDATE OF name, system_rules, default_brain_model, default_hands_model, accent_color, autonomy ON realms
       WHEN new.updated_at = old.updated_at BEGIN
       UPDATE realms SET updated_at = CAST(unixepoch('subsec') * 1000 AS INTEGER) WHERE id = new.id;
     END;
     CREATE TABLE sync_tombstones (
        kind TEXT NOT NULL,
        key TEXT NOT NULL,
        deleted_at INTEGER NOT NULL,
        PRIMARY KEY (kind, key)
     );
     CREATE TRIGGER tomb_realm AFTER DELETE ON realms BEGIN
       INSERT OR REPLACE INTO sync_tombstones VALUES ('realm', old.id, CAST(unixepoch('subsec') * 1000 AS INTEGER));
     END;
     CREATE TRIGGER tomb_message AFTER DELETE ON realm_messages BEGIN
       INSERT OR REPLACE INTO sync_tombstones VALUES ('message', old.realm_id || char(31) || old.role || char(31) || old.created_at, CAST(unixepoch('subsec') * 1000 AS INTEGER));
     END;
     CREATE TRIGGER tomb_memory AFTER DELETE ON realm_memory BEGIN
       INSERT OR REPLACE INTO sync_tombstones VALUES ('memory', old.realm_id || char(31) || old.content, CAST(unixepoch('subsec') * 1000 AS INTEGER));
     END;
     CREATE TRIGGER tomb_widget AFTER DELETE ON widgets BEGIN
       INSERT OR REPLACE INTO sync_tombstones VALUES ('widget', old.name, CAST(unixepoch('subsec') * 1000 AS INTEGER));
     END;
     CREATE TRIGGER tomb_recipe AFTER DELETE ON ghost_tab_recipes BEGIN
       INSERT OR REPLACE INTO sync_tombstones VALUES ('recipe', old.realm_id || char(31) || old.name, CAST(unixepoch('subsec') * 1000 AS INTEGER));
     END;
     CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    // v7: semantic memory (vectors beside FTS5) + install-wide settings.
    "CREATE TABLE memory_vectors (
        memory_id INTEGER PRIMARY KEY REFERENCES realm_memory(id) ON DELETE CASCADE,
        model TEXT NOT NULL,
        dim INTEGER NOT NULL,
        vec BLOB NOT NULL
     );
     CREATE TRIGGER memory_vectors_stale AFTER UPDATE OF content ON realm_memory BEGIN
       DELETE FROM memory_vectors WHERE memory_id = new.id;
     END;
     CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    // v8: App Forge — generated mini-apps (data, sandboxed) and their key/value storage.
    "CREATE TABLE forged_apps (
        name TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        blurb TEXT NOT NULL DEFAULT '',
        source TEXT NOT NULL,
        prompt TEXT NOT NULL DEFAULT '',
        version INTEGER NOT NULL DEFAULT 1,
        previous_source TEXT,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
     );
     CREATE TABLE forged_app_data (
        app TEXT NOT NULL,
        key TEXT NOT NULL,
        value TEXT NOT NULL,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (app, key)
     );",
    // v9: forged apps (and their data) sync like everything else — deletes leave tombstones.
    "CREATE TRIGGER tomb_app AFTER DELETE ON forged_apps BEGIN
       INSERT OR REPLACE INTO sync_tombstones VALUES ('app', old.name, CAST(unixepoch('subsec') * 1000 AS INTEGER));
     END;
     CREATE TRIGGER tomb_app_data AFTER DELETE ON forged_app_data BEGIN
       INSERT OR REPLACE INTO sync_tombstones VALUES ('appdata', old.app || char(31) || old.key, CAST(unixepoch('subsec') * 1000 AS INTEGER));
     END;",
    // v10: routines — scheduled recipes/prompts per realm, run on this computer or on Metal.
    "CREATE TABLE routines (
        id TEXT PRIMARY KEY,
        realm_id TEXT NOT NULL REFERENCES realms(id) ON DELETE CASCADE,
        name TEXT NOT NULL,
        kind TEXT NOT NULL CHECK (kind IN ('recipe','prompt')),
        target TEXT NOT NULL,
        inputs_json TEXT NOT NULL DEFAULT '{}',
        schedule TEXT NOT NULL,
        runner TEXT NOT NULL CHECK (runner IN ('desktop','metal')),
        enabled INTEGER NOT NULL DEFAULT 1,
        provider TEXT NOT NULL DEFAULT '',
        model TEXT NOT NULL DEFAULT '',
        last_run_at INTEGER,
        next_run_at INTEGER,
        last_status TEXT NOT NULL DEFAULT '',
        last_output TEXT NOT NULL DEFAULT '',
        updated_at INTEGER NOT NULL
     );
     CREATE TRIGGER tomb_routine AFTER DELETE ON routines BEGIN
       INSERT OR REPLACE INTO sync_tombstones VALUES ('routine', old.id, CAST(unixepoch('subsec') * 1000 AS INTEGER));
     END;",
    // v11: MCP servers (per install; secret env values live in the OS keychain, never here).
    "CREATE TABLE mcp_servers (name TEXT PRIMARY KEY, config_json TEXT NOT NULL, updated_at INTEGER NOT NULL);",
    // v12: full-text search over chat history (Spotlight), backfilled for existing rows.
    "CREATE VIRTUAL TABLE realm_messages_fts USING fts5(content, content='realm_messages', content_rowid='id', tokenize='porter unicode61');
     CREATE TRIGGER realm_messages_fts_ai AFTER INSERT ON realm_messages BEGIN
        INSERT INTO realm_messages_fts(rowid, content) VALUES (new.id, new.content);
     END;
     CREATE TRIGGER realm_messages_fts_ad AFTER DELETE ON realm_messages BEGIN
        INSERT INTO realm_messages_fts(realm_messages_fts, rowid, content) VALUES ('delete', old.id, old.content);
     END;
     CREATE TRIGGER realm_messages_fts_au AFTER UPDATE OF content ON realm_messages BEGIN
        INSERT INTO realm_messages_fts(realm_messages_fts, rowid, content) VALUES ('delete', old.id, old.content);
        INSERT INTO realm_messages_fts(rowid, content) VALUES (new.id, new.content);
     END;
     INSERT INTO realm_messages_fts(realm_messages_fts) VALUES ('rebuild');",
    // v13: hash-chained audit log of every agent action (append-only by convention, verifiable).
    "CREATE TABLE audit_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        realm_id TEXT NOT NULL,
        tool TEXT NOT NULL,
        summary TEXT NOT NULL,
        risk TEXT NOT NULL,
        outcome TEXT NOT NULL,
        detail TEXT NOT NULL DEFAULT '',
        prev_hash TEXT NOT NULL,
        hash TEXT NOT NULL
     );
     CREATE INDEX idx_audit_realm ON audit_log(realm_id, id);",
    // v14: monthly token budgets per realm (0 = none).
    "CREATE TABLE realm_budgets (
        realm_id TEXT PRIMARY KEY REFERENCES realms(id) ON DELETE CASCADE,
        monthly_tokens INTEGER NOT NULL DEFAULT 0
     );
     CREATE INDEX IF NOT EXISTS idx_telemetry_realm_time ON token_telemetry(realm_id, timestamp);",
    // v15: Docs live in the database, so they follow the account to every device.
    "CREATE TABLE docs (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        body TEXT NOT NULL,
        updated_at INTEGER NOT NULL
     );",
    // v16: the OS's look and layout as validated data, with history for undo.
    "CREATE TABLE appearance_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        json TEXT NOT NULL,
        note TEXT NOT NULL,
        created_at INTEGER NOT NULL
     );",
    // v17: rule cards (operator-approved limits) and the ledger their windows count.
    "CREATE TABLE rule_cards (
        id TEXT PRIMARY KEY,
        json TEXT NOT NULL,
        status TEXT NOT NULL,
        created_at INTEGER NOT NULL
     );
     CREATE TABLE rules_ledger (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        realm_id TEXT NOT NULL,
        actions TEXT NOT NULL,
        fields TEXT NOT NULL,
        at INTEGER NOT NULL
     );
     CREATE INDEX idx_rules_ledger ON rules_ledger(realm_id, at);",
    // v18: agent teams (specialists with a role, tool groups and an optional model).
    "CREATE TABLE team_agents (
        id TEXT PRIMARY KEY,
        json TEXT NOT NULL,
        created_at INTEGER NOT NULL
     );",
    // v19: the to-do list (Today screen + agent tools), across every realm.
    "CREATE TABLE tasks (
        id TEXT PRIMARY KEY,
        realm_id TEXT NOT NULL REFERENCES realms(id) ON DELETE CASCADE,
        title TEXT NOT NULL,
        notes TEXT NOT NULL DEFAULT '',
        due TEXT NOT NULL DEFAULT '',
        source TEXT NOT NULL DEFAULT 'you',
        created_at INTEGER NOT NULL,
        done_at INTEGER
     );
     CREATE INDEX idx_tasks_open ON tasks(done_at, due);",
    // v20: routine triggers — what happened (an email, a web call) waits here for the run.
    "CREATE TABLE routine_events (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        routine_id TEXT NOT NULL REFERENCES routines(id) ON DELETE CASCADE,
        payload TEXT NOT NULL,
        at INTEGER NOT NULL
     );
     CREATE INDEX idx_routine_events ON routine_events(routine_id, id);",
    // v21: conversations brought in from elsewhere (a Claude data export), searchable.
    "CREATE TABLE past_chats (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        source TEXT NOT NULL,
        ext_id TEXT NOT NULL UNIQUE,
        title TEXT NOT NULL,
        started_at INTEGER NOT NULL,
        body TEXT NOT NULL
     );
     CREATE VIRTUAL TABLE past_chats_fts USING fts5(title, body, content='past_chats', content_rowid='id', tokenize='porter unicode61');
     CREATE TRIGGER past_chats_ai AFTER INSERT ON past_chats BEGIN
        INSERT INTO past_chats_fts(rowid, title, body) VALUES (new.id, new.title, new.body);
     END;
     CREATE TRIGGER past_chats_ad AFTER DELETE ON past_chats BEGIN
        INSERT INTO past_chats_fts(past_chats_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
     END;
     CREATE TRIGGER past_chats_au AFTER UPDATE ON past_chats BEGIN
        INSERT INTO past_chats_fts(past_chats_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
        INSERT INTO past_chats_fts(rowid, title, body) VALUES (new.id, new.title, new.body);
     END;",
    // v22: what Kestrel did on its own (the initiative engine), newest first on Today.
    "CREATE TABLE initiative_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        realm_id TEXT NOT NULL,
        status TEXT NOT NULL,
        done_json TEXT NOT NULL,
        needs_json TEXT NOT NULL,
        report TEXT NOT NULL
     );",
    // v23: the steps a reply took (tool cards), kept with it, so a reload shows them and the
    // next turn knows what was already done.
    "ALTER TABLE realm_messages ADD COLUMN tools_json TEXT NOT NULL DEFAULT '';",
    // v24: "Run now" remembers the scheduled run it jumped ahead of, so a test run never
    // moves the schedule ("every other Friday" stayed on its Friday).
    "ALTER TABLE routines ADD COLUMN resume_at INTEGER;",
    // v25: what each widget shows on screen, as the device rendered it (words only), so an
    // agent reads its real output instead of claiming a fix it never saw.
    "CREATE TABLE widget_text (
        name TEXT PRIMARY KEY,
        text TEXT NOT NULL,
        at INTEGER NOT NULL
     );",
];

type RealmSeed = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// A real install starts with one empty realm. Nothing is preset: you name it, add more and
/// write each one's rules yourself.
const BLANK: &[RealmSeed] = &[("realm_home", "Home", "", "auto", "auto", "#FF5500")];

/// Demo realms, used only as test fixtures (`RealmStore::in_memory`).
const DEFAULTS: &[RealmSeed] = &[
    (
        "realm_ebay",
        "eBay Resell",
        "You are a professional e-commerce inventory specialist. Price from sold comps, never asking prices. Flag anything with margin under 30%.",
        "claude-sonnet-5-5",
        "claude-haiku-5-5",
        "#FF5500",
    ),
    (
        "realm_saas",
        "SaaS Dev",
        "You are a senior engineer on a Tauri + React + Rust codebase. Prefer small diffs, typed boundaries and tests that prove behaviour.",
        "claude-opus-5-5",
        "claude-haiku-5-5",
        "#7FE7FF",
    ),
    (
        "realm_personal",
        "Personal",
        "Be brief and warm. Never share anything from this realm with other realms.",
        "claude-sonnet-5-5",
        "local:ollama",
        "#E9E4D8",
    ),
];

pub struct RealmStore {
    conn: Mutex<Connection>,
}

impl RealmStore {
    pub fn open(path: &Path) -> Result<Self, RealmError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| RealmError::Invalid(format!("can't create data dir: {e}")))?;
        }
        Self::init(Connection::open(path)?, BLANK)
    }

    /// Test fixture: an in-memory store with the demo realms.
    pub fn in_memory() -> Result<Self, RealmError> {
        Self::init(Connection::open_in_memory()?, DEFAULTS)
    }

    fn init(conn: Connection, seeds: &[RealmSeed]) -> Result<Self, RealmError> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM realms", [], |r| r.get(0))?;
        if count == 0 {
            for (i, (id, name, rules, brain, hands, color)) in seeds.iter().enumerate() {
                conn.execute(
                    "INSERT INTO realms (id,name,slug,system_rules,default_brain_model,default_hands_model,accent_color,sort,created_at)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![id, name, slugify(name), rules, brain, hands, color, i as i64, now_ms()],
                )?;
            }
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub(crate) fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Realm> {
        Ok(Realm {
            id: r.get(0)?,
            name: r.get(1)?,
            slug: r.get(2)?,
            system_rules: r.get(3)?,
            default_brain_model: r.get(4)?,
            default_hands_model: r.get(5)?,
            accent_color: r.get(6)?,
            autonomy: r.get(7)?,
        })
    }

    pub fn list(&self) -> Result<Vec<Realm>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id,name,slug,system_rules,default_brain_model,default_hands_model,accent_color,autonomy FROM realms ORDER BY sort, created_at",
        )?;
        let rows = st
            .query_map([], Self::row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get(&self, id: &str) -> Result<Realm, RealmError> {
        self.db()
            .query_row(
                "SELECT id,name,slug,system_rules,default_brain_model,default_hands_model,accent_color,autonomy FROM realms WHERE id=?1",
                [id],
                Self::row,
            )
            .optional()?
            .ok_or_else(|| RealmError::NotFound(id.into()))
    }

    pub fn create(&self, name: &str, rules: &str, accent: &str) -> Result<Realm, RealmError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(RealmError::Invalid(
                "Give the realm a name (up to 40 characters).".into(),
            ));
        }
        if !valid_color(accent) {
            return Err(RealmError::Invalid(
                "Accent must be a #RRGGBB color.".into(),
            ));
        }
        let db = self.db();
        let base = slugify(name);
        let mut slug = base.clone();
        let mut n = 2;
        while db
            .query_row("SELECT 1 FROM realms WHERE slug=?1", [&slug], |_| Ok(()))
            .optional()?
            .is_some()
        {
            slug = format!("{base}-{n}");
            n += 1;
        }
        let id = format!("realm_{}_{:x}", slug.replace('-', "_"), now_ms());
        let sort: i64 = db.query_row("SELECT COALESCE(MAX(sort),0)+1 FROM realms", [], |r| {
            r.get(0)
        })?;
        db.execute(
            "INSERT INTO realms (id,name,slug,system_rules,default_brain_model,default_hands_model,accent_color,sort,created_at)
             VALUES (?1,?2,?3,?4,'auto','auto',?5,?6,?7)",
            params![id, name, slug, rules.trim(), accent, sort, now_ms()],
        )?;
        drop(db);
        self.get(&id)
    }

    pub fn update(&self, id: &str, p: RealmPatch) -> Result<Realm, RealmError> {
        let mut r = self.get(id)?;
        if let Some(n) = p.name {
            let n = n.trim().to_string();
            if n.is_empty() || n.chars().count() > 40 {
                return Err(RealmError::Invalid(
                    "Give the realm a name (up to 40 characters).".into(),
                ));
            }
            r.name = n;
        }
        if let Some(rules) = p.system_rules {
            if rules.len() > 20_000 {
                return Err(RealmError::Invalid(
                    "Rules are limited to 20,000 characters.".into(),
                ));
            }
            r.system_rules = rules;
        }
        if let Some(c) = p.accent_color {
            if !valid_color(&c) {
                return Err(RealmError::Invalid(
                    "Accent must be a #RRGGBB color.".into(),
                ));
            }
            r.accent_color = c;
        }
        if let Some(m) = p.default_brain_model {
            r.default_brain_model = m;
        }
        if let Some(m) = p.default_hands_model {
            r.default_hands_model = m;
        }
        if let Some(a) = p.autonomy {
            if crate::risk::Autonomy::parse(&a).is_none() {
                return Err(RealmError::Invalid(
                    "Autonomy must be ask_always, ask_risky or autopilot.".into(),
                ));
            }
            r.autonomy = a;
        }
        self.db().execute(
            "UPDATE realms SET name=?2, system_rules=?3, accent_color=?4, default_brain_model=?5, default_hands_model=?6, autonomy=?7 WHERE id=?1",
            params![r.id, r.name, r.system_rules, r.accent_color, r.default_brain_model, r.default_hands_model, r.autonomy],
        )?;
        Ok(r)
    }

    /// Deletes a realm and (via cascade) everything it owns. The last realm can't be deleted.
    pub fn delete(&self, id: &str) -> Result<(), RealmError> {
        let db = self.db();
        let count: i64 = db.query_row("SELECT COUNT(*) FROM realms", [], |r| r.get(0))?;
        if count <= 1 {
            return Err(RealmError::Invalid(
                "Kestrel needs at least one realm.".into(),
            ));
        }
        if db.execute("DELETE FROM realms WHERE id=?1", [id])? == 0 {
            return Err(RealmError::NotFound(id.into()));
        }
        Ok(())
    }

    /// When they last sent a chat message (any space), in ms; 0 if never.
    pub fn last_user_message_ms(&self) -> i64 {
        self.db()
            .query_row(
                "SELECT COALESCE(MAX(created_at),0) FROM realm_messages WHERE role='user'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    pub fn append_user(&self, realm_id: &str, content: &str) -> Result<i64, RealmError> {
        self.get(realm_id)?;
        let db = self.db();
        // Sent again after it failed ("Kilo's free models are busy", review 139: seven copies
        // of the same message and seven busy notes): the failed try goes, so the chat holds the
        // message once.
        let last: Vec<(i64, String, String, Option<String>)> = {
            let mut st = db.prepare(
                "SELECT id, role, content, status FROM realm_messages WHERE realm_id=?1 ORDER BY id DESC LIMIT 2",
            )?;
            let v = st
                .query_map(params![realm_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            v
        };
        if let [(reply, ra, _, Some(st)), (asked, ua, said, _)] = last.as_slice() {
            if ra == "assistant" && st == "error" && ua == "user" && said.trim() == content.trim() {
                db.execute(
                    "DELETE FROM realm_messages WHERE id IN (?1, ?2)",
                    params![reply, asked],
                )?;
            }
        }
        db.execute(
            "INSERT INTO realm_messages (realm_id, role, content, created_at) VALUES (?1,'user',?2,?3)",
            params![realm_id, content, now_ms()],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn append_reply(&self, realm_id: &str, r: Reply<'_>) -> Result<i64, RealmError> {
        // A model sometimes copies the history note ("[Done in this reply: …]") into its
        // answer; it's Kestrel's bookkeeping, not part of what they read.
        let clean = without_done_note(r.content);
        let r = Reply {
            content: &clean,
            ..r
        };
        let db = self.db();
        let u = r.usage;
        db.execute(
            "INSERT INTO realm_messages (realm_id, role, content, provider, model_used, status, error, input_tokens, cached_tokens, output_tokens, created_at)
             VALUES (?1,'assistant',?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                realm_id,
                r.content,
                r.provider,
                r.model,
                r.status,
                r.error,
                u.map(|u| u.input_tokens as i64),
                u.map(|u| u.cached_tokens as i64),
                u.map(|u| u.output_tokens as i64),
                now_ms()
            ],
        )?;
        let id = db.last_insert_rowid();
        if let Some(u) = u {
            db.execute(
                "INSERT INTO token_telemetry (realm_id, provider, model, input_tokens, cached_tokens, output_tokens, timestamp) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![realm_id, r.provider, r.model, u.input_tokens as i64, u.cached_tokens as i64, u.output_tokens as i64, now_ms()],
            )?;
        }
        Ok(id)
    }

    /// Token use for one model, outside a stored reply (Auto: a reply that used several).
    pub fn record_usage(
        &self,
        realm_id: &str,
        provider: &str,
        model: &str,
        u: crate::gateway::Usage,
    ) -> Result<(), RealmError> {
        self.db().execute(
            "INSERT INTO token_telemetry (realm_id, provider, model, input_tokens, cached_tokens, output_tokens, timestamp) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![realm_id, provider, model, u.input_tokens as i64, u.cached_tokens as i64, u.output_tokens as i64, now_ms()],
        )?;
        Ok(())
    }

    /// The newest `limit` messages of one realm, oldest first.
    /// A chat whose last reply stopped at the step limit ("Paused after 30 tool steps"): a
    /// setup that built a few apps and then paused isn't finished (review 143: after a reload
    /// the setup guide and its "Keep going" were gone).
    pub fn build_paused(&self) -> Result<bool, RealmError> {
        for realm in self.list()? {
            if let Some(last) = self
                .messages(&realm.id, 1)?
                .into_iter()
                .last()
                .filter(|m| m.role == "assistant")
            {
                // Cut off by a busy model mid-build is just as unfinished (review 145).
                if (last.content.contains("Paused after") && last.content.contains("tool steps"))
                    || last.content.contains("reply was cut off")
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub fn messages(&self, realm_id: &str, limit: u32) -> Result<Vec<StoredMessage>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, role, content, provider, model_used, status, error, input_tokens, cached_tokens, output_tokens, created_at, tools_json
             FROM realm_messages WHERE realm_id=?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let mut rows = st
            .query_map(params![realm_id, limit.min(1000)], |r| {
                let input: Option<i64> = r.get(7)?;
                let cached: Option<i64> = r.get(8)?;
                let output: Option<i64> = r.get(9)?;
                Ok(StoredMessage {
                    id: r.get(0)?,
                    role: r.get(1)?,
                    content: r.get(2)?,
                    provider: r.get(3)?,
                    model: r.get(4)?,
                    status: r.get(5)?,
                    error: r.get(6)?,
                    usage: input.map(|i| Usage {
                        input_tokens: i as u64,
                        cached_tokens: cached.unwrap_or(0) as u64,
                        output_tokens: output.unwrap_or(0) as u64,
                    }),
                    at: r.get(10)?,
                    tools: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.reverse();
        Ok(rows)
    }

    /// Keep the steps a reply took with it (the tool cards).
    pub fn set_reply_tools(&self, message_id: i64, tools: &[StoredTool]) -> Result<(), RealmError> {
        if tools.is_empty() {
            return Ok(());
        }
        let json = serde_json::to_string(tools).unwrap_or_default();
        self.db().execute(
            "UPDATE realm_messages SET tools_json=?2 WHERE id=?1",
            params![message_id, json],
        )?;
        Ok(())
    }

    /// Conversation history for a model request: this realm only, successful turns only.
    pub fn history(&self, realm_id: &str, limit: u32) -> Result<Vec<ChatMessage>, RealmError> {
        Ok(self
            .messages(realm_id, limit)?
            .into_iter()
            .filter(|m| {
                !m.content.trim().is_empty()
                    && (m.role == "user" || m.status == "done" || m.status == "stopped")
            })
            .map(|m| ChatMessage {
                role: if m.role == "user" {
                    Role::User
                } else {
                    Role::Assistant
                },
                // What the reply actually did, from the tool results, so the next turn never
                // thinks it built nothing (and builds it again).
                content: {
                    let done: Vec<&str> = m
                        .tools
                        .iter()
                        .filter(|t| t.status == "done" && t.name != "switch_model")
                        .map(|t| t.summary.as_str())
                        .collect();
                    if done.is_empty() {
                        m.content
                    } else {
                        format!("{}\n\n[Done in this reply: {}]", m.content, done.join("; "))
                    }
                },
            })
            .collect())
    }

    pub fn clear_messages(&self, realm_id: &str) -> Result<(), RealmError> {
        self.db()
            .execute("DELETE FROM realm_messages WHERE realm_id=?1", [realm_id])?;
        Ok(())
    }
}

/// `text` without "[Done in this reply: …]" lines, and without a paragraph it already said
/// word for word (a model that writes its summary again after a last step).
pub fn without_done_note(text: &str) -> String {
    let cleaned = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("[Done in this reply:"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut seen: Vec<String> = Vec::new();
    let mut asked: Vec<String> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for para in cleaned.split("\n\n") {
        let key: String = para
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        if key.len() >= 40 && seen.contains(&key) {
            continue;
        }
        seen.push(key);
        // A question asked again later in the same reply (often after a tool call) is asked once.
        let lines: Vec<String> = para
            .lines()
            .filter_map(|line| {
                let kept: Vec<&str> = sentences(line)
                    .into_iter()
                    .filter(|s| {
                        if !s.trim_end().ends_with('?') {
                            return true;
                        }
                        let q: String = s
                            .chars()
                            .filter(|c| c.is_alphanumeric() || *c == ' ')
                            .collect::<String>()
                            .to_lowercase()
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        if q.len() < 15 {
                            return true;
                        }
                        if asked.contains(&q) {
                            return false;
                        }
                        asked.push(q);
                        true
                    })
                    .collect();
                if kept.is_empty() && !line.trim().is_empty() {
                    None
                } else {
                    Some(kept.join(" "))
                }
            })
            .collect();
        let para = lines.join("\n");
        if !para.trim().is_empty() {
            out.push(para);
        }
    }
    out.join("\n\n").trim_end().to_string()
}

/// A line cut into sentences after `.`, `!` or `?` followed by a space, keeping the marks.
fn sentences(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = line.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if matches!(b, b'.' | b'!' | b'?') && bytes.get(i + 1) == Some(&b' ') {
            out.push(line[start..=i].trim_start());
            start = i + 1;
        }
    }
    let rest = line[start..].trim_start();
    if !rest.is_empty() || out.is_empty() {
        out.push(if out.is_empty() { line } else { rest });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_asked_twice_in_one_reply_shows_once() {
        let text = "What do you sell, and where?\n\nI made your Inventory app.\n\nWhat do you sell, and where? Tell me and I'll add it.";
        let out = without_done_note(text);
        assert_eq!(out.matches("What do you sell").count(), 1, "{out}");
        assert!(out.contains("Tell me and I'll add it."), "{out}");
        assert_eq!(without_done_note("Ready?\n\nReady?"), "Ready?\n\nReady?");
        assert_eq!(without_done_note("- one\n- two"), "- one\n- two");
    }

    #[test]
    fn seeds_defaults_and_migrates_idempotently() {
        let dir = std::env::temp_dir().join(format!("kestrel-realms-{}", now_ms()));
        let path = dir.join("realms.db");
        let a = RealmStore::open(&path).unwrap();
        let first = a.list().unwrap();
        assert_eq!(
            first.len(),
            1,
            "a new install has one blank realm, nothing preset"
        );
        assert_eq!(first[0].name, "Home");
        assert!(first[0].system_rules.is_empty());
        a.create("Trading Lab", "paper only", "#CCFF00").unwrap();
        drop(a);
        let b = RealmStore::open(&path).unwrap();
        let names: Vec<_> = b.list().unwrap().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["Home", "Trading Lab"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_reply_remembers_what_it_did() {
        let s = RealmStore::in_memory().unwrap();
        let realm = s.list().unwrap()[0].id.clone();
        s.append_user(&realm, "build my invoices app").unwrap();
        let id = s
            .append_reply(
                &realm,
                Reply {
                    content: "Built it.",
                    provider: "kilo",
                    model: "m",
                    status: "done",
                    error: None,
                    usage: None,
                },
            )
            .unwrap();
        let step = |name: &str, summary: &str, status: &str| StoredTool {
            name: name.into(),
            summary: summary.into(),
            status: status.into(),
            output: None,
        };
        s.set_reply_tools(
            id,
            &[
                step("create_app", "Build the app Invoices", "done"),
                step("write_file", "Write a file", "error"),
            ],
        )
        .unwrap();
        let m = s.messages(&realm, 10).unwrap();
        assert_eq!(
            m[1].tools.len(),
            2,
            "the chat shows the steps after a reload"
        );
        let h = s.history(&realm, 10).unwrap();
        assert!(
            h[1].content
                .ends_with("[Done in this reply: Build the app Invoices]"),
            "{}",
            h[1].content
        );
    }

    #[test]
    fn a_build_that_stopped_partway_is_not_finished() {
        let s = RealmStore::in_memory().unwrap();
        let realm = s.list().unwrap()[0].id.clone();
        let reply = |s: &RealmStore, t: &str| {
            s.append_reply(
                &realm,
                Reply {
                    content: t,
                    provider: "kilo",
                    model: "m",
                    status: "done",
                    error: None,
                    usage: None,
                },
            )
            .unwrap();
        };
        assert!(!s.build_paused().unwrap());
        s.append_user(&realm, "build my setup").unwrap();
        reply(
            &s,
            "Built Orders.\n\n_Paused after 30 tool steps. Say \"continue\" to keep going._",
        );
        assert!(s.build_paused().unwrap());
        s.append_user(&realm, "continue").unwrap();
        reply(&s, "Built the rest.");
        assert!(!s.build_paused().unwrap());
        s.append_user(&realm, "build the routines").unwrap();
        reply(&s, "Built Walks.\n\n_The model's reply was cut off (busy). Only the steps listed above happened: anything else this reply mentions was not saved, so send that part again._");
        assert!(s.build_paused().unwrap());
    }

    #[test]
    fn history_is_hard_walled_per_realm() {
        let s = RealmStore::in_memory().unwrap();
        s.append_user("realm_ebay", "price this jacket").unwrap();
        s.append_reply(
            "realm_ebay",
            Reply {
                content: "$45",
                provider: "anthropic",
                model: "m",
                status: "done",
                error: None,
                usage: None,
            },
        )
        .unwrap();
        s.append_user("realm_personal", "secret diary").unwrap();
        let ebay = s.history("realm_ebay", 40).unwrap();
        assert_eq!(ebay.len(), 2);
        assert!(ebay.iter().all(|m| !m.content.contains("diary")));
        assert_eq!(s.history("realm_saas", 40).unwrap().len(), 0);
    }

    #[test]
    fn a_message_sent_again_after_it_failed_is_kept_once() {
        let s = RealmStore::in_memory().unwrap();
        let busy = |s: &RealmStore| {
            s.append_reply(
                "realm_saas",
                Reply {
                    content: "",
                    provider: "kilo",
                    model: "m",
                    status: "error",
                    error: Some("Kilo's free models are busy"),
                    usage: None,
                },
            )
            .unwrap();
        };
        s.append_user("realm_saas", "Hana paid $105").unwrap();
        busy(&s);
        s.append_user("realm_saas", "Hana paid $105").unwrap();
        busy(&s);
        s.append_user("realm_saas", "Hana paid $105").unwrap();
        let all = s.messages("realm_saas", 50).unwrap();
        assert_eq!(
            all.len(),
            1,
            "{:?}",
            all.iter().map(|m| &m.content).collect::<Vec<_>>()
        );
        // A different message after a failure keeps both.
        busy(&s);
        s.append_user("realm_saas", "Who owes me?").unwrap();
        assert_eq!(s.messages("realm_saas", 50).unwrap().len(), 3);
    }

    #[test]
    fn failed_replies_are_kept_for_display_but_not_sent_to_models() {
        let s = RealmStore::in_memory().unwrap();
        s.append_user("realm_saas", "hi").unwrap();
        s.append_reply(
            "realm_saas",
            Reply {
                content: "",
                provider: "openai",
                model: "m",
                status: "error",
                error: Some("401"),
                usage: None,
            },
        )
        .unwrap();
        assert_eq!(s.messages("realm_saas", 10).unwrap().len(), 2);
        assert_eq!(s.history("realm_saas", 10).unwrap().len(), 1);
    }

    #[test]
    fn deleting_a_realm_cascades_and_last_realm_is_protected() {
        let s = RealmStore::in_memory().unwrap();
        s.append_user("realm_ebay", "x").unwrap();
        s.delete("realm_ebay").unwrap();
        assert!(s.get("realm_ebay").is_err());
        assert!(s.append_user("realm_ebay", "y").is_err());
        s.delete("realm_saas").unwrap();
        assert!(s.delete("realm_personal").is_err());
    }

    #[test]
    fn validation_and_unique_slugs() {
        let s = RealmStore::in_memory().unwrap();
        assert!(s.create("", "", "#FF5500").is_err());
        assert!(s.create("x", "", "red").is_err());
        let a = s.create("Side Hustle!", "", "#FF5500").unwrap();
        let b = s.create("side hustle", "", "#FF5500").unwrap();
        assert_eq!(a.slug, "side-hustle");
        assert_eq!(b.slug, "side-hustle-2");
        let u = s
            .update(
                &a.id,
                RealmPatch {
                    system_rules: Some("new".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(u.system_rules, "new");
        assert!(s
            .update(
                &a.id,
                RealmPatch {
                    accent_color: Some("#12".into()),
                    ..Default::default()
                }
            )
            .is_err());
    }

    #[test]
    fn telemetry_rows_written_with_usage() {
        let s = RealmStore::in_memory().unwrap();
        let usage = Usage {
            input_tokens: 10,
            cached_tokens: 900,
            output_tokens: 5,
        };
        s.append_reply(
            "realm_ebay",
            Reply {
                content: "ok",
                provider: "anthropic",
                model: "claude-opus-5-5",
                status: "done",
                error: None,
                usage: Some(usage),
            },
        )
        .unwrap();
        let n: i64 = s
            .db()
            .query_row("SELECT COUNT(*) FROM token_telemetry", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(s.messages("realm_ebay", 5).unwrap()[0].usage, Some(usage));
    }

    #[test]
    fn autonomy_dial_persists_and_validates() {
        let s = RealmStore::in_memory().unwrap();
        assert_eq!(s.get("realm_ebay").unwrap().autonomy, "ask_risky");
        let patch = RealmPatch {
            autonomy: Some("autopilot".into()),
            ..Default::default()
        };
        assert_eq!(s.update("realm_ebay", patch).unwrap().autonomy, "autopilot");
        let bad = RealmPatch {
            autonomy: Some("yolo".into()),
            ..Default::default()
        };
        assert!(s.update("realm_ebay", bad).is_err());
    }

    #[test]
    fn a_summary_said_twice_is_kept_once() {
        let t = "Done. Price updated to $1,849 based on recent sold prices.\n\nDraft saved.\n\nDone. Price updated to $1,849 based on recent sold prices.";
        assert_eq!(
            without_done_note(t),
            "Done. Price updated to $1,849 based on recent sold prices.\n\nDraft saved."
        );
        assert_eq!(without_done_note("Ok.\n\nOk."), "Ok.\n\nOk.");
    }
}
