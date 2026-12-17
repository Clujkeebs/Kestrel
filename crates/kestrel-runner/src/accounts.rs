//! Accounts for a shared Kestrel server (the web client).
//!
//! - Username + password (argon2id). No tokens to copy around.
//! - Every account brings its own model keys. They're stored per account,
//!   encrypted to the server's own age key (`/data/master.key`, 0600), and
//!   only ever leave the server inside requests to that account's provider.
//! - Every account gets its own realm database and its own file area, and the
//!   agent's shell tool is off: nobody's agent can see anybody else's data.

use age::secrecy::ExposeSecret;
use kestrel_core::files::Files;
use kestrel_core::gateway::Gateway;
use kestrel_core::provider::Provider;
use kestrel_core::realms::{now_ms, random_hex, RealmStore};
use kestrel_core::routines::{CancellationToken, RoutineHost};
use kestrel_core::vault::{SecretStore, Vault, VaultError};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const MIN_PASSWORD: usize = 8;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub username: String,
    pub provider: String,
    pub model: String,
}

/// A username or an email address: 2–254 characters, no spaces or control characters.
/// (Emails aren't verified: the server never sends mail. They're just a name you'll remember.)
pub fn valid_username(u: &str) -> bool {
    (2..=254).contains(&u.chars().count())
        && !u.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// The longest password accepted: generous, but it bounds the work a sign-in can cost.
pub const MAX_PASSWORD: usize = 1024;

fn hash_password(pw: &str) -> Result<String, String> {
    use argon2::password_hash::{rand_core::OsRng, PasswordHasher, SaltString};
    let salt = SaltString::generate(&mut OsRng);
    argon2::Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

fn check_password(pw: &str, stored: &str) -> bool {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    PasswordHash::new(stored).is_ok_and(|h| {
        argon2::Argon2::default()
            .verify_password(pw.as_bytes(), &h)
            .is_ok()
    })
}

/// The server's own age identity, created on first start.
fn master_identity(dir: &Path) -> Result<age::x25519::Identity, String> {
    let path = dir.join("master.key");
    if let Ok(s) = std::fs::read_to_string(&path) {
        return s
            .trim()
            .parse::<age::x25519::Identity>()
            .map_err(|e| format!("bad master.key: {e}"));
    }
    // x25519 on purpose: every server's existing master.key is one, and it must keep parsing.
    // Moving to age's post-quantum identities needs a re-encrypting key migration first.
    #[allow(deprecated)]
    let id = age::x25519::Identity::generate();
    crate::write_private(&path, id.to_string().expose_secret())
        .map_err(|e| format!("can't write {}: {e}", path.display()))?;
    Ok(id)
}

/// One account's model keys: a small JSON map, age-encrypted at rest.
pub struct AccountKeys {
    path: PathBuf,
    identity: age::x25519::Identity,
    lock: Mutex<()>,
}

impl AccountKeys {
    fn load(&self) -> BTreeMap<String, String> {
        let Ok(cipher) = std::fs::read(&self.path) else {
            return BTreeMap::new();
        };
        let plain = (|| -> Option<Vec<u8>> {
            let d = age::Decryptor::new(&cipher[..]).ok()?;
            let mut r = d
                .decrypt(std::iter::once(&self.identity as &dyn age::Identity))
                .ok()?;
            let mut out = Vec::new();
            r.read_to_end(&mut out).ok()?;
            Some(out)
        })();
        plain
            .and_then(|p| serde_json::from_slice(&p).ok())
            .unwrap_or_default()
    }

    fn save(&self, map: &BTreeMap<String, String>) -> Result<(), VaultError> {
        let plain = zeroize::Zeroizing::new(
            serde_json::to_vec(map).map_err(|e| VaultError::Invalid(e.to_string()))?,
        );
        let recipient = self.identity.to_public();
        let enc =
            age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
                .map_err(|e| VaultError::Invalid(e.to_string()))?;
        let mut out = Vec::new();
        let mut w = enc
            .wrap_output(&mut out)
            .map_err(|e| VaultError::Invalid(e.to_string()))?;
        w.write_all(&plain)
            .and_then(|_| w.finish().map(|_| ()))
            .map_err(|e| VaultError::Invalid(e.to_string()))?;
        let tmp = self.path.with_extension("tmp");
        crate::write_private_bytes(&tmp, &out)
            .and_then(|_| std::fs::rename(&tmp, &self.path))
            .map_err(|e| VaultError::Unavailable(e.to_string()))
    }
}

impl SecretStore for AccountKeys {
    fn get(&self, account: &str) -> Result<Option<String>, VaultError> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        Ok(self.load().get(account).cloned())
    }
    fn set(&self, account: &str, secret: &str) -> Result<(), VaultError> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut m = self.load();
        m.insert(account.to_string(), secret.to_string());
        self.save(&m)
    }
    fn delete(&self, account: &str) -> Result<(), VaultError> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut m = self.load();
        m.remove(account);
        self.save(&m)
    }
}

