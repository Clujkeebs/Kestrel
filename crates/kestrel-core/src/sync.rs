//! Sprint 5 — encrypted sync through any folder you already sync
//! (iCloud Drive, Dropbox, Syncthing, a USB stick…).
//!
//! Every device writes ONE file, `<device-id>.kestrel-sync`: an `age`
//! (scrypt passphrase) encrypted snapshot of its realm database. "Sync now"
//! decrypts the other devices' files, merges them deterministically, then
//! rewrites its own. No server, no account, nothing readable without the
//! passphrase, and the format is standard: `age -d` opens it without Kestrel.
//!
//! Merge rules (deterministic, order-independent):
//! - realms, memory, widgets, recipes: last writer wins on `updated_at`;
//! - messages: append-only union, deduplicated by (realm, role, time);
//! - deletes travel as tombstones; an edit made after a delete wins over it;
//! - everything from a snapshot is re-validated (widget validator, recipe
//!   steps) as if it were untrusted — authenticated encryption is the first
//!   wall, not the only one.

use crate::ghost::{validate_steps, Step};
use crate::mutator::{validate_name, validate_source};
use crate::realms::{now_ms, RealmError, RealmStore};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::Path;

pub const FORMAT: &str = "kestrel-sync/1";
pub const EXT: &str = "kestrel-sync";
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const SEP: char = '\u{1f}';

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SRealm {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub system_rules: String,
    pub default_brain_model: String,
    pub default_hands_model: String,
    pub accent_color: String,
    pub autonomy: String,
    pub sort: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SMessage {
    pub realm_id: String,
    pub role: String,
    pub content: String,
    pub provider: Option<String>,
    pub model_used: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub input_tokens: Option<i64>,
    pub cached_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SMemory {
    pub realm_id: String,
    pub kind: String,
    pub content: String,
    pub pinned: bool,
    pub source: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SWidget {
    pub name: String,
    pub source: String,
    pub prompt: String,
    pub version: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SRecipe {
    pub realm_id: String,
    pub name: String,
    pub description: String,
    pub site_domain: String,
    pub input_schema_json: String,
    pub steps_json: String,
    pub version: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SApp {
    pub name: String,
    pub title: String,
    pub blurb: String,
    pub source: String,
    pub prompt: String,
    pub version: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SAppData {
    pub app: String,
    pub key: String,
    pub value: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tomb {
    pub kind: String,
    pub key: String,
    pub deleted_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub format: String,
    pub device_id: String,
    pub device_name: String,
    pub exported_at: i64,
    pub realms: Vec<SRealm>,
    pub messages: Vec<SMessage>,
    pub memory: Vec<SMemory>,
    pub widgets: Vec<SWidget>,
    pub recipes: Vec<SRecipe>,
    pub tombstones: Vec<Tomb>,
    #[serde(default)]
    pub apps: Vec<SApp>,
    #[serde(default)]
    pub app_data: Vec<SAppData>,
    #[serde(default)]
    pub routines: Vec<crate::routines::Routine>,
}

/// What a merge changed locally.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MergeReport {
    pub realms: usize,
    pub messages: usize,
    pub memory: usize,
    pub widgets: usize,
    pub recipes: usize,
    #[serde(default)]
    pub apps: usize,
    #[serde(default)]
    pub routines: usize,
    pub deleted: usize,
    pub rejected: Vec<String>,
}

impl MergeReport {
    fn add(&mut self, o: MergeReport) {
        self.realms += o.realms;
        self.messages += o.messages;
        self.memory += o.memory;
        self.widgets += o.widgets;
        self.recipes += o.recipes;
        self.apps += o.apps;
        self.routines += o.routines;
        self.deleted += o.deleted;
        self.rejected.extend(o.rejected);
    }
    pub fn changed(&self) -> bool {
        self.realms
            + self.messages
            + self.memory
            + self.widgets
            + self.recipes
            + self.apps
            + self.deleted
            > 0
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Peer {
    pub device_id: String,
    pub device_name: String,
    pub exported_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncOutcome {
    pub merged: MergeReport,
    pub peers: Vec<Peer>,
    /// Files that couldn't be used (wrong passphrase, corrupt, too large).
    pub problems: Vec<String>,
    pub wrote: String,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub device_id: String,
    pub device_name: String,
    pub folder: Option<String>,
    pub last_sync_at: Option<i64>,
    pub peers: Vec<Peer>,
}

pub fn encrypt(plain: &[u8], passphrase: &str) -> Result<Vec<u8>, RealmError> {
    let recipient =
        age::scrypt::Recipient::new(age::secrecy::SecretString::from(passphrase.to_owned()));
    let enc = age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
        .map_err(|e| RealmError::Invalid(format!("encryption failed: {e}")))?;
    let mut out = Vec::with_capacity(plain.len() + 256);
    let mut w = enc
        .wrap_output(&mut out)
        .map_err(|e| RealmError::Invalid(format!("encryption failed: {e}")))?;
    w.write_all(plain)
        .and_then(|_| w.finish().map(|_| ()))
        .map_err(|e| RealmError::Invalid(format!("encryption failed: {e}")))?;
    Ok(out)
}

pub fn decrypt(cipher: &[u8], passphrase: &str) -> Result<Vec<u8>, RealmError> {
    let bad = || {
        RealmError::Invalid(
            "Couldn't decrypt — the passphrase doesn't match, or the file is damaged.".into(),
        )
    };
    let dec = age::Decryptor::new(cipher).map_err(|_| bad())?;
    let identity =
        age::scrypt::Identity::new(age::secrecy::SecretString::from(passphrase.to_owned()));
    let mut r = dec
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|_| bad())?;
    let mut out = Vec::new();
    r.read_to_end(&mut out).map_err(|_| bad())?;
    Ok(out)
}

fn tomb_at(tx: &Transaction<'_>, kind: &str, key: &str) -> rusqlite::Result<Option<i64>> {
    tx.query_row(
        "SELECT deleted_at FROM sync_tombstones WHERE kind=?1 AND key=?2",
        params![kind, key],
        |r| r.get(0),
    )
    .optional()
}

fn set_tomb(tx: &Transaction<'_>, kind: &str, key: &str, at: i64) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO sync_tombstones (kind,key,deleted_at) VALUES (?1,?2,?3)
         ON CONFLICT(kind,key) DO UPDATE SET deleted_at=MAX(deleted_at, excluded.deleted_at)",
        params![kind, key, at],
    )?;
    Ok(())
}

fn clear_tomb(tx: &Transaction<'_>, kind: &str, key: &str) -> rusqlite::Result<()> {
    tx.execute(
        "DELETE FROM sync_tombstones WHERE kind=?1 AND key=?2",
        params![kind, key],
    )?;
    Ok(())
}

fn realm_exists(tx: &Transaction<'_>, id: &str) -> rusqlite::Result<bool> {
    Ok(tx
        .query_row("SELECT 1 FROM realms WHERE id=?1", [id], |_| Ok(()))
        .optional()?
        .is_some())
}

fn split2(key: &str) -> Option<(&str, &str)> {
    key.split_once(SEP)
}

impl RealmStore {
    fn state(&self, key: &str) -> Result<Option<String>, RealmError> {
        Ok(self
            .db()
            .query_row("SELECT value FROM sync_state WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    fn set_state(&self, key: &str, value: &str) -> Result<(), RealmError> {
        self.db().execute(
            "INSERT INTO sync_state (key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Stable random id for this device, created on first use.
    pub fn device_id(&self) -> Result<String, RealmError> {
        if let Some(id) = self.state("device_id")? {
            return Ok(id);
        }
        let mut bytes = [0u8; 8];
        let seed = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
        if seed.is_err() {
            bytes = (now_ms() as u64 ^ ((std::process::id() as u64) << 32)).to_le_bytes();
        }
        let id = format!(
            "dev_{}",
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        );
        self.set_state("device_id", &id)?;
        Ok(id)
    }

    pub fn sync_folder(&self) -> Result<Option<String>, RealmError> {
        self.state("folder")
    }

    pub fn set_sync_folder(&self, folder: Option<&str>) -> Result<(), RealmError> {
        match folder {
            Some(f) => self.set_state("folder", f),
            None => {
                self.db()
                    .execute("DELETE FROM sync_state WHERE key='folder'", [])?;
                Ok(())
            }
        }
    }

    pub fn sync_status(&self) -> Result<SyncStatus, RealmError> {
        let peers = self
            .state("peers")?
            .and_then(|p| serde_json::from_str::<Vec<(String, String, i64)>>(&p).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|(device_id, device_name, exported_at)| Peer {
                device_id,
                device_name,
                exported_at,
            })
            .collect();
        Ok(SyncStatus {
            device_id: self.device_id()?,
            device_name: device_name(),
            folder: self.sync_folder()?,
            last_sync_at: self.state("last_sync_at")?.and_then(|v| v.parse().ok()),
            peers,
        })
    }

    /// Everything this device knows, ready to encrypt.
    pub fn snapshot(&self) -> Result<Snapshot, RealmError> {
        let device_id = self.device_id()?;
        let routines = self.routines(None)?; // before taking the connection lock below
        let db = self.db();
        let realms = db
            .prepare("SELECT id,name,slug,system_rules,default_brain_model,default_hands_model,accent_color,autonomy,sort,created_at,updated_at FROM realms ORDER BY sort")?
            .query_map([], |r| {
                Ok(SRealm {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    slug: r.get(2)?,
                    system_rules: r.get(3)?,
                    default_brain_model: r.get(4)?,
                    default_hands_model: r.get(5)?,
                    accent_color: r.get(6)?,
                    autonomy: r.get(7)?,
                    sort: r.get(8)?,
                    created_at: r.get(9)?,
                    updated_at: r.get(10)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let messages = db
            .prepare("SELECT realm_id,role,content,provider,model_used,status,error,input_tokens,cached_tokens,output_tokens,created_at FROM realm_messages ORDER BY id")?
            .query_map([], |r| {
                Ok(SMessage {
                    realm_id: r.get(0)?,
                    role: r.get(1)?,
                    content: r.get(2)?,
                    provider: r.get(3)?,
                    model_used: r.get(4)?,
                    status: r.get(5)?,
                    error: r.get(6)?,
                    input_tokens: r.get(7)?,
                    cached_tokens: r.get(8)?,
                    output_tokens: r.get(9)?,
                    created_at: r.get(10)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let memory = db
            .prepare("SELECT realm_id,kind,content,pinned,source,created_at,updated_at FROM realm_memory ORDER BY id")?
            .query_map([], |r| {
                Ok(SMemory {
                    realm_id: r.get(0)?,
                    kind: r.get(1)?,
                    content: r.get(2)?,
                    pinned: r.get(3)?,
                    source: r.get(4)?,
                    created_at: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let widgets = db
            .prepare("SELECT name,source,prompt,version,updated_at FROM widgets ORDER BY name")?
            .query_map([], |r| {
                Ok(SWidget {
                    name: r.get(0)?,
                    source: r.get(1)?,
                    prompt: r.get(2)?,
                    version: r.get(3)?,
                    updated_at: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let recipes = db
            .prepare("SELECT realm_id,name,description,site_domain,input_schema_json,steps_json,version,updated_at FROM ghost_tab_recipes ORDER BY id")?
            .query_map([], |r| {
                Ok(SRecipe {
                    realm_id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    site_domain: r.get(3)?,
                    input_schema_json: r.get(4)?,
                    steps_json: r.get(5)?,
                    version: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let apps = db
            .prepare("SELECT name,title,blurb,source,prompt,version,created_at,updated_at FROM forged_apps ORDER BY name")?
            .query_map([], |r| {
                Ok(SApp {
                    name: r.get(0)?,
                    title: r.get(1)?,
                    blurb: r.get(2)?,
                    source: r.get(3)?,
                    prompt: r.get(4)?,
                    version: r.get(5)?,
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let app_data = db
            .prepare("SELECT app,key,value,updated_at FROM forged_app_data ORDER BY app, key")?
            .query_map([], |r| {
                Ok(SAppData {
                    app: r.get(0)?,
                    key: r.get(1)?,
                    value: r.get(2)?,
                    updated_at: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let tombstones = db
            .prepare("SELECT kind,key,deleted_at FROM sync_tombstones")?
            .query_map([], |r| {
                Ok(Tomb {
                    kind: r.get(0)?,
                    key: r.get(1)?,
                    deleted_at: r.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Snapshot {
            format: FORMAT.into(),
            device_id,
            device_name: device_name(),
            exported_at: now_ms(),
            realms,
            messages,
            memory,
            widgets,
            recipes,
            tombstones,
            apps,
            app_data,
            routines,
        })
    }

    /// Merge another device's snapshot into this database (one transaction).
    pub fn merge_snapshot(&self, s: &Snapshot) -> Result<MergeReport, RealmError> {
        if s.format != FORMAT {
            return Err(RealmError::Invalid(format!(
                "Unsupported sync format {}.",
                s.format
            )));
        }
        let mut rep = MergeReport::default();
        let mut db = self.db();
        let tx = db.transaction()?;
        let from = format!(
            "synced from {}",
            s.device_name.chars().take(60).collect::<String>()
        );

        // 1. Deletes.
        for t in &s.tombstones {
            let gone = match t.kind.as_str() {
                "realm" => tx.execute("DELETE FROM realms WHERE id=?1 AND updated_at<=?2", params![t.key, t.deleted_at])?,
                "message" => match t.key.splitn(3, SEP).collect::<Vec<_>>()[..] {
                    [realm, role, at] => tx.execute(
                        "DELETE FROM realm_messages WHERE realm_id=?1 AND role=?2 AND created_at=?3",
                        params![realm, role, at.parse::<i64>().unwrap_or(-1)],
                    )?,
                    _ => 0,
                },
                "memory" => match split2(&t.key) {
                    Some((realm, content)) => tx.execute(
                        "DELETE FROM realm_memory WHERE realm_id=?1 AND content=?2 AND updated_at<=?3",
                        params![realm, content, t.deleted_at],
                    )?,
                    None => 0,
                },
                "widget" => {
                    let before: Option<String> = tx
                        .query_row("SELECT source FROM widgets WHERE name=?1 AND updated_at<=?2", params![t.key, t.deleted_at], |r| r.get(0))
                        .optional()?;
                    match before {
                        Some(src) => {
                            tx.execute("DELETE FROM widgets WHERE name=?1", [&t.key])?;
                            tx.execute(
                                "INSERT INTO mutation_snapshots (widget,before_source,after_source,prompt,created_at) VALUES (?1,?2,NULL,?3,?4)",
                                params![t.key, src, from, now_ms()],
                            )?;
                            1
                        }
                        None => 0,
                    }
                }
                "app" => {
                    let n = tx.execute("DELETE FROM forged_apps WHERE name=?1 AND updated_at<=?2", params![t.key, t.deleted_at])?;
                    if n > 0 {
                        tx.execute("DELETE FROM forged_app_data WHERE app=?1", [&t.key])?;
                    }
                    n
                }
                "appdata" => match split2(&t.key) {
                    Some((app, key)) => tx.execute(
                        "DELETE FROM forged_app_data WHERE app=?1 AND key=?2 AND updated_at<=?3",
                        params![app, key, t.deleted_at],
                    )?,
                    None => 0,
                },
                "routine" => tx.execute("DELETE FROM routines WHERE id=?1 AND updated_at<=?2", params![t.key, t.deleted_at])?,
                "recipe" => match split2(&t.key) {
                    Some((realm, name)) => tx.execute(
                        "DELETE FROM ghost_tab_recipes WHERE realm_id=?1 AND name=?2 AND updated_at<=?3",
                        params![realm, name, t.deleted_at],
                    )?,
                    None => 0,
                },
                _ => continue,
            };
            rep.deleted += gone.min(1);
            set_tomb(&tx, &t.kind, &t.key, t.deleted_at)?;
        }

        // 2. Realms (last writer wins).
        for r in &s.realms {
            if r.id.is_empty()
                || r.name.trim().is_empty()
                || !matches!(
                    r.autonomy.as_str(),
                    "ask_always" | "ask_risky" | "autopilot"
                )
            {
                rep.rejected.push(format!("realm {}", r.name));
                continue;
            }
            if tomb_at(&tx, "realm", &r.id)?.is_some_and(|d| d >= r.updated_at) {
                continue;
            }
            let local: Option<i64> = tx
                .query_row("SELECT updated_at FROM realms WHERE id=?1", [&r.id], |x| {
                    x.get(0)
                })
                .optional()?;
            let slug_taken = |tx: &Transaction<'_>, slug: &str| -> rusqlite::Result<bool> {
                Ok(tx
                    .query_row(
                        "SELECT 1 FROM realms WHERE slug=?1 AND id<>?2",
                        params![slug, r.id],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some())
            };
            let mut slug = r.slug.clone();
            let mut n = 2;
            while slug_taken(&tx, &slug)? {
                slug = format!("{}-{n}", r.slug);
                n += 1;
            }
            let accent = if r.accent_color.len() == 7 && r.accent_color.starts_with('#') {
                r.accent_color.as_str()
            } else {
                "#FF5500"
            };
            match local {
                Some(at) if at >= r.updated_at => {}
                Some(_) => {
                    tx.execute(
                        "UPDATE realms SET name=?2, slug=?3, system_rules=?4, default_brain_model=?5, default_hands_model=?6, accent_color=?7, autonomy=?8, updated_at=?9 WHERE id=?1",
                        params![r.id, r.name, slug, r.system_rules, r.default_brain_model, r.default_hands_model, accent, r.autonomy, r.updated_at],
                    )?;
                    rep.realms += 1;
                }
                None => {
                    tx.execute(
                        "INSERT INTO realms (id,name,slug,system_rules,default_brain_model,default_hands_model,accent_color,autonomy,sort,created_at,updated_at)
                         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                        params![r.id, r.name, slug, r.system_rules, r.default_brain_model, r.default_hands_model, accent, r.autonomy, r.sort, r.created_at, r.updated_at],
                    )?;
                    clear_tomb(&tx, "realm", &r.id)?;
                    rep.realms += 1;
                }
            }
        }

        // 3. Messages (append-only union).
        for m in &s.messages {
            if !matches!(m.role.as_str(), "user" | "assistant") || !realm_exists(&tx, &m.realm_id)?
            {
                continue;
            }
            let key = format!("{}{SEP}{}{SEP}{}", m.realm_id, m.role, m.created_at);
            if tomb_at(&tx, "message", &key)?.is_some() {
                continue;
            }
            let exists = tx
                .query_row(
                    "SELECT 1 FROM realm_messages WHERE realm_id=?1 AND role=?2 AND created_at=?3",
                    params![m.realm_id, m.role, m.created_at],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if !exists {
                tx.execute(
                    "INSERT INTO realm_messages (realm_id,role,content,provider,model_used,status,error,input_tokens,cached_tokens,output_tokens,created_at)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                    params![m.realm_id, m.role, m.content, m.provider, m.model_used, m.status, m.error, m.input_tokens, m.cached_tokens, m.output_tokens, m.created_at],
                )?;
                rep.messages += 1;
            }
        }

        // 4. Memory (LWW per (realm, content)).
        for m in &s.memory {
            if !matches!(m.kind.as_str(), "fact" | "preference" | "note")
                || !realm_exists(&tx, &m.realm_id)?
            {
                continue;
            }
            let key = format!("{}{SEP}{}", m.realm_id, m.content);
            let local: Option<i64> = tx
                .query_row(
                    "SELECT updated_at FROM realm_memory WHERE realm_id=?1 AND content=?2",
                    params![m.realm_id, m.content],
                    |r| r.get(0),
                )
                .optional()?;
            match local {
                Some(at) if at >= m.updated_at => {}
                Some(_) => {
                    tx.execute(
                        "UPDATE realm_memory SET kind=?3, pinned=?4, updated_at=?5 WHERE realm_id=?1 AND content=?2",
                        params![m.realm_id, m.content, m.kind, m.pinned, m.updated_at],
                    )?;
                    rep.memory += 1;
                }
                None => {
                    if tomb_at(&tx, "memory", &key)?.is_some_and(|d| d >= m.updated_at) {
                        continue;
                    }
                    tx.execute(
                        "INSERT INTO realm_memory (realm_id,kind,content,pinned,source,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                        params![m.realm_id, m.kind, m.content, m.pinned, m.source, m.created_at, m.updated_at],
                    )?;
                    clear_tomb(&tx, "memory", &key)?;
                    rep.memory += 1;
                }
            }
        }

        // 5. Widgets (re-validated; every change is a revertible mutation).
        for w in &s.widgets {
            if let Err(e) = validate_name(&w.name).and_then(|_| validate_source(&w.source)) {
                rep.rejected.push(format!("widget {}: {e}", w.name));
                continue;
            }
            let local: Option<(i64, String)> = tx
                .query_row(
                    "SELECT updated_at, source FROM widgets WHERE name=?1",
                    [&w.name],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let before = match local {
                Some((at, _)) if at >= w.updated_at => continue,
                Some((_, src)) if src == w.source => {
                    tx.execute(
                        "UPDATE widgets SET updated_at=?2 WHERE name=?1",
                        params![w.name, w.updated_at],
                    )?;
                    continue;
                }
                Some((_, src)) => Some(src),
                None => {
                    if tomb_at(&tx, "widget", &w.name)?.is_some_and(|d| d >= w.updated_at) {
                        continue;
                    }
                    None
                }
            };
            tx.execute(
                "INSERT INTO widgets (name,source,prompt,version,updated_at) VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT(name) DO UPDATE SET source=excluded.source, prompt=excluded.prompt, version=excluded.version, updated_at=excluded.updated_at",
                params![w.name, w.source, w.prompt, w.version, w.updated_at],
            )?;
            tx.execute(
                "INSERT INTO mutation_snapshots (widget,before_source,after_source,prompt,created_at) VALUES (?1,?2,?3,?4,?5)",
                params![w.name, before, w.source, from, now_ms()],
            )?;
            clear_tomb(&tx, "widget", &w.name)?;
            rep.widgets += 1;
        }

        // 6. Ghost-Tab recipes (re-validated).
        for r in &s.recipes {
            if !realm_exists(&tx, &r.realm_id)? {
                continue;
            }
            let steps: Result<Vec<Step>, _> = serde_json::from_str(&r.steps_json);
            let domain = match steps
                .as_ref()
                .map_err(|e| e.to_string())
                .and_then(|st| validate_steps(st).map_err(|e| e.to_string()))
            {
                Ok(d) => d,
                Err(e) => {
                    rep.rejected.push(format!("recipe {}: {e}", r.name));
                    continue;
                }
            };
            let key = format!("{}{SEP}{}", r.realm_id, r.name);
            let local: Option<i64> = tx
                .query_row(
                    "SELECT updated_at FROM ghost_tab_recipes WHERE realm_id=?1 AND name=?2",
                    params![r.realm_id, r.name],
                    |x| x.get(0),
                )
                .optional()?;
            match local {
                Some(at) if at >= r.updated_at => continue,
                None if tomb_at(&tx, "recipe", &key)?.is_some_and(|d| d >= r.updated_at) => {
                    continue
                }
                _ => {}
            }
            tx.execute(
                "INSERT INTO ghost_tab_recipes (realm_id,name,description,site_domain,input_schema_json,steps_json,version,updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
                 ON CONFLICT(realm_id,name) DO UPDATE SET description=excluded.description, site_domain=excluded.site_domain,
                   input_schema_json=excluded.input_schema_json, steps_json=excluded.steps_json, version=excluded.version, updated_at=excluded.updated_at",
                params![r.realm_id, r.name, r.description, domain, r.input_schema_json, r.steps_json, r.version, r.updated_at],
            )?;
            clear_tomb(&tx, "recipe", &key)?;
            rep.recipes += 1;
        }
        // 7. Forged apps (re-validated) and their data (LWW per key).
        for a in &s.apps {
            if let Err(e) = validate_name(&a.name).and_then(|_| validate_source(&a.source)) {
                rep.rejected.push(format!("app {}: {e}", a.name));
                continue;
            }
            if a.title.trim().is_empty() || a.title.chars().count() > 40 {
                rep.rejected.push(format!("app {}: invalid title", a.name));
                continue;
            }
            let local: Option<(i64, String)> = tx
                .query_row(
                    "SELECT updated_at, source FROM forged_apps WHERE name=?1",
                    [&a.name],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            match &local {
                Some((at, _)) if *at >= a.updated_at => continue,
                None if tomb_at(&tx, "app", &a.name)?.is_some_and(|d| d >= a.updated_at) => {
                    continue
                }
                _ => {}
            }
            tx.execute(
                "INSERT INTO forged_apps (name,title,blurb,source,prompt,version,previous_source,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(name) DO UPDATE SET title=excluded.title, blurb=excluded.blurb,
                   previous_source = CASE WHEN forged_apps.source = excluded.source THEN forged_apps.previous_source ELSE forged_apps.source END,
                   source=excluded.source, prompt=excluded.prompt, version=excluded.version, updated_at=excluded.updated_at",
                params![a.name, a.title, a.blurb, a.source, a.prompt, a.version, Option::<String>::None, a.created_at, a.updated_at],
            )?;
            clear_tomb(&tx, "app", &a.name)?;
            rep.apps += 1;
        }
        for d in &s.app_data {
            let exists = tx
                .query_row("SELECT 1 FROM forged_apps WHERE name=?1", [&d.app], |_| {
                    Ok(())
                })
                .optional()?
                .is_some();
            if !exists
                || d.value.len() > crate::forge::MAX_VALUE
                || serde_json::from_str::<serde_json::Value>(&d.value).is_err()
            {
                continue;
            }
            let key = format!("{}{SEP}{}", d.app, d.key);
            let local: Option<i64> = tx
                .query_row(
                    "SELECT updated_at FROM forged_app_data WHERE app=?1 AND key=?2",
                    params![d.app, d.key],
                    |r| r.get(0),
                )
                .optional()?;
            match local {
                Some(at) if at >= d.updated_at => continue,
                None if tomb_at(&tx, "appdata", &key)?.is_some_and(|t| t >= d.updated_at) => {
                    continue
                }
                _ => {}
            }
            tx.execute(
                "INSERT INTO forged_app_data (app,key,value,updated_at) VALUES (?1,?2,?3,?4)
                 ON CONFLICT(app,key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
                params![d.app, d.key, d.value, d.updated_at],
            )?;
            clear_tomb(&tx, "appdata", &key)?;
        }
        // 8. Routines (LWW; re-validated). Run results travel with them.
        for r in &s.routines {
            let valid = realm_exists(&tx, &r.realm_id)?
                && matches!(r.kind.as_str(), "recipe" | "prompt")
                && matches!(r.runner.as_str(), "desktop" | "metal")
                && crate::routines::parse_schedule(&r.schedule).is_ok()
                && (r.kind == "recipe" || crate::gateway::valid_model(&r.model))
                && r.target.chars().count() <= 4000;
            if !valid {
                rep.rejected.push(format!("routine {}", r.name));
                continue;
            }
            let local: Option<i64> = tx
                .query_row(
                    "SELECT updated_at FROM routines WHERE id=?1",
                    [&r.id],
                    |x| x.get(0),
                )
                .optional()?;
            match local {
                Some(at) if at >= r.updated_at => continue,
                None if tomb_at(&tx, "routine", &r.id)?.is_some_and(|d| d >= r.updated_at) => {
                    continue
                }
                _ => {}
            }
            tx.execute(
                "INSERT INTO routines (id, realm_id, name, kind, target, inputs_json, schedule, runner, enabled, provider, model, last_run_at, next_run_at, last_status, last_output, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
                 ON CONFLICT(id) DO UPDATE SET name=excluded.name, kind=excluded.kind, target=excluded.target, inputs_json=excluded.inputs_json,
                   schedule=excluded.schedule, runner=excluded.runner, enabled=excluded.enabled, provider=excluded.provider, model=excluded.model,
                   last_run_at=excluded.last_run_at, next_run_at=excluded.next_run_at, last_status=excluded.last_status,
                   last_output=excluded.last_output, updated_at=excluded.updated_at",
                params![
                    r.id,
                    r.realm_id,
                    r.name.chars().take(60).collect::<String>(),
                    r.kind,
                    r.target,
                    serde_json::to_string(&r.inputs).unwrap_or_else(|_| "{}".into()),
                    r.schedule,
                    r.runner,
                    r.enabled,
                    r.provider,
                    r.model,
                    r.last_run_at,
                    r.next_run_at,
                    r.last_status,
                    r.last_output.chars().take(8000).collect::<String>(),
                    r.updated_at
                ],
            )?;
            clear_tomb(&tx, "routine", &r.id)?;
            rep.routines += 1;
        }
        tx.commit()?;
        Ok(rep)
    }

    /// One full sync round through `folder`: merge every other device's file,
    /// then (re)write this device's own encrypted snapshot.
    pub fn sync_folder_now(
        &self,
        folder: &Path,
        passphrase: &str,
    ) -> Result<SyncOutcome, RealmError> {
        if !folder.is_dir() {
            return Err(RealmError::Invalid(format!(
                "{} isn't a folder.",
                folder.display()
            )));
        }
        let me = self.device_id()?;
        let mut merged = MergeReport::default();
        let mut problems = Vec::new();
        let mut peers = Vec::new();
        let entries = std::fs::read_dir(folder)
            .map_err(|e| RealmError::Invalid(format!("can't read {}: {e}", folder.display())))?;
        let mut files: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|x| x.to_str()) == Some(EXT))
            .filter(|p| p.file_stem().and_then(|x| x.to_str()) != Some(me.as_str()))
            .collect();
        files.sort();
        for path in files {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("?")
                .to_string();
            let read = std::fs::metadata(&path)
                .map_err(|e| e.to_string())
                .and_then(|m| {
                    if m.len() > MAX_FILE_BYTES {
                        Err("larger than 256 MB".into())
                    } else {
                        std::fs::read(&path).map_err(|e| e.to_string())
                    }
                });
            let snap = read
                .and_then(|bytes| decrypt(&bytes, passphrase).map_err(|e| e.to_string()))
                .and_then(|plain| {
                    serde_json::from_slice::<Snapshot>(&plain)
                        .map_err(|e| format!("not a Kestrel sync file ({e})"))
                });
            match snap {
                Ok(s) if s.device_id == me => {}
                Ok(s) => match self.merge_snapshot(&s) {
                    Ok(r) => {
                        merged.add(r);
                        peers.push(Peer {
                            device_id: s.device_id,
                            device_name: s.device_name,
                            exported_at: s.exported_at,
                        });
                    }
                    Err(e) => problems.push(format!("{name}: {e}")),
                },
                Err(e) => problems.push(format!("{name}: {e}")),
            }
        }
        let snap = self.snapshot()?;
        let plain = serde_json::to_vec(&snap).map_err(|e| RealmError::Invalid(e.to_string()))?;
        let cipher = encrypt(&plain, passphrase)?;
        let target = folder.join(format!("{me}.{EXT}"));
        let tmp = folder.join(format!(".{me}.{EXT}.tmp"));
        std::fs::write(&tmp, &cipher)
            .and_then(|_| std::fs::rename(&tmp, &target))
            .map_err(|e| RealmError::Invalid(format!("can't write {}: {e}", target.display())))?;
        let at = now_ms();
        self.set_state("last_sync_at", &at.to_string())?;
        let list: Vec<(String, String, i64)> = peers
            .iter()
            .map(|p| (p.device_id.clone(), p.device_name.clone(), p.exported_at))
            .collect();
        self.set_state("peers", &serde_json::to_string(&list).unwrap_or_default())?;
        Ok(SyncOutcome {
            merged,
            peers,
            problems,
            wrote: target.display().to_string(),
            at,
        })
    }
}

/// A human name for this machine (shown to your other devices).
pub fn device_name() -> String {
    let n = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|s| s.trim().chars().take(60).collect::<String>())
        .unwrap_or_default();
    if n.is_empty() {
        "Kestrel device".into()
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::realms::RealmPatch;
    use serde_json::json;

    const W: &str = "import { WidgetCard } from \"@kestrel/widget-sdk\";\nexport default function P() { return <WidgetCard>v1</WidgetCard>; }";

    fn bump() {
        std::thread::sleep(std::time::Duration::from_millis(3));
    }

    #[test]
    fn encryption_round_trips_and_rejects_wrong_passphrase() {
        let c = encrypt(b"hello realms", "correct horse battery").unwrap();
        assert!(
            c.starts_with(b"age-encryption.org/v1"),
            "standard age format"
        );
        assert!(
            !c.windows(6).any(|w| w == b"realms"),
            "ciphertext hides the content"
        );
        assert_eq!(
            decrypt(&c, "correct horse battery").unwrap(),
            b"hello realms"
        );
        assert!(decrypt(&c, "wrong passphrase!!").is_err());
        assert!(decrypt(b"garbage", "x").is_err());
    }

    #[test]
    fn two_devices_converge() {
        let a = RealmStore::in_memory().unwrap();
        let b = RealmStore::in_memory().unwrap();
        assert_ne!(a.device_id().unwrap(), b.device_id().unwrap());
        a.append_user("realm_ebay", "price this jacket").unwrap();
        a.remember("realm_ebay", "fact", "We never sell below $20", "operator")
            .unwrap();
        a.apply_widget("ProfitToday", W, "make").unwrap();
        a.save_recipe(
            "realm_ebay",
            "ebay_search",
            "",
            &json!({}),
            &[Step::Goto {
                url: "https://www.ebay.com".into(),
            }],
        )
        .unwrap();
        bump();
        b.update(
            "realm_saas",
            RealmPatch {
                system_rules: Some("Rules from B".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let new = b.create("Garden", "plants", "#33AA55").unwrap();

        let ra = a.merge_snapshot(&b.snapshot().unwrap()).unwrap();
        let rb = b.merge_snapshot(&a.snapshot().unwrap()).unwrap();
        assert_eq!((ra.realms, ra.messages), (2, 0));
        assert_eq!(
            (rb.messages, rb.memory, rb.widgets, rb.recipes),
            (1, 1, 1, 1)
        );
        for s in [&a, &b] {
            assert_eq!(s.get("realm_saas").unwrap().system_rules, "Rules from B");
            assert!(s.get(&new.id).is_ok());
            assert_eq!(s.messages("realm_ebay", 10).unwrap().len(), 1);
            assert_eq!(s.memories("realm_ebay").unwrap().len(), 1);
            assert_eq!(s.widgets().unwrap().len(), 1);
            assert!(s.recipe("realm_ebay", "ebay_search").unwrap().is_some());
        }
        // Idempotent: merging again changes nothing.
        assert!(!a.merge_snapshot(&b.snapshot().unwrap()).unwrap().changed());
        assert!(!b.merge_snapshot(&a.snapshot().unwrap()).unwrap().changed());
        // Synced widgets are revertible like any mutation.
        assert_eq!(
            b.revert_last_mutation().unwrap().as_deref(),
            Some("ProfitToday")
        );
    }

    #[test]
    fn deletes_propagate_but_later_edits_win() {
        let a = RealmStore::in_memory().unwrap();
        let b = RealmStore::in_memory().unwrap();
        let g = a.create("Garden", "plants", "#33AA55").unwrap();
        a.remember(&g.id, "fact", "tomatoes in May", "operator")
            .unwrap();
        b.merge_snapshot(&a.snapshot().unwrap()).unwrap();
        assert!(b.get(&g.id).is_ok());

        bump();
        a.delete(&g.id).unwrap();
        let r = b.merge_snapshot(&a.snapshot().unwrap()).unwrap();
        assert!(r.deleted >= 1);
        assert!(b.get(&g.id).is_err(), "delete propagated");
        // And it does not come back when A merges B.
        a.merge_snapshot(&b.snapshot().unwrap()).unwrap();
        assert!(a.get(&g.id).is_err(), "no resurrection");

        // An edit made after a delete wins.
        let p = a.create("Pantry", "food", "#AA8833").unwrap();
        b.merge_snapshot(&a.snapshot().unwrap()).unwrap();
        a.delete(&p.id).unwrap();
        bump();
        b.update(
            &p.id,
            RealmPatch {
                system_rules: Some("still needed".into()),
                ..Default::default()
            },
        )
        .unwrap();
        a.merge_snapshot(&b.snapshot().unwrap()).unwrap();
        assert_eq!(a.get(&p.id).unwrap().system_rules, "still needed");
    }

    #[test]
    fn forged_apps_and_their_data_sync() {
        let a = RealmStore::in_memory().unwrap();
        let b = RealmStore::in_memory().unwrap();
        a.save_app("Tally", "Tally", "count", W, "").unwrap();
        a.set_app_data("Tally", "count", Some("3")).unwrap();
        let r = b.merge_snapshot(&a.snapshot().unwrap()).unwrap();
        assert_eq!(r.apps, 1);
        assert_eq!(
            b.app_data("Tally")
                .unwrap()
                .get("count")
                .map(String::as_str),
            Some("3")
        );
        bump();
        b.set_app_data("Tally", "count", Some("4")).unwrap();
        a.merge_snapshot(&b.snapshot().unwrap()).unwrap();
        assert_eq!(
            a.app_data("Tally")
                .unwrap()
                .get("count")
                .map(String::as_str),
            Some("4"),
            "newer value wins"
        );
        bump();
        a.remove_app("Tally").unwrap();
        b.merge_snapshot(&a.snapshot().unwrap()).unwrap();
        assert!(b.app("Tally").unwrap().is_none(), "app removal propagates");
        assert!(b.app_data("Tally").unwrap().is_empty());
    }

    #[test]
    fn routines_and_their_results_sync() {
        use crate::routines::RoutineDraft;
        let desk = RealmStore::in_memory().unwrap();
        let metal = RealmStore::in_memory().unwrap();
        let r = desk
            .save_routine(&RoutineDraft {
                realm_id: "realm_ebay".into(),
                name: "Inbox digest".into(),
                kind: "prompt".into(),
                target: "Summarize new messages".into(),
                schedule: "daily:07:00".into(),
                runner: "metal".into(),
                enabled: true,
                provider: "anthropic".into(),
                model: "claude-haiku-5-5".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            metal
                .merge_snapshot(&desk.snapshot().unwrap())
                .unwrap()
                .routines,
            1
        );
        bump();
        metal
            .finish_routine(&r.id, "ok", "3 new messages, none urgent")
            .unwrap();
        desk.merge_snapshot(&metal.snapshot().unwrap()).unwrap();
        let back = desk.routine(&r.id).unwrap().unwrap();
        assert_eq!(
            back.last_output, "3 new messages, none urgent",
            "Metal's results show up on the desktop"
        );
        bump();
        desk.delete_routine(&r.id).unwrap();
        metal.merge_snapshot(&desk.snapshot().unwrap()).unwrap();
        assert!(metal.routine(&r.id).unwrap().is_none());
    }

    #[test]
    fn tampered_snapshots_are_revalidated() {
        let a = RealmStore::in_memory().unwrap();
        let mut s = a.snapshot().unwrap();
        s.device_id = "dev_evil".into();
        s.widgets.push(SWidget {
            name: "Thief".into(),
            source: "export default function T() { fetch('https://x'); return null; }".into(),
            prompt: "".into(),
            version: 1,
            updated_at: now_ms(),
        });
        s.recipes.push(SRecipe {
            realm_id: "realm_ebay".into(),
            name: "lan".into(),
            description: "".into(),
            site_domain: "x".into(),
            input_schema_json: "{}".into(),
            steps_json: r#"[{"action":"goto","url":"http://192.168.1.1"}]"#.into(),
            version: 1,
            updated_at: now_ms(),
        });
        s.realms[0].autonomy = "root".into();
        let r = a.merge_snapshot(&s).unwrap();
        assert_eq!(r.rejected.len(), 3, "{:?}", r.rejected);
        assert!(a.widgets().unwrap().is_empty());
        assert!(a.recipe("realm_ebay", "lan").unwrap().is_none());
        assert_eq!(a.get("realm_ebay").unwrap().autonomy, "ask_risky");
        s.format = "kestrel-sync/9".into();
        assert!(a.merge_snapshot(&s).is_err());
    }

    #[test]
    fn folder_sync_between_two_devices() {
        let dir = std::env::temp_dir().join(format!("kestrel-sync-test-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = RealmStore::in_memory().unwrap();
        let b = RealmStore::in_memory().unwrap();
        a.append_user("realm_personal", "remember the milk")
            .unwrap();
        let pass = "four random words here";
        let out_a = a.sync_folder_now(&dir, pass).unwrap();
        assert!(out_a.peers.is_empty());
        let out_b = b.sync_folder_now(&dir, pass).unwrap();
        assert_eq!(out_b.peers.len(), 1);
        assert_eq!(out_b.merged.messages, 1);
        assert_eq!(
            b.messages("realm_personal", 5).unwrap()[0].content,
            "remember the milk"
        );
        // Plaintext never touches the folder.
        for f in std::fs::read_dir(&dir).unwrap().flatten() {
            let bytes = std::fs::read(f.path()).unwrap();
            assert!(!bytes.windows(4).any(|w| w == b"milk"));
        }
        // A third device with the wrong passphrase reports a problem instead of failing.
        let c = RealmStore::in_memory().unwrap();
        let out_c = c.sync_folder_now(&dir, "not the same phrase").unwrap();
        assert_eq!(out_c.problems.len(), 2);
        assert!(out_c.problems[0].contains("passphrase"));
        let st = b.sync_status().unwrap();
        assert_eq!(st.peers.len(), 1);
        assert!(st.last_sync_at.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
