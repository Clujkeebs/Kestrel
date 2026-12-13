//! Zero-plaintext credential vault.
//!
//! Keys live in the OS keychain (macOS Keychain, Windows Credential Manager,
//! Linux Secret Service). The shell only ever receives `{ hasKey, masked }`.
//! Raw secrets are handed to the gateway inside `Zeroizing` buffers that are
//! wiped from memory on drop.

use crate::provider::Provider;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use thiserror::Error;
use zeroize::Zeroizing;

const SYNC_ACCOUNT: &str = "sync-passphrase";
pub const DEFAULT_OLLAMA_ENDPOINT: &str = "http://localhost:11434";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum VaultError {
    #[error("{0}")]
    Invalid(String),
    #[error("The OS keychain is unavailable: {0}")]
    Unavailable(String),
}

/// Pluggable secret backend so the vault is testable without a real keychain.
pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>, VaultError>;
    fn set(&self, account: &str, secret: &str) -> Result<(), VaultError>;
    fn delete(&self, account: &str) -> Result<(), VaultError>;
}

/// Production backend: the platform keychain via the `keyring` crate.
pub struct KeyringStore {
    service: String,
}

impl KeyringStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }
    fn entry(&self, account: &str) -> Result<keyring::Entry, VaultError> {
        keyring::Entry::new(&self.service, account).map_err(map_keyring)
    }
}

fn map_keyring(e: keyring::Error) -> VaultError {
    VaultError::Unavailable(e.to_string())
}

impl SecretStore for KeyringStore {
    fn get(&self, account: &str) -> Result<Option<String>, VaultError> {
        match self.entry(account)?.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(map_keyring(e)),
        }
    }
    fn set(&self, account: &str, secret: &str) -> Result<(), VaultError> {
        self.entry(account)?
            .set_password(secret)
            .map_err(map_keyring)
    }
    fn delete(&self, account: &str) -> Result<(), VaultError> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(map_keyring(e)),
        }
    }
}

/// In-memory backend for tests and for hosts with no keychain at all.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>, VaultError> {
        Ok(self.lock().get(account).cloned())
    }
    fn set(&self, account: &str, secret: &str) -> Result<(), VaultError> {
        self.lock().insert(account.to_string(), secret.to_string());
        Ok(())
    }
    fn delete(&self, account: &str) -> Result<(), VaultError> {
        self.lock().remove(account);
        Ok(())
    }
}

impl MemoryStore {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        // A poisoned lock only means another thread panicked mid-insert; the map is still usable.
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// What the UI is allowed to know about a provider. Never contains a secret.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub provider: Provider,
    pub has_key: bool,
    pub masked: Option<String>,
    /// Ollama only: the configured endpoint (not a secret).
    pub endpoint: Option<String>,
    /// Set when the keychain could not be read.
    pub error: Option<String>,
}

/// Credential handed to the gateway. Wiped from memory on drop.
pub enum Credential {
    ApiKey(Zeroizing<String>),
    Endpoint(String),
}

pub struct Vault {
    store: Box<dyn SecretStore>,
    /// The server's trial Claude key, lent to an account with no Claude key of its own while
    /// its trial allowance lasts. Never stored, never shown, never listed in `status()`.
    trial: std::sync::RwLock<Option<Zeroizing<String>>>,
}

fn account(p: Provider) -> String {
    if p.uses_endpoint() {
        format!("{}.endpoint", p.id())
    } else {
        format!("{}.api_key", p.id())
    }
}