/// An account's isolated host plus its key store.
pub type AccountHost = (Arc<RoutineHost>, Arc<Vault>);

pub struct Accounts {
    dir: PathBuf,
    db: Mutex<rusqlite::Connection>,
    identity: age::x25519::Identity,
    gateway: Arc<Gateway>,
    cancel: CancellationToken,
    hosts: Mutex<HashMap<String, AccountHost>>,
    pub open_signup: bool,
    pub max_accounts: i64,
}

impl Accounts {
    pub fn open(
        dir: &Path,
        gateway: Arc<Gateway>,
        cancel: CancellationToken,
    ) -> Result<Self, String> {
        std::fs::create_dir_all(dir.join("users")).map_err(|e| e.to_string())?;
        let db = rusqlite::Connection::open(dir.join("accounts.db")).map_err(|e| e.to_string())?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS accounts (
                id TEXT PRIMARY KEY, username TEXT UNIQUE NOT NULL COLLATE NOCASE, pass_hash TEXT NOT NULL,
                provider TEXT NOT NULL DEFAULT 'kilo', model TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);",
        )
        .map_err(|e| e.to_string())?;
        // Recovery codes (a forgotten password without email): stored hashed, one use each.
        let _ = db.execute("ALTER TABLE accounts ADD COLUMN recovery_hash TEXT", []);
        // Sign-ins survive restarts and deploys. Only a hash of each session id is stored.
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                id_hash TEXT PRIMARY KEY, account TEXT NOT NULL, expires INTEGER NOT NULL);",
        )
        .map_err(|e| e.to_string())?;
        // Two-step sign-in (authenticator app codes) and which device each sign-in is.
        for sql in [
            "ALTER TABLE accounts ADD COLUMN totp_secret TEXT",
            "ALTER TABLE accounts ADD COLUMN totp_pending TEXT",
            "ALTER TABLE accounts ADD COLUMN totp_last INTEGER",
            "ALTER TABLE sessions ADD COLUMN created INTEGER",
            "ALTER TABLE sessions ADD COLUMN seen INTEGER",
            "ALTER TABLE sessions ADD COLUMN device TEXT",
        ] {
            let _ = db.execute(sql, []);
        }
        // Passkeys: the public key only (the private half never leaves the person's device).
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS passkeys (
                id TEXT PRIMARY KEY, account TEXT NOT NULL, name TEXT NOT NULL, alg INTEGER NOT NULL,
                spki BLOB NOT NULL, count INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, used INTEGER);",
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            identity: master_identity(dir)?,
            dir: dir.to_path_buf(),
            db: Mutex::new(db),
            gateway,
            cancel,
            hosts: Mutex::new(HashMap::new()),
            open_signup: std::env::var("KESTREL_SIGNUP")
                .map(|v| v != "closed")
                .unwrap_or(true),
            max_accounts: std::env::var("KESTREL_MAX_ACCOUNTS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(100),
        })
    }

    /// The account's private folder (not visible to the agent's file tools, which see `files/`).
    /// The server's data folder (accounts, shared files like feedback).
    pub fn data_dir(&self) -> &Path {
        &self.dir
    }

    pub fn user_dir(&self, id: &str) -> PathBuf {
        self.dir.join("users").join(id)
    }

    pub fn gateway(&self) -> Arc<Gateway> {
        self.gateway.clone()
    }

    pub fn cancel_token(&self) -> CancellationToken {
        self.cancel.clone()
    }

    fn db(&self) -> std::sync::MutexGuard<'_, rusqlite::Connection> {
        self.db.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Remember a signed-in session until `expires` (ms), with the device it's on
    /// ("Safari on iPad").
    pub fn session_put(&self, sid: &str, account: &str, expires: i64, device: &str) {
        let now = now_ms();
        let _ = self.db().execute(
            "INSERT OR REPLACE INTO sessions (id_hash, account, expires, created, seen, device) VALUES (?1, ?2, ?3, ?4, ?4, ?5)",
            rusqlite::params![session_hash(sid), account, expires, now, device],
        );
    }

    /// The account a live session belongs to (expired ones are cleared on the way).
    pub fn session_account(&self, sid: &str) -> Option<String> {
        let db = self.db();
        let now = kestrel_core::realms::now_ms();
        let _ = db.execute("DELETE FROM sessions WHERE expires <= ?1", [now]);
        let hash = session_hash(sid);
        let account = db
            .query_row(
                "SELECT account FROM sessions WHERE id_hash = ?1",
                [&hash],
                |r| r.get(0),
            )
            .ok()?;
        // Last seen, to the minute (one write a minute at most).
        let _ = db.execute(
            "UPDATE sessions SET seen=?1 WHERE id_hash=?2 AND (seen IS NULL OR seen < ?1 - 60000)",
            rusqlite::params![now, hash],
        );
        Some(account)
    }

    /// This account's sign-ins, newest use first. `id` is a short handle (not the session).
    pub fn sessions_list(&self, account: &str, current: Option<&str>) -> Vec<SessionInfo> {
        let cur = current.map(session_hash);
        let db = self.db();
        let Ok(mut q) = db.prepare(
            "SELECT id_hash, COALESCE(device,''), COALESCE(created,0), COALESCE(seen,0) FROM sessions WHERE account=?1 AND expires > ?2 ORDER BY seen DESC",
        ) else {
            return vec![];
        };
        q.query_map(rusqlite::params![account, now_ms()], |r| {
            let h: String = r.get(0)?;
            Ok(SessionInfo {
                id: h[..12].to_string(),
                current: cur.as_deref() == Some(h.as_str()),
                device: r.get(1)?,
                created: r.get(2)?,
                seen: r.get(3)?,
            })
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
    }

    /// Sign out one device (by its short handle), or every other one (`id` = None).
    pub fn sessions_end(&self, account: &str, id: Option<&str>, keep: &str) -> usize {
        let keep = session_hash(keep);
        match id {
            Some(id) if id.len() == 12 && id.chars().all(|c| c.is_ascii_hexdigit()) => self
                .db()
                .execute(
                    "DELETE FROM sessions WHERE account=?1 AND substr(id_hash,1,12)=?2 AND id_hash<>?3",
                    rusqlite::params![account, id, keep],
                )
                .unwrap_or(0),
            Some(_) => 0,
            None => self
                .db()
                .execute(
                    "DELETE FROM sessions WHERE account=?1 AND id_hash<>?2",
                    rusqlite::params![account, keep],
                )
                .unwrap_or(0),
        }
    }

    /// Two-step sign-in is on for this account.
    pub fn totp_on(&self, id: &str) -> bool {
        self.db()
            .query_row("SELECT totp_secret FROM accounts WHERE id=?1", [id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .ok()
            .flatten()
            .is_some()
    }

    /// Start turning on two-step sign-in: a new secret for the authenticator app (base32),
    /// kept aside until a code from it is confirmed.
    pub fn totp_begin(&self, id: &str) -> Result<String, String> {
        let mut raw = [0u8; 20];
        {
            use argon2::password_hash::rand_core::{OsRng, RngCore};
            OsRng.fill_bytes(&mut raw);
        }
        let secret = base32(&raw);
        self.db()
            .execute(
                "UPDATE accounts SET totp_pending=?2 WHERE id=?1",
                params![id, secret],
            )
            .map_err(|e| e.to_string())?;
        Ok(secret)
    }

    /// Finish turning it on with the first code the app shows.
    pub fn totp_confirm(&self, id: &str, code: &str) -> Result<(), String> {
        let pending: Option<String> = self
            .db()
            .query_row("SELECT totp_pending FROM accounts WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .ok()
            .flatten();
        let Some(secret) = pending else {
            return Err("Start again: Turn on two-step sign-in.".into());
        };
        let Some(step) = totp_match(&secret, code, now_ms() / 1000) else {
            return Err("That code doesn't match. Check the phone's clock, and type the 6 digits the app shows now.".into());
        };
        self.db()
            .execute(
                "UPDATE accounts SET totp_secret=totp_pending, totp_pending=NULL, totp_last=?2 WHERE id=?1",
                params![id, step],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// A code from the authenticator app, each usable once.
    pub fn totp_check(&self, id: &str, code: &str) -> bool {
        let row: Option<(Option<String>, Option<i64>)> = self
            .db()
            .query_row(
                "SELECT totp_secret, totp_last FROM accounts WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        let Some((Some(secret), last)) = row else {
            return false;
        };
        match totp_match(&secret, code, now_ms() / 1000) {
            Some(step) if Some(step) > last => {
                let _ = self.db().execute(
                    "UPDATE accounts SET totp_last=?2 WHERE id=?1",
                    params![id, step],
                );
                true
            }
            _ => false,
        }
    }

    pub fn totp_off(&self, id: &str) {
        let _ = self.db().execute(
            "UPDATE accounts SET totp_secret=NULL, totp_pending=NULL, totp_last=NULL WHERE id=?1",
            [id],
        );
    }

    /// Keep a checked passkey. At most 20 per account.
    pub fn passkey_add(&self, key: &crate::passkey::NewKey, name: &str) -> Result<(), String> {
        let db = self.db();
        let n: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM passkeys WHERE account=?1",
                [&key.account],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if n >= 20 {
            return Err("That's 20 passkeys already. Remove one you don't use first.".into());
        }
        let name: String = name.trim().chars().take(60).collect();
        let name = if name.is_empty() {
            "Passkey".to_string()
        } else {
            name
        };
        db.execute(
            "INSERT INTO passkeys (id, account, name, alg, spki, count, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![key.id, key.account, name, key.alg, key.spki, key.count as i64, now_ms()],
        )
        .map_err(|_| "That passkey is already saved.".to_string())?;
        Ok(())
    }

    /// (account, alg, spki, counter) for a passkey id.
    pub fn passkey_get(&self, id: &str) -> Option<(String, i64, Vec<u8>, u32)> {
        self.db()
            .query_row(
                "SELECT account, alg, spki, count FROM passkeys WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as u32)),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn passkey_used(&self, id: &str, count: u32) {
        let _ = self.db().execute(
            "UPDATE passkeys SET count=?2, used=?3 WHERE id=?1",
            rusqlite::params![id, count as i64, now_ms()],
        );
    }

    /// This account has a recovery code saved (unused).
    pub fn has_recovery(&self, id: &str) -> bool {
        self.db()
            .query_row(
                "SELECT recovery_hash IS NOT NULL FROM accounts WHERE id=?1",
                [id],
                |r| r.get::<_, bool>(0),
            )
            .unwrap_or(false)
    }

    /// This account's passkeys: id, name, created, last used.
    pub fn passkeys(&self, account: &str) -> Vec<serde_json::Value> {
        let db = self.db();
        let Ok(mut st) = db.prepare(
            "SELECT id, name, created, used FROM passkeys WHERE account=?1 ORDER BY created",
        ) else {
            return vec![];
        };
        st.query_map([account], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "created": r.get::<_, i64>(2)?,
                "used": r.get::<_, Option<i64>>(3)?,
            }))
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
    }

    pub fn passkey_remove(&self, account: &str, id: &str) -> bool {
        self.db()
            .execute(
                "DELETE FROM passkeys WHERE id=?1 AND account=?2",
                [id, account],
            )
            .map(|n| n > 0)
            .unwrap_or(false)
    }

    pub fn session_drop(&self, sid: &str) {
        let _ = self.db().execute(
            "DELETE FROM sessions WHERE id_hash = ?1",
            [session_hash(sid)],
        );
    }

    /// Sign this account out everywhere (password reset, account deleted).
    pub fn sessions_drop_for(&self, account: &str) {
        let _ = self
            .db()
            .execute("DELETE FROM sessions WHERE account = ?1", [account]);
    }

    /// Accounts made since `since_ms` (the owner's sign-ups number).
    pub fn count_since(&self, since_ms: i64) -> i64 {
        self.db()
            .query_row(
                "SELECT COUNT(*) FROM accounts WHERE created_at >= ?1",
                [since_ms],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    pub fn count(&self) -> i64 {
        self.db()
            .query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get(0))
            .unwrap_or(0)
    }

    fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Account> {
        let provider: String = r.get(2)?;
        let mut model: String = r.get(3)?;
        // Nobody needs a key to start: an account that hasn't picked a model chats on Kilo's free one.
        if model.is_empty() && Provider::parse(&provider).is_some_and(Provider::free_without_key) {
            model = Provider::KILO_FREE_DEFAULT.to_string();
        }
        Ok(Account {
            id: r.get(0)?,
            username: r.get(1)?,
            provider,
            model,
        })
    }

    pub fn get(&self, id: &str) -> Option<Account> {
        self.db()
            .query_row(
                "SELECT id, username, provider, model FROM accounts WHERE id=?1",
                [id],
                Self::row,
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn all(&self) -> Vec<Account> {
        let db = self.db();
        let Ok(mut st) = db.prepare("SELECT id, username, provider, model FROM accounts") else {
            return vec![];
        };
        st.query_map([], Self::row)
            .map(|it| it.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    pub fn sign_up(&self, username: &str, password: &str) -> Result<Account, String> {
        let username = username.trim();
        if !valid_username(username) {
            return Err("Use your email or a username (at least 2 characters, no spaces).".into());
        }
        // Any character is allowed in a password: symbols, spaces, emoji, any language.
        let len = password.chars().count();
        if len < MIN_PASSWORD {
            return Err(format!(
                "Use a password of at least {MIN_PASSWORD} characters."
            ));
        }
        if len > MAX_PASSWORD {
            return Err(format!("Passwords can be up to {MAX_PASSWORD} characters."));
        }
        let n = self.count();
        if n > 0 && !self.open_signup {
            return Err("Sign-ups are closed on this server.".into());
        }
        if n >= self.max_accounts {
            return Err("This server is full.".into());
        }
        let hash = hash_password(password)?;
        let id = format!("acct_{}", random_hex(8));
        self.db()
            .execute(
                "INSERT INTO accounts (id, username, pass_hash, created_at) VALUES (?1,?2,?3,?4)",
                params![id, username, hash, now_ms()],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    "That username is taken.".to_string()
                } else {
                    e.to_string()
                }
            })?;
        self.get(&id).ok_or_else(|| "account vanished".into())
    }

    /// The server's owner: the account named in `KESTREL_OWNER` when that's set (so a wiped
    /// owner account can never hand the terminal to whoever signs up next), otherwise the
    /// oldest account. Only the owner gets the terminal and MCP.
    pub fn owner_id(&self) -> Option<String> {
        if let Some(name) = std::env::var("KESTREL_OWNER")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        {
            return self
                .db()
                .query_row("SELECT id FROM accounts WHERE username=?1", [name], |r| {
                    r.get(0)
                })
                .optional()
                .ok()
                .flatten();
        }
        self.db()
            .query_row(
                "SELECT id FROM accounts ORDER BY created_at, rowid LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    /// Delete an account and everything in it (password required again).
    pub fn delete(&self, id: &str, password: &str) -> Result<(), String> {
        let hash: String = self
            .db()
            .query_row("SELECT pass_hash FROM accounts WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .map_err(|_| "No such account.".to_string())?;
        if !check_password(password, &hash) {
            return Err("That password isn't right.".into());
        }
        if !id.starts_with("acct_") || !id[5..].chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("bad account".into());
        }
        self.hosts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
        self.db()
            .execute("DELETE FROM accounts WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        let _ = self
            .db()
            .execute("DELETE FROM passkeys WHERE account=?1", [id]);
        let _ = std::fs::remove_dir_all(self.dir.join("users").join(id));
        Ok(())
    }

    /// Move an account out of the way: its row is removed and its folder moved under `dest`
    /// (kept, not deleted). Returns the archived folder. For the beta "fresh start on every
    /// update" (`KESTREL_WIPE_ON_UPDATE`).
    pub fn archive_user(&self, username: &str, dest: &Path) -> Option<PathBuf> {
        let id: String = self
            .db()
            .query_row(
                "SELECT id FROM accounts WHERE username=?1",
                [username.trim()],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()?;
        if !id.starts_with("acct_") || !id[5..].chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        self.hosts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&id);
        self.db()
            .execute("DELETE FROM accounts WHERE id=?1", [&id])
            .ok()?;
        let _ = self
            .db()
            .execute("DELETE FROM passkeys WHERE account=?1", [&id]);
        let from = self.dir.join("users").join(&id);
        let to = dest.join(&id);
        let _ = std::fs::create_dir_all(dest);
        if from.exists() {
            std::fs::rename(&from, &to).ok()?;
        }
        Some(to)
    }

    pub fn sign_in(&self, username: &str, password: &str) -> Option<Account> {
        let row: Option<(String, String)> = self
            .db()
            .query_row(
                "SELECT id, pass_hash FROM accounts WHERE username=?1",
                [username.trim()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten();
        match row {
            Some((id, hash)) if check_password(password, &hash) => self.get(&id),
            _ => {
                // Same work either way, so timing doesn't reveal which usernames exist.
                let _ = check_password(password, "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$0000000000000000000000000000000000000000000");
                None
            }
        }
    }

    /// A new recovery code for this account (shown once; the old one stops working).
    /// Four groups of five letters and digits, without ones that look alike (0/O, 1/I/L).
    pub fn new_recovery_code(&self, id: &str) -> Result<String, String> {
        use argon2::password_hash::rand_core::{OsRng, RngCore};
        const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
        let mut bytes = [0u8; 20];
        OsRng.fill_bytes(&mut bytes);
        let chars: String = bytes
            .iter()
            .map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char)
            .collect();
        let code = format!(
            "{}-{}-{}-{}",
            &chars[0..5],
            &chars[5..10],
            &chars[10..15],
            &chars[15..20]
        );
        let hash = hash_password(&code)?;
        let n = self
            .db()
            .execute(
                "UPDATE accounts SET recovery_hash=?2 WHERE id=?1",
                rusqlite::params![id, hash],
            )
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("No such account.".into());
        }
        Ok(code)
    }

    /// Forgot the password: the recovery code sets a new one. The code is used up.
    pub fn recover(
        &self,
        username: &str,
        code: &str,
        new_password: &str,
    ) -> Result<Account, String> {
        if new_password.chars().count() < 8 {
            return Err("Use at least 8 characters for the new password.".into());
        }
        // Typed any way (lowercase, no dashes): back to the ABCDE-FGHJK-… form it was made in.
        let raw: String = code
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_uppercase();
        let code = if raw.len() == 20 {
            format!(
                "{}-{}-{}-{}",
                &raw[0..5],
                &raw[5..10],
                &raw[10..15],
                &raw[15..20]
            )
        } else {
            raw
        };
        let row: Option<(String, Option<String>)> = self
            .db()
            .query_row(
                "SELECT id, recovery_hash FROM accounts WHERE username=?1",
                [username.trim()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten();
        match row {
            Some((id, Some(hash))) if check_password(&code, &hash) => {
                let pass = hash_password(new_password)?;
                self.db()
                    .execute(
                        "UPDATE accounts SET pass_hash=?2, recovery_hash=NULL, totp_secret=NULL, totp_pending=NULL WHERE id=?1",
                        rusqlite::params![id, pass],
                    )
                    .map_err(|e| e.to_string())?;
                self.get(&id).ok_or_else(|| "No such account.".to_string())
            }
            _ => {
                let _ = check_password(&code, "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$0000000000000000000000000000000000000000000");
                Err("That username and recovery code don't match. Each code works once: after a reset, make a new one in Settings → Account.".into())
            }
        }
    }

    pub fn set_model(&self, id: &str, provider: &str, model: &str) -> Result<(), String> {
        if kestrel_core::Provider::parse(provider).is_none()
            || model.len() > 200
            || model.contains(char::is_whitespace)
        {
            return Err("Pick a provider and model.".into());
        }
        self.db()
            .execute(
                "UPDATE accounts SET provider=?2, model=?3 WHERE id=?1",
                params![id, provider, model],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// The account's isolated world: its realms DB, its file area, its keys. No shell, no browser.
    pub fn host(&self, id: &str) -> Result<AccountHost, String> {
        if let Some(h) = self.hosts.lock().unwrap_or_else(|p| p.into_inner()).get(id) {
            return Ok(h.clone());
        }
        if !id.starts_with("acct_") || !id[5..].chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("bad account".into());
        }
        let root = self.dir.join("users").join(id);
        let home = root.join("files");
        std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
        // Where files you add for Kestrel to read go (the setup guide looks here first).
        // The folders a person expects on day one, and the one drafts go to (so a plan that
        // says "drafts land in Kestrel/Drafts" points at something real).
        for d in ["Context", "Documents", "Downloads", "Kestrel/Drafts"] {
            let _ = std::fs::create_dir_all(home.join(d));
        }
        let store =
            Arc::new(RealmStore::open(&root.join("kestrel_realms.db")).map_err(|e| e.to_string())?);
        let _ = store.drop_setup_chores();
        let vault = Arc::new(Vault::new(Box::new(AccountKeys {
            path: root.join("keys.age"),
            identity: self.identity.clone(),
            lock: Mutex::new(()),
        })));
        let host = Arc::new(RoutineHost {
            store,
            vault: vault.clone(),
            gateway: self.gateway.clone(),
            ghost: None,
            files: Files::new(home).ok().map(Arc::new),
            cancel: self.cancel.clone(),
            mcp: None,
            allow_shell: false,
        });
        self.hosts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.to_string(), (host.clone(), vault.clone()));
        Ok((host, vault))
    }
}

/// One sign-in as the account owner sees it.
#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub id: String,
    pub device: String,
    pub created: i64,
    pub seen: i64,
    pub current: bool,
}

use kestrel_core::totp::{base32, matches as totp_match};

/// "Safari on iPad", "Chrome on Windows", "Kestrel app on Android" — from a User-Agent.
pub fn device_label(ua: &str) -> String {
    let has = |s: &str| ua.contains(s);
    let os = if has("iPad") || (has("Macintosh") && has("Mobile/")) {
        "iPad"
    } else if has("iPhone") {
        "iPhone"
    } else if has("Android") {
        "Android"
    } else if has("Mac OS X") || has("Macintosh") {
        "Mac"
    } else if has("Windows") {
        "Windows"
    } else if has("CrOS") {
        "Chromebook"
    } else if has("Linux") {
        "Linux"
    } else {
        ""
    };
    let app = if has("okhttp") || has("Kestrel") {
        "Kestrel app"
    } else if has("Edg/") {
        "Edge"
    } else if has("Firefox/") || has("FxiOS") {
        "Firefox"
    } else if has("CriOS") || has("Chrome/") {
        "Chrome"
    } else if has("Safari/") {
        "Safari"
    } else if ua.is_empty() {
        "Unknown device"
    } else {
        "App"
    };
    if os.is_empty() {
        app.to_string()
    } else {
        format!("{app} on {os}")
    }
}

fn session_hash(sid: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(sid.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_core::Provider;

    fn temp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("kestrel-accounts-{}", random_hex(6)));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_recovery_code_resets_the_password_once() {
        let dir = temp();
        let a = Accounts::open(&dir, Arc::new(Gateway::new()), CancellationToken::new()).unwrap();
        let acct = a.sign_up("sam@example.com", "first long password").unwrap();
        let code = a.new_recovery_code(&acct.id).unwrap();
        assert_eq!(code.len(), 23);
        assert!(a
            .recover(
                "sam@example.com",
                "AAAAA-BBBBB-CCCCC-DDDDD",
                "new long password"
            )
            .is_err());
        assert!(a
            .recover("sam@example.com", &code.to_lowercase(), "short")
            .is_err());
        let back = a
            .recover("sam@example.com", &code.to_lowercase(), "new long password")
            .unwrap();
        assert_eq!(back.id, acct.id);
        assert!(a
            .sign_in("sam@example.com", "first long password")
            .is_none());
        assert!(a.sign_in("sam@example.com", "new long password").is_some());
        assert!(
            a.recover("sam@example.com", &code, "another long password")
                .is_err(),
            "one use only"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn archive_user_keeps_the_files_and_frees_the_name() {
        let dir = temp();
        let a = Accounts::open(&dir, Arc::new(Gateway::new()), CancellationToken::new()).unwrap();
        let sam = a.sign_up("sam@example.com", "correct horse").unwrap();
        std::fs::create_dir_all(a.user_dir(&sam.id)).unwrap();
        std::fs::write(a.user_dir(&sam.id).join("note.txt"), "keep me").unwrap();
        let dest = dir.join("archive").join("t");
        let to = a.archive_user("SAM@example.com", &dest).expect("archived");
        assert_eq!(
            std::fs::read_to_string(to.join("note.txt")).unwrap(),
            "keep me"
        );
        assert!(a.get(&sam.id).is_none() && !a.user_dir(&sam.id).exists());
        assert!(
            a.sign_up("sam@example.com", "correct horse").is_ok(),
            "name is free again"
        );
        assert!(a.archive_user("nobody", &dest).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sign_up_sign_in_and_isolation() {
        let dir = temp();
        let a = Accounts::open(&dir, Arc::new(Gateway::new()), CancellationToken::new()).unwrap();
        assert!(
            a.sign_up("a", "longenough").is_err(),
            "short usernames refused"
        );
        assert!(
            a.sign_up("sam", "short").is_err(),
            "short passwords refused"
        );
        let sam = a.sign_up("sam", "correct horse").unwrap();
        assert_eq!(
            sam.provider, "kilo",
            "new accounts start on Kilo's free models"
        );
        assert!(
            a.sign_up("SAM", "another one!")
                .unwrap_err()
                .contains("taken"),
            "usernames are case-insensitive"
        );
        assert!(a.sign_in("sam", "wrong password").is_none());
        assert_eq!(a.sign_in("sam", "correct horse").unwrap().id, sam.id);
        let jo = a.sign_up("jo", "another secret").unwrap();
        // Emails work as usernames, case-insensitively, and passwords take any character.
        let pw = "p@ss wörd \"quoted\" \\ 🔑 <tag> ' ; -- ünïcødé";
        let mail = a.sign_up("Someone.Name+kestrel@aol.com", pw).unwrap();
        assert_eq!(
            a.sign_in("someone.name+kestrel@AOL.com", pw).unwrap().id,
            mail.id
        );
        assert!(a
            .sign_in("someone.name+kestrel@aol.com", "p@ss wörd")
            .is_none());
        assert!(a.sign_up("has space", "long enough pw").is_err());

        // Keys are per account and encrypted on disk.
        let (_, sv) = a.host(&sam.id).unwrap();
        sv.set(Provider::Kilo, "kilo-sam-key-0123456789").unwrap();
        let (_, jv) = a.host(&jo.id).unwrap();
        assert!(
            jv.status()
                .iter()
                .all(|k| k.provider != Provider::Kilo || !k.has_key),
            "jo can't see sam's key"
        );
        assert_eq!(
            jo.model,
            Provider::KILO_FREE_DEFAULT,
            "new accounts start on Kilo's free model"
        );
        let raw = std::fs::read(dir.join("users").join(&sam.id).join("keys.age")).unwrap();
        assert!(
            !raw.windows(8).any(|w| w == b"kilo-sam"),
            "keys are encrypted at rest"
        );
        // Survives a restart (same master key).
        drop(a);
        let a2 = Accounts::open(&dir, Arc::new(Gateway::new()), CancellationToken::new()).unwrap();
        let (sh, sv2) = a2.host(&sam.id).unwrap();
        assert!(sv2.credential(Provider::Kilo).unwrap().is_some());
        assert!(
            !sh.allow_shell && sh.ghost.is_none(),
            "shared accounts get no shell and no browser"
        );
        // Separate realm databases.
        let (jh, _) = a2.host(&jo.id).unwrap();
        sh.store
            .append_user("realm_home", "sam's private note")
            .unwrap();
        assert!(jh.store.messages("realm_home", 10).unwrap().is_empty());
        a2.set_model(&sam.id, "kilo", "z-ai/glm-5:free").unwrap();
        assert_eq!(a2.get(&sam.id).unwrap().model, "z-ai/glm-5:free");
        assert!(a2.set_model(&sam.id, "nope", "x").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sessions_survive_a_restart_and_sign_out_everywhere() {
        let dir = std::env::temp_dir().join(format!("ksess-{}", kestrel_core::realms::now_ms()));
        let far = kestrel_core::realms::now_ms() + 60_000;
        {
            let a =
                Accounts::open(&dir, Arc::new(Gateway::new()), CancellationToken::new()).unwrap();
            a.session_put("s1", "acct_a", far, "Safari on iPad");
            a.session_put("s2", "acct_a", far, "Chrome on Mac");
            a.session_put("old", "acct_a", 1, "");
        }
        let a = Accounts::open(&dir, Arc::new(Gateway::new()), CancellationToken::new()).unwrap();
        assert_eq!(a.session_account("s1").as_deref(), Some("acct_a"));
        assert_eq!(a.session_account("old"), None);
        a.session_drop("s1");
        assert_eq!(a.session_account("s1"), None);
        a.sessions_drop_for("acct_a");
        assert_eq!(a.session_account("s2"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod two_step_tests {
    use super::*;

    #[test]
    fn devices_read_plainly() {
        assert_eq!(device_label("Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"), "Safari on iPad");
        assert_eq!(device_label("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"), "Chrome on Windows");
        assert_eq!(device_label("okhttp/4.12.0"), "Kestrel app");
        assert_eq!(device_label(""), "Unknown device");
    }
}