/// `sk-ant-api03-abcd…9a2f` → `sk-a…9a2f`. Short values are fully hidden.
pub fn mask(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() < 12 {
        return "••••".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

pub fn validate_key(provider: Provider, raw: &str) -> Result<String, VaultError> {
    let key = raw.trim();
    if key.is_empty() {
        return Err(VaultError::Invalid("The key is empty.".into()));
    }
    if key.len() < 8 || key.len() > 512 {
        return Err(VaultError::Invalid(format!(
            "That doesn't look like a {provider} key (unexpected length)."
        )));
    }
    if !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err(VaultError::Invalid(
            "Keys can't contain spaces or special characters — check for a stray paste.".into(),
        ));
    }
    Ok(key.to_string())
}

pub fn validate_endpoint(raw: &str) -> Result<String, VaultError> {
    let s = raw.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(s)
        .map_err(|_| VaultError::Invalid("Enter a full URL like http://localhost:11434".into()))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(VaultError::Invalid(
            "The endpoint must be an http(s) URL with a host.".into(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() {
        return Err(VaultError::Invalid(
            "Put credentials in the vault, not in the URL.".into(),
        ));
    }
    Ok(s.to_string())
}

impl Vault {
    pub fn new(store: Box<dyn SecretStore>) -> Self {
        Self {
            store,
            trial: std::sync::RwLock::new(None),
        }
    }

    /// Lend (or take back) the server's trial Claude key.
    pub fn set_trial(&self, key: Option<String>) {
        *self.trial.write().unwrap_or_else(|e| e.into_inner()) = key.map(Zeroizing::new);
    }

    /// Claude answers on the trial key right now (they have no Claude key of their own).
    pub fn is_trial(&self, provider: Provider) -> bool {
        provider == Provider::Anthropic
            && self.trial.read().map(|t| t.is_some()).unwrap_or(false)
            && matches!(self.store.get(&account(provider)), Ok(None))
    }

    pub fn keychain() -> Self {
        Self::new(Box::new(KeyringStore::new("sh.kestrel.os")))
    }

    /// Store a key (or Ollama endpoint). Returns the masked preview.
    pub fn set(&self, provider: Provider, raw: &str) -> Result<String, VaultError> {
        if provider.uses_endpoint() {
            let ep = validate_endpoint(raw)?;
            self.store.set(&account(provider), &ep)?;
            return Ok(ep);
        }
        let key = Zeroizing::new(validate_key(provider, raw)?);
        self.store.set(&account(provider), &key)?;
        Ok(mask(&key))
    }

    pub fn delete(&self, provider: Provider) -> Result<(), VaultError> {
        self.store.delete(&account(provider))
    }

    /// The encrypted-sync passphrase lives in the keychain like every other secret.
    pub fn set_sync_passphrase(&self, raw: &str) -> Result<(), VaultError> {
        let p = raw.trim();
        if p.chars().count() < 12 {
            return Err(VaultError::Invalid(
                "Use a sync passphrase of at least 12 characters — four random words works well."
                    .into(),
            ));
        }
        self.store.set(SYNC_ACCOUNT, p)
    }

    pub fn sync_passphrase(&self) -> Result<Option<Zeroizing<String>>, VaultError> {
        Ok(self.store.get(SYNC_ACCOUNT)?.map(Zeroizing::new))
    }

    pub fn clear_sync_passphrase(&self) -> Result<(), VaultError> {
        self.store.delete(SYNC_ACCOUNT)
    }

    /// Every stored API key (not endpoints), password and card number, for the agent's
    /// secret guard. Stays in Rust.
    pub fn secret_values(&self) -> Vec<Zeroizing<String>> {
        let mut out: Vec<Zeroizing<String>> = Provider::ALL
            .into_iter()
            .filter(|p| !p.uses_endpoint())
            .filter_map(|p| self.store.get(&account(p)).ok().flatten())
            .map(Zeroizing::new)
            .collect();
        out.extend(self.wallet_secret_values());
        // Connection secrets agents act with (sending mail, Stripe, the inbox): the model
        // never sees them and no tool call may carry them anywhere.
        if let Some(k) = crate::payments::key(self) {
            out.push(k);
        }
        if let Some(a) = crate::smtp::account(self).filter(|a| a.password.len() >= 4) {
            out.push(Zeroizing::new(a.password));
        }
        if let Some(a) = self
            .named_secret(crate::mail::VAULT_NAME)
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_str::<crate::mail::MailAccount>(&v).ok())
            .filter(|a| a.password.len() >= 4)
        {
            out.push(Zeroizing::new(a.password));
        }
        out
    }

    /// A named secret for a connection (e.g. "telegram.bot_token"). Hosts store and use
    /// it in Rust; the UI only ever learns whether it's set.
    pub fn set_named_secret(&self, name: &str, value: &str) -> Result<(), VaultError> {
        if value.trim().is_empty() || value.len() > 4096 {
            return Err(VaultError::Invalid(
                "That value is empty or too long.".into(),
            ));
        }
        self.store.set(&format!("secret.{name}"), value.trim())
    }

    pub fn named_secret(&self, name: &str) -> Result<Option<Zeroizing<String>>, VaultError> {
        Ok(self
            .store
            .get(&format!("secret.{name}"))?
            .map(Zeroizing::new))
    }

    pub fn clear_named_secret(&self, name: &str) -> Result<(), VaultError> {
        self.store.delete(&format!("secret.{name}"))
    }

    /// A signed-in connector's tokens (JSON), or a sign-in in progress (`pending.<id>`).
    pub fn set_oauth(&self, key: &str, json: &str) -> Result<(), VaultError> {
        if json.len() > 32 * 1024
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        {
            return Err(VaultError::Invalid("That sign-in is too large.".into()));
        }
        self.store.set(&format!("oauth.{key}"), json)
    }

    pub fn oauth(&self, key: &str) -> Result<Option<Zeroizing<String>>, VaultError> {
        Ok(self.store.get(&format!("oauth.{key}"))?.map(Zeroizing::new))
    }

    pub fn clear_oauth(&self, key: &str) {
        let _ = self.store.delete(&format!("oauth.{key}"));
    }

    /// The backing store, for other vault sections in this crate (the wallet).
    pub(crate) fn store(&self) -> &dyn SecretStore {
        self.store.as_ref()
    }

    /// Environment secrets for MCP servers, one keychain entry per variable.
    pub fn set_mcp_env(&self, server: &str, key: &str, value: &str) -> Result<(), VaultError> {
        if !crate::mcp::valid_server_name(server)
            || !crate::mcp::valid_env_key(key)
            || value.len() > 8192
        {
            return Err(VaultError::Invalid(
                "Invalid MCP server or variable name.".into(),
            ));
        }
        self.store.set(&format!("mcp.{server}.{key}"), value)
    }

    pub fn mcp_env(
        &self,
        server: &str,
        keys: &[String],
    ) -> Result<std::collections::BTreeMap<String, String>, VaultError> {
        let mut out = std::collections::BTreeMap::new();
        for k in keys {
            if let Some(v) = self.store.get(&format!("mcp.{server}.{k}"))? {
                out.insert(k.clone(), v);
            }
        }
        Ok(out)
    }

    /// Which of these variables already have a stored value (values never leave Rust).
    pub fn mcp_env_present(&self, server: &str, keys: &[String]) -> Vec<String> {
        keys.iter()
            .filter(|k| matches!(self.store.get(&format!("mcp.{server}.{k}")), Ok(Some(_))))
            .cloned()
            .collect()
    }

    pub fn clear_mcp_env(&self, server: &str, keys: &[String]) {
        for k in keys {
            let _ = self.store.delete(&format!("mcp.{server}.{k}"));
        }
    }

    pub fn status(&self) -> Vec<ProviderStatus> {
        Provider::ALL
            .into_iter()
            .map(|p| match self.store.get(&account(p)) {
                Ok(v) if p.uses_endpoint() => ProviderStatus {
                    provider: p,
                    has_key: true,
                    masked: None,
                    endpoint: Some(v.unwrap_or_else(|| DEFAULT_OLLAMA_ENDPOINT.to_string())),
                    error: None,
                },
                Ok(v) => ProviderStatus {
                    provider: p,
                    has_key: v.is_some(),
                    masked: v.as_deref().map(mask),
                    endpoint: None,
                    error: None,
                },
                Err(e) => ProviderStatus {
                    provider: p,
                    has_key: false,
                    masked: None,
                    endpoint: None,
                    error: Some(e.to_string()),
                },
            })
            .collect()
    }

    /// The raw credential, for the gateway only. Never cross IPC with this.
    pub fn credential(&self, provider: Provider) -> Result<Option<Credential>, VaultError> {
        let v = self.store.get(&account(provider))?;
        Ok(if provider.uses_endpoint() {
            Some(Credential::Endpoint(
                v.unwrap_or_else(|| DEFAULT_OLLAMA_ENDPOINT.to_string()),
            ))
        } else if v.is_none() && self.is_trial(provider) {
            self.trial
                .read()
                .ok()
                .and_then(|t| t.clone())
                .map(Credential::ApiKey)
        } else if v.is_none() && provider.free_without_key() {
            // Kilo's free models answer without a key (rate-limited per IP).
            Some(Credential::ApiKey(Zeroizing::new(String::new())))
        } else {
            v.map(|s| Credential::ApiKey(Zeroizing::new(s)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trial_key_answers_but_is_never_shown_and_their_own_key_wins() {
        let v = vault();
        v.set_trial(Some("sk-ant-trial-0000000000".into()));
        assert!(v.is_trial(Provider::Anthropic));
        assert!(
            matches!(v.credential(Provider::Anthropic), Ok(Some(Credential::ApiKey(k))) if k.as_str() == "sk-ant-trial-0000000000")
        );
        let st = v
            .status()
            .into_iter()
            .find(|s| s.provider == Provider::Anthropic)
            .unwrap();
        assert!(!st.has_key && st.masked.is_none());
        v.set(Provider::Anthropic, "sk-ant-own-111111111111")
            .unwrap();
        assert!(!v.is_trial(Provider::Anthropic));
        assert!(
            matches!(v.credential(Provider::Anthropic), Ok(Some(Credential::ApiKey(k))) if k.as_str() == "sk-ant-own-111111111111")
        );
        v.delete(Provider::Anthropic).unwrap();
        v.set_trial(None);
        assert!(v.credential(Provider::Anthropic).unwrap().is_none());
        assert!(v.credential(Provider::Openai).unwrap().is_none());
    }

    fn vault() -> Vault {
        Vault::new(Box::<MemoryStore>::default())
    }

    #[test]
    fn masks_and_never_returns_raw_key_in_status() {
        let v = vault();
        let key = "sk-ant-api03-SECRETSECRETSECRET-9a2f";
        let masked = v.set(Provider::Anthropic, &format!("  {key}\n")).unwrap();
        assert_eq!(masked, "sk-a…9a2f");
        let status = serde_json::to_string(&v.status()).unwrap();
        assert!(
            !status.contains("SECRET"),
            "status leaked the key: {status}"
        );
        assert!(status.contains("\"hasKey\":true"));
    }

    #[test]
    fn rejects_bad_keys() {
        let v = vault();
        assert!(v.set(Provider::Openai, "").is_err());
        assert!(v.set(Provider::Openai, "short").is_err());
        assert!(v.set(Provider::Openai, "sk-has a space-1234567").is_err());
    }

    #[test]
    fn ollama_endpoint_defaults_and_validates() {
        let v = vault();
        let st = v
            .status()
            .into_iter()
            .find(|s| s.provider == Provider::Ollama)
            .unwrap();
        assert_eq!(st.endpoint.as_deref(), Some(DEFAULT_OLLAMA_ENDPOINT));
        assert!(v.set(Provider::Ollama, "ftp://x").is_err());
        assert!(v.set(Provider::Ollama, "http://user:pw@host:1").is_err());
        assert_eq!(
            v.set(Provider::Ollama, "http://10.0.0.5:11434/").unwrap(),
            "http://10.0.0.5:11434"
        );
    }

    #[test]
    fn delete_removes_key() {
        let v = vault();
        v.set(Provider::Xai, "xai-0123456789abcdef").unwrap();
        v.delete(Provider::Xai).unwrap();
        assert!(v.credential(Provider::Xai).unwrap().is_none());
    }

    #[test]
    fn short_secrets_fully_masked() {
        assert_eq!(mask("abcdefgh"), "••••");
    }
}
