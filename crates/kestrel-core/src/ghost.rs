//! Ghost-Tabs: background browser tabs Kestrel drives for you.
//!
//! * `browse` reads a page (distilled text + links) for the agent.
//! * Recipes are saved, parameterised step lists (goto/click/type/press/wait/
//!   extract) that run headless and return structured data.
//! * Every realm gets its own browser profile, so cookies and logins never
//!   cross realms. Only public http(s) URLs are reachable.

use crate::cdp::{find_browser, Browser, Page};
use crate::realms::{now_ms, RealmError, RealmStore};
use crate::risk::Risk;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const MAX_STEPS: usize = 40;
pub const MAX_CONCURRENT: usize = 4;
const MAX_TEXT: usize = 20_000;

// ── URL policy ───────────────────────────────────────────────────────────────

pub(crate) fn private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            v.octets()[0] == 0
                || v.is_multicast()
                || v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.octets()[0] == 100 && (64..128).contains(&v.octets()[1])
        }
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return private_ip(IpAddr::V4(m));
            }
            v.is_multicast()
                || v.is_loopback()
                || v.is_unspecified()
                || (v.segments()[0] & 0xfe00) == 0xfc00
                || (v.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Only public http(s) URLs. Blocks localhost, LAN and link-local targets so an
/// agent can't probe your router or local services.
#[derive(Debug, PartialEq)]
enum Block {
    /// A bot check that clears itself ("Just a moment…").
    Checking,
    /// Refused outright, or wants a puzzle solved.
    Refused,
}

fn proxy_set() -> bool {
    std::env::var("KESTREL_BROWSER_PROXY").is_ok_and(|v| !v.trim().is_empty())
}

/// A page that is a site's bot wall, not its content. Only short pages count: a real article
/// that happens to mention "captcha" is long.
fn block_kind(page: &Value) -> Option<Block> {
    let title = page["title"].as_str().unwrap_or("").to_lowercase();
    let text = page["text"].as_str().unwrap_or("").to_lowercase();
    if text.len() > 3000 {
        return None;
    }
    let both = format!("{title}\n{text}");
    if [
        "just a moment",
        "checking your browser",
        "checking if the site connection is secure",
        "performing security verification",
        "verifying you are human",
    ]
    .iter()
    .any(|k| both.contains(k))
    {
        return Some(Block::Checking);
    }
    [
        "access denied",
        "access to this page has been denied",
        "robot or human",
        "are you a robot",
        "verify you are human",
        "unusual traffic",
        "press & hold",
        "press and hold",
        "blocked - ",
        "you have been blocked",
        "request blocked",
        "captcha",
        "whoa there, pardner",
        "pardon our interruption",
    ]
    .iter()
    .any(|k| both.contains(k))
    .then_some(Block::Refused)
}

pub fn check_url(raw: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(raw.trim()).map_err(|_| format!("'{raw}' isn't a valid URL."))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Ghost-Tabs only open http(s) pages.".into());
    }
    let host = url
        .host_str()
        .ok_or("That URL has no host.")?
        .trim_end_matches('.')
        .to_lowercase();
    let host_ip = host.trim_start_matches('[').trim_end_matches(']');
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".lan")
    {
        return Err("Ghost-Tabs can't open local-network addresses.".into());
    }
    if let Ok(ip) = host_ip.parse::<IpAddr>() {
        if private_ip(ip) {
            return Err("Ghost-Tabs can't open local-network addresses.".into());
        }
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Don't put credentials in URLs — sign in inside the Ghost-Tab instead.".into());
    }
    Ok(url)
}

// ── Recipes ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Step {
    Goto {
        url: String,
    },
    Click {
        selector: String,
    },
    Type {
        selector: String,
        text: String,
    },
    Press {
        key: String,
    },
    Wait {
        #[serde(default)]
        selector: Option<String>,
        #[serde(default)]
        ms: Option<u64>,
    },
    Extract {
        name: String,
        selector: String,
        #[serde(default)]
        attr: Option<String>,
        #[serde(default)]
        all: bool,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub domain: String,
    pub input_schema: Value,
    pub steps: Vec<Step>,
    pub version: i64,
    pub updated_at: i64,
    pub risk: Risk,
}

/// Clicking, typing or pressing keys can submit forms as the operator.
pub fn recipe_risk(steps: &[Step]) -> Risk {
    if steps.iter().any(|s| {
        matches!(
            s,
            Step::Click { .. } | Step::Type { .. } | Step::Press { .. }
        )
    }) {
        Risk::High
    } else {
        Risk::Read
    }
}

fn valid_tool_name(n: &str) -> bool {
    (2..=40).contains(&n.len())
        && n.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

pub fn validate_steps(steps: &[Step]) -> Result<String, RealmError> {
    let bad = |m: String| RealmError::Invalid(m);
    if steps.is_empty() || steps.len() > MAX_STEPS {
        return Err(bad(format!("A recipe needs 1–{MAX_STEPS} steps.")));
    }
    let Step::Goto { url } = &steps[0] else {
        return Err(bad("A recipe must start with a goto step.".into()));
    };
    // Validate with placeholders filled by a harmless value.
    let probe = substitute(
        url,
        &HashMap::from_iter(placeholders(url).into_iter().map(|p| (p, "x".to_string()))),
        true,
    )
    .map_err(bad)?;
    let domain = check_url(&probe)
        .map_err(bad)?
        .host_str()
        .unwrap_or_default()
        .to_string();
    for s in steps {
        let sel = match s {
            Step::Click { selector }
            | Step::Type { selector, .. }
            | Step::Extract { selector, .. } => Some(selector),
            Step::Wait { selector, .. } => selector.as_ref(),
            _ => None,
        };
        if sel.is_some_and(|s| s.is_empty() || s.len() > 300) {
            return Err(bad("Selectors must be 1–300 characters.".into()));
        }
        if let Step::Extract { name, .. } = s {
            if !valid_tool_name(name) {
                return Err(bad(format!("Extract names are snake_case (got '{name}').")));
            }
        }
        if let Step::Wait { ms: Some(ms), .. } = s {
            if *ms > 15_000 {
                return Err(bad("Waits are capped at 15 s.".into()));
            }
        }
    }
    Ok(domain)
}

fn placeholders(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(a) = rest.find("{{") {
        let Some(b) = rest[a + 2..].find("}}") else {
            break;
        };
        out.push(rest[a + 2..a + 2 + b].trim().to_string());
        rest = &rest[a + 2 + b + 2..];
    }
    out
}

/// Fill `{{param}}` placeholders. URL contexts percent-encode the value.
pub fn substitute(s: &str, inputs: &HashMap<String, String>, url: bool) -> Result<String, String> {
    let mut out = s.to_string();
    for p in placeholders(s) {
        let v = inputs
            .get(&p)
            .ok_or_else(|| format!("Missing input '{p}'."))?;
        if v.len() > 500 {
            return Err(format!("Input '{p}' is too long."));
        }
        let val = if url { url_encode(v) } else { v.clone() };
        out = out
            .replace(&format!("{{{{{p}}}}}"), &val)
            .replace(&format!("{{{{ {p} }}}}"), &val);
    }
    Ok(out)
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl RealmStore {
    pub fn save_recipe(
        &self,
        realm_id: &str,
        name: &str,
        description: &str,
        input_schema: &Value,
        steps: &[Step],
    ) -> Result<Recipe, RealmError> {
        if !valid_tool_name(name) {
            return Err(RealmError::Invalid(
                "Recipe names are snake_case, 2–40 characters (e.g. ebay_sold_prices).".into(),
            ));
        }
        let domain = validate_steps(steps)?;
        self.get(realm_id)?;
        let steps_json =
            serde_json::to_string(steps).map_err(|e| RealmError::Invalid(e.to_string()))?;
        let schema = if input_schema.is_object() {
            input_schema.clone()
        } else {
            json!({ "type": "object", "properties": {} })
        };
        self.db().execute(
            "INSERT INTO ghost_tab_recipes (realm_id, name, description, site_domain, input_schema_json, steps_json, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(realm_id, name) DO UPDATE SET description=excluded.description, site_domain=excluded.site_domain,
               input_schema_json=excluded.input_schema_json, steps_json=excluded.steps_json, version=version+1, updated_at=excluded.updated_at",
            params![realm_id, name, description.chars().take(500).collect::<String>(), domain, schema.to_string(), steps_json, now_ms()],
        )?;
        self.recipe(realm_id, name)?
            .ok_or_else(|| RealmError::NotFound(name.into()))
    }

    pub fn recipe(&self, realm_id: &str, name: &str) -> Result<Option<Recipe>, RealmError> {
        Ok(self
            .db()
            .query_row(
                "SELECT id, name, description, site_domain, input_schema_json, steps_json, version, updated_at FROM ghost_tab_recipes WHERE realm_id=?1 AND name=?2",
                params![realm_id, name],
                recipe_row,
            )
            .optional()?)
    }

    pub fn recipes(&self, realm_id: &str) -> Result<Vec<Recipe>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, name, description, site_domain, input_schema_json, steps_json, version, updated_at FROM ghost_tab_recipes WHERE realm_id=?1 ORDER BY updated_at DESC",
        )?;
        let v = st
            .query_map([realm_id], recipe_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn delete_recipe(&self, realm_id: &str, name: &str) -> Result<bool, RealmError> {
        Ok(self.db().execute(
            "DELETE FROM ghost_tab_recipes WHERE realm_id=?1 AND name=?2",
            params![realm_id, name],
        )? > 0)
    }
}

fn recipe_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Recipe> {
    let schema: String = r.get(4)?;
    let steps: String = r.get(5)?;
    let steps: Vec<Step> = serde_json::from_str(&steps).unwrap_or_default();
    Ok(Recipe {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        domain: r.get(3)?,
        input_schema: serde_json::from_str(&schema).unwrap_or(json!({})),
        risk: recipe_risk(&steps),
        steps,
        version: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

// ── Running ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GhostEvent {
    pub id: String,
    pub realm_id: String,
    pub label: String,
    /// running | done | error | stopped
    pub status: &'static str,
    pub step: usize,
    pub total: usize,
    pub url: Option<String>,
    pub title: Option<String>,
    /// JPEG, base64 — the live "Peek" frame.
    pub frame: Option<String>,
    pub detail: Option<String>,
}

pub type Emit = Arc<dyn Fn(GhostEvent) + Send + Sync>;

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

const DISTILL_JS: &str = r#"(() => {
  const root = document.querySelector('article, main, [role=main]') || document.body;
  if (!root) return { title: document.title, text: '', links: [] };
  const clone = root.cloneNode(true);
  clone.querySelectorAll('script,style,noscript,svg,iframe,canvas,template,nav,footer,form[role=search]').forEach(n => n.remove());
  const text = (clone.innerText || clone.textContent || '').replace(/[ \t]+/g, ' ').replace(/\n{3,}/g, '\n\n').trim();
  const links = [...document.querySelectorAll('a[href]')]
    .map(a => ({ text: (a.innerText || '').trim().slice(0, 80), href: a.href }))
    .filter(l => l.text && /^https?:/.test(l.href)).slice(0, 40);
  return { title: document.title, text, links };
})()"#;

async fn wait_for(page: &Page, selector: &str, cancel: &CancellationToken) -> Result<(), String> {
    let expr = format!("!!document.querySelector({})", js_str(selector));
    for _ in 0..100 {
        if cancel.is_cancelled() {
            return Err("Stopped.".into());
        }
        if page.eval(&expr).await? == Value::Bool(true) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    Err(format!(
        "Never found `{selector}` on the page (15 s). The site may have changed."
    ))
}

async fn run_step(
    page: &Page,
    step: &Step,
    inputs: &HashMap<String, String>,
    out: &mut Map<String, Value>,
    cancel: &CancellationToken,
) -> Result<(), String> {
    match step {
        Step::Goto { url } => {
            let u = check_url(&substitute(url, inputs, true)?)?;
            page.navigate(u.as_str()).await?;
        }
        Step::Click { selector } => {
            let sel = substitute(selector, inputs, false)?;
            wait_for(page, &sel, cancel).await?;
            page.eval(&format!("(() => {{ const e = document.querySelector({}); e.scrollIntoView({{block:'center'}}); e.click(); return true; }})()", js_str(&sel))).await?;
            tokio::time::sleep(Duration::from_millis(250)).await;
            page.wait_ready(Duration::from_secs(15)).await?;
        }
        Step::Type { selector, text } => {
            let sel = substitute(selector, inputs, false)?;
            wait_for(page, &sel, cancel).await?;
            page.eval(&format!("(() => {{ const e = document.querySelector({}); e.focus(); if ('value' in e) e.value = ''; return true; }})()", js_str(&sel))).await?;
            page.insert_text(&substitute(text, inputs, false)?).await?;
        }
        Step::Press { key } => {
            page.press(key).await?;
            tokio::time::sleep(Duration::from_millis(250)).await;
            page.wait_ready(Duration::from_secs(15)).await?;
        }
        Step::Wait { selector, ms } => {
            if let Some(sel) = selector {
                wait_for(page, &substitute(sel, inputs, false)?, cancel).await?;
            }
            if let Some(ms) = ms {
                tokio::time::sleep(Duration::from_millis((*ms).min(15_000))).await;
            }
        }
        Step::Extract {
            name,
            selector,
            attr,
            all,
        } => {
            let sel = substitute(selector, inputs, false)?;
            let read = match attr {
                Some(a) => format!("e.getAttribute({})", js_str(a)),
                None => "(e.innerText || e.textContent || '').trim()".into(),
            };
            let expr = if *all {
                format!(
                    "[...document.querySelectorAll({})].slice(0, 200).map(e => {read})",
                    js_str(&sel)
                )
            } else {
                format!("(() => {{ const e = document.querySelector({}); return e ? {read} : null; }})()", js_str(&sel))
            };
            out.insert(name.clone(), page.eval(&expr).await?);
        }
    }
    Ok(())
}

/// Injected into pages while recording. Reports actions through a CDP binding.
pub const RECORDER_JS: &str = r#"(() => {
  if (window.__kestrelRec) return;
  window.__kestrelRec = true;
  const send = (o) => { try { window.__kestrelRecord(JSON.stringify(o)); } catch (e) {} };
  const uniq = (q) => { try { return document.querySelectorAll(q).length === 1; } catch (e) { return false; } };
  const esc = (v) => (window.CSS && CSS.escape ? CSS.escape(v) : v);
  const part = (n, withIndex) => {
    let p = n.tagName.toLowerCase();
    const cls = [...n.classList].filter((c) => !/\d{3,}|^(is-|has-|active|hover|focus|selected)/.test(c)).slice(0, 2);
    if (cls.length) p += '.' + cls.map(esc).join('.');
    if (withIndex && n.parentElement) {
      const sibs = [...n.parentElement.children].filter((c) => c.tagName === n.tagName);
      if (sibs.length > 1) p += ':nth-of-type(' + (sibs.indexOf(n) + 1) + ')';
    }
    return p;
  };
  const sel = (el) => {
    if (el.id && !/\d{4,}|^\d/.test(el.id) && uniq('#' + esc(el.id))) return '#' + esc(el.id);
    for (const a of ['data-testid', 'data-test', 'name', 'aria-label', 'placeholder', 'title']) {
      const v = el.getAttribute && el.getAttribute(a);
      if (v) { const q = el.tagName.toLowerCase() + '[' + a + '=' + JSON.stringify(v) + ']'; if (uniq(q)) return q; }
    }
    const parts = [];
    let n = el;
    while (n && n.nodeType === 1 && n !== document.body && parts.length < 6) {
      parts.unshift(part(n, true));
      const q = parts.join(' > ');
      if (uniq(q)) return q;
      n = n.parentElement;
    }
    return parts.join(' > ');
  };
  const flash = (el) => { const o = el.style.outline; el.style.outline = '2px solid #FF5500'; setTimeout(() => (el.style.outline = o), 600); };
  document.addEventListener('click', (e) => {
    const el = e.target.closest('a,button,input,select,textarea,[role=button],[onclick],label') || e.target;
    if (e.altKey) {
      e.preventDefault(); e.stopPropagation();
      const one = sel(e.target);
      const general = one.split(' > ').map((p) => p.replace(/:nth-of-type\(\d+\)$/, '')).join(' > ');
      let many = false; try { many = document.querySelectorAll(general).length > 1; } catch (err) {}
      send({ action: 'extract', selector: many ? general : one, all: many });
      flash(e.target);
      return;
    }
    if (el.matches('input:not([type=checkbox]):not([type=radio]):not([type=submit]):not([type=button]),textarea,select')) return;
    send({ action: 'click', selector: sel(el) });
  }, true);
  document.addEventListener('change', (e) => {
    const el = e.target;
    if (el.matches && el.matches('input:not([type=checkbox]):not([type=radio]),textarea')) send({ action: 'type', selector: sel(el), text: el.value });
  }, true);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target.matches && e.target.matches('input,textarea')) {
      send({ action: 'type', selector: sel(e.target), text: e.target.value });
      send({ action: 'press', key: 'Enter' });
    }
  }, true);
})()"#;

/// Injected into every Browser window page: reports a login the operator submits (the
/// page's origin, the username and password) so Kestrel can offer to save it. Top frame only.
pub const LOGIN_JS: &str = r#"(() => {
  if (window.__kestrelLoginHook || window.top !== window) return;
  window.__kestrelLoginHook = true;
  const K = '__kestrel_user';
  const userish = (el) => el && el.matches && el.matches('input[type=email],input[type=text],input[type=tel],input:not([type])') && el.value;
  const remember = (el) => { try { if (userish(el)) sessionStorage.setItem(K, el.value); } catch (e) {} };
  let lastSent = '';
  const report = (scope) => {
    const root = scope || document;
    const pws = [...root.querySelectorAll('input[type=password]')].filter((p) => p.value);
    if (!pws.length) return;
    const pw = pws[pws.length - 1];
    const all = [...(pw.form || document).querySelectorAll('input')];
    let user = '';
    const named = all.find((i) => /username|email/i.test(i.autocomplete || '') && i.value);
    if (named) user = named.value;
    else {
      const before = all.slice(0, all.indexOf(pw)).filter(userish);
      if (before.length) user = before[before.length - 1].value;
    }
    if (!user) { try { user = sessionStorage.getItem(K) || ''; } catch (e) {} }
    const key = location.origin + '|' + user + '|' + pw.value.length;
    if (key === lastSent) return;
    lastSent = key;
    try { window.__kestrelLogin(JSON.stringify({ url: location.href, username: user, password: pw.value })); } catch (e) {}
  };
  document.addEventListener('change', (e) => remember(e.target), true);
  document.addEventListener('submit', (e) => report(e.target), true);
  document.addEventListener('keydown', (e) => {
    remember(e.target);
    if (e.key === 'Enter' && e.target.matches && e.target.matches('input')) report(e.target.form);
  }, true);
  document.addEventListener('click', (e) => {
    const b = e.target.closest && e.target.closest('button,input[type=submit],[role=button]');
    if (b) report(b.form);
  }, true);
})()"#;

/// Parse one recorder message into a step (extract names are numbered later).
pub fn parse_recorded(payload: &str) -> Option<Step> {
    let v: Value = serde_json::from_str(payload).ok()?;
    let sel = v
        .get("selector")
        .and_then(Value::as_str)
        .map(|s| s.chars().take(300).collect::<String>());
    match v.get("action")?.as_str()? {
        "click" => Some(Step::Click { selector: sel? }),
        "type" => Some(Step::Type {
            selector: sel?,
            text: v.get("text")?.as_str()?.chars().take(500).collect(),
        }),
        "press" => Some(Step::Press {
            key: "Enter".into(),
        }),
        "extract" => Some(Step::Extract {
            name: String::new(),
            selector: sel?,
            attr: None,
            all: v.get("all").and_then(Value::as_bool).unwrap_or(false),
        }),
        _ => None,
    }
}

/// Append a recorded step, merging noise (repeated typing into the same field).
pub fn push_recorded(steps: &mut Vec<Step>, step: Step) {
    if steps.len() >= MAX_STEPS {
        return;
    }
    let step = match step {
        Step::Extract {
            selector,
            attr,
            all,
            ..
        } => {
            let n = steps
                .iter()
                .filter(|s| matches!(s, Step::Extract { .. }))
                .count()
                + 1;
            Step::Extract {
                name: format!("field_{n}"),
                selector,
                attr,
                all,
            }
        }
        other => other,
    };
    if let (Some(Step::Type { selector: a, .. }), Step::Type { selector: b, .. }) =
        (steps.last(), &step)
    {
        if a == b {
            steps.pop();
        }
    }
    steps.push(step);
}

/// One frame of [`GhostManager::screencast`].
#[derive(Debug, Clone, Serialize)]
pub struct LiveFrame {
    /// JPEG, base64.
    pub frame: String,
    /// The page's address (kept up to date as it navigates).
    pub url: String,
    /// The page's viewport in CSS pixels (taps use these).
    pub width: u32,
    pub height: u32,
    /// The page's title (so the viewer can say when a site's bot check is up).
    pub title: String,
}

/// What the remote viewer shows: the current page as a JPEG plus where it is.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFrame {
    /// JPEG, base64.
    pub frame: String,
    pub url: String,
    pub title: String,
    /// The page's viewport in CSS pixels: taps are sent in these coordinates.
    pub width: u32,
    pub height: u32,
}

/// One step the agent takes in the Browser window they're watching (see `live_act`).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum LiveAct {
    Go {
        url: String,
    },
    Click {
        n: u32,
    },
    Type {
        n: u32,
        text: String,
        #[serde(default)]
        submit: bool,
    },
    Key {
        key: String,
    },
    Scroll {
        #[serde(default = "yes")]
        down: bool,
    },
    Back,
}

fn yes() -> bool {
    true
}

/// Numbers every control on screen (data-k-n) and returns what's there. Runs in the page.
const LIVE_LOOK_JS: &str = r#"(() => {
  const sel = 'a[href],button,input,select,textarea,summary,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=radio],[role=option],[role=switch],[role=combobox],[role=searchbox],[contenteditable=true],[onclick]';
  document.querySelectorAll('[data-k-n]').forEach(e => e.removeAttribute('data-k-n'));
  const items = []; let n = 0;
  for (const e of document.querySelectorAll(sel)) {
    if (items.length >= 90) break;
    const r = e.getBoundingClientRect();
    if (r.width < 3 || r.height < 3 || r.bottom < 0 || r.top > innerHeight * 1.5 || r.right < 0 || r.left > innerWidth) continue;
    const st = getComputedStyle(e);
    if (st.visibility === 'hidden' || st.display === 'none' || st.opacity === '0') continue;
    if (e.type === 'hidden') continue;
    const t = (s) => (s || '').replace(/\s+/g, ' ').trim();
    let label = t(e.getAttribute('aria-label')) || t(e.innerText) || t(e.placeholder) || t(e.title) || t(e.getAttribute('alt')) || (e.tagName === 'INPUT' && e.type !== 'password' ? t(e.value) : '');
    if (!label && e.id) { const l = document.querySelector('label[for="' + CSS.escape(e.id) + '"]'); if (l) label = t(l.innerText); }
    if (!label) { const img = e.querySelector('img[alt],svg[aria-label]'); if (img) label = t(img.getAttribute('alt') || img.getAttribute('aria-label')); }
    n += 1; e.setAttribute('data-k-n', String(n));
    const tag = e.tagName.toLowerCase();
    const kind = e.getAttribute('role') || (tag === 'input' ? 'input:' + (e.type || 'text') : tag === 'a' ? 'link' : tag);
    const it = { n, kind, label: label.slice(0, 80) };
    if ((tag === 'input' || tag === 'textarea') && e.type !== 'password' && e.value) it.value = String(e.value).slice(0, 60);
    if (tag === 'a') { try { it.to = new URL(e.href).host; } catch (_) {} }
    if (r.top > innerHeight) it.below = true;
    items.push(it);
  }
  const text = (document.body ? document.body.innerText : '').replace(/\n{2,}/g, '\n').slice(0, 1500);
  // The page's headings, even ones drawn as a logo or hidden from view: "what's the heading?"
  // is answered from these, not guessed from the body text.
  const headings = [...document.querySelectorAll('h1, h2, [role="heading"]')]
    .map(h => (h.tagName === 'H1' ? '# ' : '## ') + (h.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 120))
    .filter(h => h.length > 3).slice(0, 12);
  return { url: location.href, title: document.title, headings, text, items };
})()"#;

/// Scrolls control `n` into view, outlines it on their screen for a moment, and returns
/// where to press. Refuses password and card fields (saved logins and cards fill those).
async fn live_target(page: &Page, n: u32, typing: bool) -> Result<(f64, f64), String> {
    let js = format!(
        r#"(async () => {{
  const e = document.querySelector('[data-k-n="{n}"]');
  if (!e) return {{ gone: true }};
  const ac = (e.getAttribute('autocomplete') || '').toLowerCase();
  if (e.type === 'password' || ac.startsWith('cc-') || /card.?number|cvc|cvv/i.test(e.name || '')) return {{ secret: true }};
  e.scrollIntoView({{ block: 'center', inline: 'center' }});
  await new Promise(r => setTimeout(r, 120));
  const r = e.getBoundingClientRect();
  const o = document.createElement('div');
  o.setAttribute('data-k-mark', '');
  Object.assign(o.style, {{ position: 'fixed', left: (r.left - 4) + 'px', top: (r.top - 4) + 'px', width: (r.width + 8) + 'px', height: (r.height + 8) + 'px', border: '3px solid #ff5500', borderRadius: '8px', boxShadow: '0 0 0 4px rgba(255,85,0,.25)', pointerEvents: 'none', zIndex: 2147483647, transition: 'opacity .3s' }});
  document.documentElement.appendChild(o);
  setTimeout(() => {{ o.style.opacity = '0'; setTimeout(() => o.remove(), 350); }}, 650);
  await new Promise(r => setTimeout(r, 220));
  return {{ x: r.left + r.width / 2, y: r.top + r.height / 2, editable: e.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName) }};
}})()"#
    );
    let v = page.eval(&js).await?;
    if v.get("gone").is_some() {
        return Err(format!("Control {n} isn't on the page any more. Look again (browser_look) and use the new numbers."));
    }
    if v.get("secret").is_some() {
        return Err("That's a password or card field. Kestrel never types those: use fill_saved_login or fill_saved_card, which fill them without you seeing them.".into());
    }
    if typing && v.get("editable").and_then(Value::as_bool) == Some(false) {
        return Err(format!(
            "Control {n} isn't a text field. Look again and pick the box to type in."
        ));
    }
    let x = v
        .get("x")
        .and_then(Value::as_f64)
        .ok_or("Couldn't find it on screen.")?;
    let y = v
        .get("y")
        .and_then(Value::as_f64)
        .ok_or("Couldn't find it on screen.")?;
    Ok((x, y))
}

/// A click or submit on a control named like this sends, pays, buys or deletes something:
/// it always asks first, whatever the dial says.
pub fn live_label_is_risky(label: &str) -> bool {
    let l = label.to_lowercase();
    const WORDS: [&str; 30] = [
        "send",
        "pay",
        "buy",
        "purchase",
        "order",
        "checkout",
        "check out",
        "subscribe",
        "delete",
        "remove",
        "post",
        "publish",
        "tweet",
        "reply",
        "submit",
        "transfer",
        "confirm",
        "donate",
        "book now",
        "reserve",
        "sign up",
        "register",
        "unsubscribe",
        "cancel subscription",
        "cancel order",
        "share",
        "invite",
        "withdraw",
        "deposit",
        "place",
    ];
    WORDS.iter().any(|w| {
        l.match_indices(w).any(|(at, _)| {
            let before = l[..at].chars().last();
            let after = l[at + w.len()..].chars().next();
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
        })
    })
}

/// One operator input for a remote browser window.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RemoteInput {
    Click {
        x: f64,
        y: f64,
    },
    Type {
        text: String,
    },
    Key {
        key: String,
    },
    Scroll {
        dy: f64,
    },
    Back,
    Forward,
    Navigate {
        url: String,
    },
    /// Fit the page to the viewer's window (CSS pixels), so it fills it instead of letterboxing.
    Resize {
        width: u32,
        height: u32,
        /// The viewer's pixel density (2 on an iPad), so text is sharp there. 1 if not sent.
        #[serde(default)]
        scale: Option<f64>,
    },
}

struct Recording {
    browser: Arc<Browser>,
    page: Page,
    /// Bumped by every new live viewer: only the newest may stop Chrome's screencast, or an
    /// old viewer going away would freeze the one that replaced it.
    viewers: Arc<std::sync::atomic::AtomicU64>,
    /// Recording a recipe (vs. a plain browsing / sign-in window).
    record: bool,
    steps: Arc<Mutex<Vec<Step>>>,
    task: tokio::task::JoinHandle<()>,
}

struct Session {
    realm_id: String,
    cancel: CancellationToken,
}

/// Owns one browser per realm (lazy) and the running Ghost-Tabs.
pub struct GhostManager {
    profiles: PathBuf,
    browsers: tokio::sync::Mutex<HashMap<String, Arc<Browser>>>,
    sessions: Mutex<HashMap<String, Session>>,
    emit: Emit,
    next: std::sync::atomic::AtomicU64,
    recordings: tokio::sync::Mutex<HashMap<String, Recording>>,
    /// An account that doesn't own the server: public internet only, few at once, closed
    /// when idle.
    shared: bool,
    last_used: std::sync::Mutex<HashMap<String, std::time::Instant>>,
    /// What the agent last saw in each realm's Browser window (number → label), so a click
    /// on "Place order" is judged by its label before it runs.
    live_labels: std::sync::Mutex<HashMap<String, HashMap<u32, String>>>,
    /// A login the operator just typed into a realm's Browser window, waiting for
    /// "Save password?" — kept here, never sent to the UI.
    offers: Arc<Mutex<HashMap<String, LoginOffer>>>,
}

/// A sign-in the operator typed into the Browser, held until they answer "Save password?".
#[derive(Clone)]
pub struct LoginOffer {
    /// The page's origin, e.g. `https://github.com`.
    pub site: String,
    pub username: String,
    pub password: zeroize::Zeroizing<String>,
}

/// Parse what the page's login hook reported. Only http(s) pages, sane sizes.
pub fn parse_login(payload: &str) -> Option<LoginOffer> {
    let v: Value = serde_json::from_str(payload).ok()?;
    let url = reqwest::Url::parse(v.get("url")?.as_str()?).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return None;
    }
    let password = v.get("password")?.as_str()?;
    let username = v
        .get("username")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if password.is_empty() || password.len() > 512 || username.len() > 256 {
        return None;
    }
    Some(LoginOffer {
        site: url.origin().ascii_serialization(),
        username: username.to_string(),
        password: zeroize::Zeroizing::new(password.to_string()),
    })
}

impl GhostManager {
    pub fn new(profiles: PathBuf, emit: Emit) -> Self {
        Self {
            profiles,
            browsers: Default::default(),
            sessions: Default::default(),
            emit,
            next: Default::default(),
            recordings: Default::default(),
            shared: false,
            last_used: Default::default(),
            live_labels: Default::default(),
            offers: Default::default(),
        }
    }

    /// The login waiting for "Save password?" in this realm's Browser window.
    pub fn login_offer(&self, realm_id: &str) -> Option<LoginOffer> {
        self.offers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(realm_id)
            .cloned()
    }

    /// Forget it (saved or dismissed).
    pub fn take_login_offer(&self, realm_id: &str) -> Option<LoginOffer> {
        self.offers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(realm_id)
    }

    /// For an account that doesn't own the server (see `Browser::launch_as`).
    pub fn new_shared(profiles: PathBuf, emit: Emit) -> Self {
        Self {
            shared: true,
            ..Self::new(profiles, emit)
        }
    }

    fn touch(&self, realm_id: &str) {
        self.last_used
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(realm_id.to_string(), std::time::Instant::now());
    }

    /// Closes browsers nobody has used for `idle` (no running tab, no one watching a
    /// window), so a shared server's memory goes back to the accounts using it.
    pub async fn close_idle(&self, idle: std::time::Duration) {
        let stale: Vec<String> = {
            let used = self.last_used.lock().unwrap_or_else(|p| p.into_inner());
            used.iter()
                .filter(|(_, t)| t.elapsed() > idle)
                .map(|(r, _)| r.clone())
                .collect()
        };
        for realm in stale {
            if self.lock().values().any(|s| s.realm_id == realm) {
                continue;
            }
            if let Some(b) = self.browsers.lock().await.remove(&realm) {
                b.shutdown().await;
            }
            if let Some(r) = self.recordings.lock().await.remove(&realm) {
                r.browser.shutdown().await;
            }
            self.last_used
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&realm);
        }
    }

    pub fn browser_path() -> Option<String> {
        find_browser().map(|p| p.display().to_string())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn profile(&self, realm_id: &str) -> PathBuf {
        let safe: String = realm_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        self.profiles.join(safe)
    }

    async fn browser(&self, realm_id: &str) -> Result<Arc<Browser>, String> {
        self.touch(realm_id);
        if let Some(rec) = self.recordings.lock().await.get(realm_id) {
            // An open Browser window shares its browser: background tabs open next to it,
            // with the same signed-in sessions. Only a recipe recording needs it alone.
            if rec.record {
                return Err(
                    "A recording is running for this realm — finish it in Ghost-Tab Studio first."
                        .into(),
                );
            }
            if rec.browser.is_alive().await {
                return Ok(rec.browser.clone());
            }
        }
        let mut map = self.browsers.lock().await;
        if let Some(b) = map.get(realm_id) {
            if b.is_alive().await {
                return Ok(b.clone());
            }
        }
        let exe = find_browser().ok_or(
            "Ghost-Tabs need Chrome, Edge, Chromium or Brave installed. Install one (or set KESTREL_BROWSER to its path) and try again.",
        )?;
        let b = Browser::launch_as(&exe, &self.profile(realm_id), true, self.shared).await?;
        map.insert(realm_id.to_string(), b.clone());
        Ok(b)
    }

    /// Open a visible browser window on this realm's profile — to sign in to
    /// sites (cookies are kept for background runs) and, optionally, to record
    /// a recipe by doing the task once.
    pub async fn open_window(
        &self,
        realm_id: &str,
        url: &str,
        record: bool,
        headless: bool,
    ) -> Result<(), String> {
        let u = check_url(url)?;
        self.open_window_unchecked(realm_id, u.as_str(), record, headless)
            .await
    }

    async fn open_window_unchecked(
        &self,
        realm_id: &str,
        url: &str,
        record: bool,
        headless: bool,
    ) -> Result<(), String> {
        self.touch(realm_id);
        let mut recs = self.recordings.lock().await;
        if recs.contains_key(realm_id) {
            return Err("A sign-in or recording window is already open for this realm.".into());
        }
        // One browser per profile: park the background browser for this realm.
        if let Some(b) = self.browsers.lock().await.remove(realm_id) {
            b.shutdown().await;
        }
        let exe =
            find_browser().ok_or("Ghost-Tabs need Chrome, Edge, Chromium or Brave installed.")?;
        let browser =
            Browser::launch_as(&exe, &self.profile(realm_id), headless, self.shared).await?;
        let page = browser.first_page().await?;
        let steps = Arc::new(Mutex::new(vec![Step::Goto {
            url: url.to_string(),
        }]));
        if record {
            page.cmd("Runtime.enable", json!({})).await?;
            page.cmd("Runtime.addBinding", json!({ "name": "__kestrelRecord" }))
                .await?;
            page.cmd(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({ "source": RECORDER_JS }),
            )
            .await?;
        }
        // Every window notices logins the operator types, to offer "Save password?".
        page.cmd("Runtime.enable", json!({})).await?;
        page.cmd("Runtime.addBinding", json!({ "name": "__kestrelLogin" }))
            .await?;
        page.cmd(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({ "source": LOGIN_JS }),
        )
        .await?;
        let mut events = browser.subscribe();
        page.navigate(url).await?;
        let session = page.session().to_string();
        let (emit, realm, steps2) = (self.emit.clone(), realm_id.to_string(), steps.clone());
        let offers = self.offers.clone();
        let realm_key = realm_id.to_string();
        let label = if record {
            "Recording"
        } else {
            "Sign-in window"
        };
        let ev = move |status: &'static str, list: &[Step]| GhostEvent {
            id: format!("rec_{realm}"),
            realm_id: realm.clone(),
            label: label.into(),
            status,
            step: list.len(),
            total: 0,
            url: None,
            title: None,
            frame: None,
            detail: serde_json::to_string(list).ok(),
        };
        emit(ev(
            "running",
            &steps.lock().unwrap_or_else(|p| p.into_inner()),
        ));
        let task = tokio::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(e)
                        if e.method == "Runtime.bindingCalled"
                            && e.session.as_deref() == Some(session.as_str())
                            && e.params.get("name").and_then(Value::as_str)
                                == Some("__kestrelLogin") =>
                    {
                        let Some(offer) = e
                            .params
                            .get("payload")
                            .and_then(Value::as_str)
                            .and_then(parse_login)
                        else {
                            continue;
                        };
                        let (site, user) = (offer.site.clone(), offer.username.clone());
                        offers
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .insert(realm_key.clone(), offer);
                        emit(GhostEvent {
                            id: format!("login_{realm_key}"),
                            realm_id: realm_key.clone(),
                            label: "Save password".into(),
                            status: "offer",
                            step: 0,
                            total: 0,
                            url: Some(site),
                            title: Some(user),
                            frame: None,
                            detail: None,
                        });
                    }
                    Ok(e)
                        if e.method == "Runtime.bindingCalled"
                            && e.session.as_deref() == Some(session.as_str()) =>
                    {
                        if let Some(step) = e
                            .params
                            .get("payload")
                            .and_then(Value::as_str)
                            .and_then(parse_recorded)
                        {
                            let list = {
                                let mut g = steps2.lock().unwrap_or_else(|p| p.into_inner());
                                push_recorded(&mut g, step);
                                g.clone()
                            };
                            emit(ev("running", &list));
                        }
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => {
                        // The window was closed by the operator.
                        let list = steps2.lock().unwrap_or_else(|p| p.into_inner()).clone();
                        emit(ev("done", &list));
                        break;
                    }
                }
            }
        });
        recs.insert(
            realm_id.to_string(),
            Recording {
                browser,
                page,
                viewers: Arc::default(),
                record,
                steps,
                task,
            },
        );
        Ok(())
    }

    /// Close the window; returns what was recorded (just the goto for sign-in windows).
    pub async fn close_window(&self, realm_id: &str) -> Result<Vec<Step>, String> {
        let rec = self
            .recordings
            .lock()
            .await
            .remove(realm_id)
            .ok_or("No sign-in or recording window is open for this realm.")?;
        rec.task.abort();
        self.take_login_offer(realm_id);
        rec.page.close().await;
        rec.browser.shutdown().await;
        let steps = rec.steps.lock().unwrap_or_else(|p| p.into_inner()).clone();
        (self.emit)(GhostEvent {
            id: format!("rec_{realm_id}"),
            realm_id: realm_id.into(),
            label: "Recording".into(),
            status: "done",
            step: steps.len(),
            total: 0,
            url: None,
            title: None,
            frame: None,
            detail: serde_json::to_string(&steps).ok(),
        });
        Ok(steps)
    }

    pub fn active(&self) -> usize {
        self.lock().len()
    }

    /// A snapshot of the open sign-in/recording window, for remote control when the
    /// browser runs on a server (headless) and the operator is on a phone or tablet.
    pub async fn remote_frame(&self, realm_id: &str) -> Result<RemoteFrame, String> {
        self.touch(realm_id);
        let recs = self.recordings.lock().await;
        let rec = recs
            .get(realm_id)
            .ok_or("No sign-in or recording window is open for this realm.")?;
        let page = &rec.page;
        let info = page
            .eval("({u: location.href, t: document.title, w: innerWidth, h: innerHeight})")
            .await
            .unwrap_or(Value::Null);
        Ok(RemoteFrame {
            frame: page.screenshot_jpeg().await?,
            url: info.get("u").and_then(Value::as_str).unwrap_or("").into(),
            title: info.get("t").and_then(Value::as_str).unwrap_or("").into(),
            width: info.get("w").and_then(Value::as_u64).unwrap_or(1280) as u32,
            height: info.get("h").and_then(Value::as_u64).unwrap_or(800) as u32,
        })
    }

    /// Live view of the open Browser window: Chrome pushes a JPEG whenever the page changes
    /// (its screencast), at most ~`max_fps` a second. The stream ends when the receiver is
    /// dropped or the window closes. Frames carry the page's CSS size for taps.
    pub async fn screencast(
        &self,
        realm_id: &str,
        max_fps: u32,
    ) -> Result<tokio::sync::mpsc::Receiver<LiveFrame>, String> {
        let (page, viewers) = {
            let recs = self.recordings.lock().await;
            let r = recs
                .get(realm_id)
                .ok_or("No sign-in or recording window is open for this realm.")?;
            (r.page.clone(), r.viewers.clone())
        };
        // A new viewer (a reload, a second device) takes over: the earlier stream stops at its
        // next event. Chrome runs one screencast per page, so restart it rather than fail with
        // "already active" — that locked the live view out for good (audit).
        let me = viewers.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let mut events = page.subscribe();
        let _ = page.cmd("Page.stopScreencast", json!({})).await;
        // The live view scrolls by wheel and swipe, so the page's own grey scrollbar is only
        // noise in the frame (an OS has no default scrollbars). Best effort: older Chrome lacks it.
        let _ = page
            .cmd("Emulation.setScrollbarsHidden", json!({ "hidden": true }))
            .await;
        page.cmd(
            "Page.startScreencast",
            json!({ "format": "jpeg", "quality": 80, "maxWidth": 2560, "maxHeight": 2560, "everyNthFrame": 1 }),
        )
        .await?;
        let mut url = page
            .eval("location.href")
            .await
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        let (tx, rx) = tokio::sync::mpsc::channel::<LiveFrame>(2);
        let gap = Duration::from_millis(1000 / u64::from(max_fps.clamp(1, 30)));
        tokio::spawn(async move {
            let mut last = tokio::time::Instant::now() - gap;
            let mut title = String::new();
            let mut title_at = tokio::time::Instant::now() - Duration::from_secs(10);
            // Chrome's screencast is always 1 pixel per CSS pixel, so on a sharp screen (an
            // iPad, a Retina Mac) text came out soft. Once the page stops changing, send one
            // full-density picture; the last frame of a burst (skipped by the rate limit) is
            // never lost either. `(css width, css height)` of the newest frame.
            let mut settle: Option<(tokio::time::Instant, u32, u32)> = None;
            // A page that never stops changing (an animation, a blinking cursor) would only
            // ever get 1× frames: after 1.5 s of steady change, send full-density pictures
            // (~6 a second) instead. Scrolling and typing are shorter and stay at full speed.
            let mut burst_start = tokio::time::Instant::now();
            let mut last_frame = tokio::time::Instant::now() - Duration::from_secs(10);
            let mut last_sharp = tokio::time::Instant::now() - Duration::from_secs(10);
            loop {
                let wait = settle
                    .map(|(at, _, _)| at.saturating_duration_since(tokio::time::Instant::now()))
                    .unwrap_or(Duration::from_secs(20));
                let ev = match tokio::time::timeout(wait, events.recv()).await {
                    Ok(Ok(ev)) => ev,
                    Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => continue,
                    Ok(Err(_)) => break, // browser gone
                    Err(_) => {
                        if let Some((_, width, height)) = settle.take() {
                            if let Ok(frame) = page.screenshot_sharp().await {
                                let f = LiveFrame {
                                    frame,
                                    url: url.clone(),
                                    width,
                                    height,
                                    title: title.clone(),
                                };
                                // The resting picture must arrive: wait for room, briefly.
                                match tokio::time::timeout(Duration::from_millis(500), tx.send(f))
                                    .await
                                {
                                    Ok(Err(_)) => break, // viewer gone
                                    _ => last_sharp = tokio::time::Instant::now(),
                                }
                            }
                            continue;
                        }
                        // Nothing changed for a while: is anyone still watching?
                        if tx.is_closed() {
                            break;
                        }
                        continue;
                    }
                };
                if viewers.load(std::sync::atomic::Ordering::SeqCst) != me {
                    return; // a newer viewer owns the screencast now
                }
                if ev.session.as_deref() != Some(page.session()) {
                    continue;
                }
                if ev.method == "Page.frameNavigated" {
                    let f = &ev.params["frame"];
                    if f.get("parentId").is_none() {
                        if let Some(u) = f.get("url").and_then(Value::as_str) {
                            url = u.to_string();
                        }
                    }
                    continue;
                }
                if ev.method != "Page.screencastFrame" {
                    continue;
                }
                let p = &ev.params;
                if let Some(id) = p.get("sessionId").and_then(Value::as_i64) {
                    // Chrome sends the next frame only after this ack.
                    let _ = page
                        .cmd("Page.screencastFrameAck", json!({ "sessionId": id }))
                        .await;
                }
                let meta = p.get("metadata");
                let num = |k: &str| {
                    meta.and_then(|m| m.get(k))
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0)
                };
                let (width, height) = (
                    num("deviceWidth").round() as u32,
                    num("deviceHeight").round() as u32,
                );
                settle = Some((
                    tokio::time::Instant::now() + Duration::from_millis(160),
                    width,
                    height,
                ));
                if last_frame.elapsed() > Duration::from_millis(300) {
                    burst_start = tokio::time::Instant::now();
                }
                last_frame = tokio::time::Instant::now();
                if last.elapsed() < gap {
                    continue;
                }
                let steady = burst_start.elapsed() > Duration::from_millis(1500);
                if steady && last_sharp.elapsed() < Duration::from_millis(160) {
                    continue;
                }
                last = tokio::time::Instant::now();
                if title_at.elapsed() > Duration::from_secs(2) {
                    title_at = tokio::time::Instant::now();
                    if let Ok(v) = page
                        .cmd(
                            "Runtime.evaluate",
                            json!({ "expression": "document.title", "returnByValue": true }),
                        )
                        .await
                    {
                        title = v["result"]["value"]
                            .as_str()
                            .unwrap_or("")
                            .chars()
                            .take(200)
                            .collect();
                    }
                }
                let sharp = if steady {
                    page.screenshot_sharp().await.ok()
                } else {
                    None
                };
                if sharp.is_some() {
                    last_sharp = tokio::time::Instant::now();
                }
                let frame = LiveFrame {
                    frame: sharp.unwrap_or_else(|| {
                        p.get("data")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    }),
                    url: url.clone(),
                    width,
                    height,
                    title: title.clone(),
                };
                match tx.try_send(frame) {
                    Ok(()) => {}
                    Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {} // viewer behind: skip
                    Err(_) => break,                                           // viewer gone
                }
            }
            if viewers.load(std::sync::atomic::Ordering::SeqCst) == me {
                let _ = page.cmd("Page.stopScreencast", json!({})).await;
            }
        });
        Ok(rx)
    }

    /// The address of the open Browser / sign-in window, if one is open.
    pub async fn window_url(&self, realm_id: &str) -> Option<String> {
        let recs = self.recordings.lock().await;
        let page = &recs.get(realm_id)?.page;
        page.eval("location.href")
            .await
            .ok()?
            .as_str()
            .map(str::to_string)
    }

    /// Type a saved login into the open window's page. Only on the login's own site
    /// ([`crate::wallet::site_matches`]), never while recording (the recipe would keep the
    /// password), and the values go straight from Rust into the page's fields.
    /// Returns the site's host and what was filled ("username", "password").
    pub async fn fill_login(
        &self,
        realm_id: &str,
        saved_site: &str,
        username: &str,
        password: &str,
    ) -> Result<(String, Vec<String>), String> {
        let recs = self.recordings.lock().await;
        let rec = recs
            .get(realm_id)
            .ok_or("Open the site in the Browser first, then fill.")?;
        if rec.record {
            return Err(
                "Stop recording before filling a saved password — the recipe would keep it.".into(),
            );
        }
        let href = rec
            .page
            .eval("location.href")
            .await?
            .as_str()
            .unwrap_or("")
            .to_string();
        if !crate::wallet::site_matches(saved_site, &href) {
            return Err(format!(
                "This login is for {saved_site}, but the page is {}. Kestrel only fills a password on its own site.",
                reqwest::Url::parse(&href).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or(href)
            ));
        }
        let call = format!(
            "({FILL_LOGIN_JS})({}, {})",
            serde_json::to_string(username).unwrap_or_default(),
            serde_json::to_string(password).unwrap_or_default()
        );
        let call = zeroize::Zeroizing::new(call);
        let filled: Vec<String> =
            serde_json::from_value(rec.page.eval(&call).await?).unwrap_or_default();
        if filled.is_empty() {
            return Err("There's no sign-in field on this page yet. Open the site's sign-in page, then fill.".into());
        }
        let host = reqwest::Url::parse(&href)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();
        Ok((host, filled))
    }

    /// Type a two-step code from a saved login into the page's code field (one box, or six
    /// one-digit boxes). Only on the login's own site, like the password.
    pub async fn fill_code(
        &self,
        realm_id: &str,
        saved_site: &str,
        code: &str,
    ) -> Result<String, String> {
        let recs = self.recordings.lock().await;
        let rec = recs
            .get(realm_id)
            .ok_or("Open the site in the Browser first, then fill.")?;
        if rec.record {
            return Err("Stop recording before filling a code — the recipe would keep it.".into());
        }
        let href = rec
            .page
            .eval("location.href")
            .await?
            .as_str()
            .unwrap_or("")
            .to_string();
        if !crate::wallet::site_matches(saved_site, &href) {
            return Err(format!(
                "This code is for {saved_site}, but the page is {}. Kestrel only fills it on its own site.",
                reqwest::Url::parse(&href).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or(href)
            ));
        }
        let call = format!(
            "({FILL_CODE_JS})({})",
            serde_json::to_string(code).unwrap_or_default()
        );
        let ok = rec.page.eval(&call).await?.as_bool().unwrap_or(false);
        if !ok {
            return Err("There's no code field on this page yet. Fill the password first; the site asks for the code next.".into());
        }
        Ok(reqwest::Url::parse(&href)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default())
    }

    /// Type a saved card into the open window's checkout. The caller has the operator's
    /// yes (a tap in the Browser, or an approved agent request). Returns the page host and
    /// the fields filled.
    pub async fn fill_card(
        &self,
        realm_id: &str,
        card: &crate::wallet::WalletSecret,
    ) -> Result<(String, Vec<String>), String> {
        let crate::wallet::WalletSecret::Card {
            name,
            number,
            exp_month,
            exp_year,
            cvc,
            zip,
        } = card
        else {
            return Err("That isn't a card.".into());
        };
        let recs = self.recordings.lock().await;
        let rec = recs
            .get(realm_id)
            .ok_or("Open the checkout page in the Browser first, then fill.")?;
        if rec.record {
            return Err("Stop recording before filling a card — the recipe would keep it.".into());
        }
        let href = rec
            .page
            .eval("location.href")
            .await?
            .as_str()
            .unwrap_or("")
            .to_string();
        if !href.starts_with("https://") {
            return Err("Cards only fill on https pages.".into());
        }
        let data = zeroize::Zeroizing::new(
            json!({
                "name": name, "number": number, "month": exp_month, "year": exp_year,
                "cvc": cvc, "zip": zip,
            })
            .to_string(),
        );
        let call = zeroize::Zeroizing::new(format!("({FILL_CARD_JS})({})", data.as_str()));
        let r = rec.page.eval(&call).await?;
        let filled: Vec<String> = r
            .get("filled")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let frames = r.get("frames").and_then(Value::as_u64).unwrap_or(0);
        let host = reqwest::Url::parse(&href)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();
        if !filled.iter().any(|f| f == "number") {
            return Err(if frames > 0 {
                "This checkout keeps the card fields in a protected frame from its payment company, which Kestrel can't type into yet. Tap the card field and use Type instead.".into()
            } else {
                "There's no card field on this page yet. Go to the payment step, then fill.".into()
            });
        }
        Ok((host, filled))
    }

    /// Send one operator input (a tap, typed text, a key, a scroll, back, or a new
    /// address) to the open window. These are real input events, so recording mode
    /// captures them as steps just like clicks in a visible window.
    pub async fn remote_input(&self, realm_id: &str, input: RemoteInput) -> Result<(), String> {
        self.touch(realm_id);
        let recs = self.recordings.lock().await;
        let page = &recs
            .get(realm_id)
            .ok_or("No sign-in or recording window is open for this realm.")?
            .page;
        match input {
            RemoteInput::Click { x, y } => {
                if !(x.is_finite() && y.is_finite()) || x < 0.0 || y < 0.0 {
                    return Err("Bad tap position.".into());
                }
                page.cmd(
                    "Input.dispatchMouseEvent",
                    json!({ "type": "mouseMoved", "x": x, "y": y }),
                )
                .await?;
                for t in ["mousePressed", "mouseReleased"] {
                    page.cmd(
                        "Input.dispatchMouseEvent",
                        json!({ "type": t, "x": x, "y": y, "button": "left", "clickCount": 1 }),
                    )
                    .await?;
                }
                Ok(())
            }
            RemoteInput::Type { text } => {
                if text.chars().count() > 2000 {
                    return Err("That's too much text to type at once.".into());
                }
                page.insert_text(&text).await
            }
            RemoteInput::Key { key } => {
                // Ctrl/⌘ shortcuts: the editing command itself, as the page's own keys would.
                let shortcut = match key.as_str() {
                    "SelectAll" => Some(("a", "KeyA", 65, "selectAll", 2)),
                    "Undo" => Some(("z", "KeyZ", 90, "undo", 2)),
                    "Redo" => Some(("z", "KeyZ", 90, "redo", 10)),
                    _ => None,
                };
                if let Some((k, code, kc, command, modifiers)) = shortcut {
                    page.cmd(
                        "Input.dispatchKeyEvent",
                        json!({ "type": "rawKeyDown", "key": k, "code": code, "windowsVirtualKeyCode": kc, "modifiers": modifiers, "commands": [command] }),
                    )
                    .await?;
                    page.cmd(
                        "Input.dispatchKeyEvent",
                        json!({ "type": "keyUp", "key": k, "code": code, "windowsVirtualKeyCode": kc, "modifiers": modifiers }),
                    )
                    .await?;
                    return Ok(());
                }
                if key == "Backspace" {
                    for t in ["keyDown", "keyUp"] {
                        page.cmd(
                            "Input.dispatchKeyEvent",
                            json!({ "type": t, "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8 }),
                        )
                        .await?;
                    }
                    Ok(())
                } else {
                    page.press(&key).await
                }
            }
            RemoteInput::Scroll { dy } => {
                let dy = dy.clamp(-4000.0, 4000.0);
                // Wheel at the middle of the page, whatever size the viewer made it.
                let mid = page
                    .eval("[innerWidth / 2, innerHeight / 2]")
                    .await
                    .ok()
                    .and_then(|v| Some((v.get(0)?.as_f64()?, v.get(1)?.as_f64()?)))
                    .unwrap_or((200.0, 200.0));
                // Where the page is now (the window, or the panel under the middle of it).
                const WHERE: &str = "(() => { let e = document.elementFromPoint(innerWidth / 2, innerHeight / 2); while (e && e !== document.body && !(e.scrollHeight > e.clientHeight + 4 && /auto|scroll/.test(getComputedStyle(e).overflowY))) e = e.parentElement; return [scrollY, e && e !== document.body ? e.scrollTop : 0]; })()";
                let before = page.eval(WHERE).await.ok();
                page.cmd(
                    "Input.dispatchMouseEvent",
                    json!({ "type": "mouseWheel", "x": mid.0, "y": mid.1, "deltaX": 0, "deltaY": dy }),
                )
                .await?;
                // Some sites ignore a synthetic wheel (review 115: Depop and Poshmark never
                // scrolled): move the page itself when the wheel didn't.
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                let after = page.eval(WHERE).await.ok();
                if before.is_some() && before == after {
                    let js = format!(
                        "(() => {{ let e = document.elementFromPoint(innerWidth / 2, innerHeight / 2); while (e && e !== document.body && !(e.scrollHeight > e.clientHeight + 4 && /auto|scroll/.test(getComputedStyle(e).overflowY))) e = e.parentElement; if (e && e !== document.body) e.scrollBy(0, {dy}); else (document.scrollingElement || document.documentElement).scrollBy(0, {dy}); return true; }})()"
                    );
                    page.eval(&js).await?;
                }
                Ok(())
            }
            RemoteInput::Resize {
                width,
                height,
                scale,
            } => {
                let (w, h) = (width.clamp(320, 2560), height.clamp(240, 1600));
                let dpr = scale.unwrap_or(1.0).clamp(1.0, 2.0);
                page.cmd(
                    "Emulation.setDeviceMetricsOverride",
                    // Narrow windows get the site's phone layout, as a phone would.
                    json!({ "width": w, "height": h, "deviceScaleFactor": dpr, "mobile": w < 600 }),
                )
                .await
                .map(|_| ())
            }
            RemoteInput::Back => page.eval("history.back()").await.map(|_| ()),
            RemoteInput::Forward => page.eval("history.forward()").await.map(|_| ()),
            RemoteInput::Navigate { url } => {
                // Back as soon as the new page starts: the live view shows it loading. Waiting
                // for "complete" held every later tap and address behind ad-heavy pages.
                let u = check_url(&url)?;
                let r = page
                    .cmd("Page.navigate", json!({ "url": u.as_str() }))
                    .await?;
                match r.get("errorText").and_then(Value::as_str) {
                    Some(err) => Err(format!("Couldn't open {u}: {err}")),
                    None => Ok(()),
                }
            }
        }
    }

    /// What the agent sees in the Browser window they're watching: the address, the title, a
    /// short piece of the visible text and every control on screen, numbered. Untrusted.
    pub async fn live_look(&self, realm_id: &str) -> Result<Value, String> {
        let page = self.live_page(realm_id).await?;
        let _ = page.wait_ready(std::time::Duration::from_secs(4)).await;
        let v = page.eval(LIVE_LOOK_JS).await?;
        let labels: HashMap<u32, String> = v
            .get("items")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|i| {
                        Some((
                            u32::try_from(i.get("n")?.as_u64()?).ok()?,
                            i.get("label")?.as_str()?.to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.live_labels
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(realm_id.to_string(), labels);
        Ok(v)
    }

    /// The label of control `n` from the last look in this realm, if any.
    pub fn live_label(&self, realm_id: &str, n: u32) -> Option<String> {
        self.live_labels
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(realm_id)?
            .get(&n)
            .cloned()
    }

    /// Waits a moment for the Browser window (open_in_browser opens it on their screen).
    async fn live_page(&self, realm_id: &str) -> Result<Page, String> {
        self.touch(realm_id);
        for _ in 0..40 {
            if let Some(r) = self.recordings.lock().await.get(realm_id) {
                return Ok(r.page.clone());
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        Err("Their Browser isn't open. Open it first with open_in_browser (the page to start on), then look again.".into())
    }

    /// One step in the Browser they're watching, then a fresh look so the next step needs no
    /// extra round trip. The control is outlined on their screen just before it's used.
    pub async fn live_act(&self, realm_id: &str, act: &LiveAct) -> Result<Value, String> {
        let page = self.live_page(realm_id).await?;
        match act {
            LiveAct::Go { url } => {
                let full = if url.contains("://") {
                    url.clone()
                } else {
                    format!("https://{}", url.trim())
                };
                let u = check_url(&full)?;
                let r = page
                    .cmd("Page.navigate", json!({ "url": u.as_str() }))
                    .await?;
                if let Some(err) = r.get("errorText").and_then(Value::as_str) {
                    return Err(format!("Couldn't open {u}: {err}"));
                }
            }
            LiveAct::Back => {
                page.eval("history.back()").await?;
            }
            LiveAct::Scroll { down } => {
                let dy = if *down { 600 } else { -600 };
                page.eval(&format!(
                    "(() => {{ let e = document.elementFromPoint(innerWidth / 2, innerHeight / 2); while (e && e !== document.body && !(e.scrollHeight > e.clientHeight + 4 && /auto|scroll/.test(getComputedStyle(e).overflowY))) e = e.parentElement; if (e && e !== document.body) e.scrollBy({{top: {dy}, behavior: 'smooth'}}); else window.scrollBy({{top: {dy}, behavior: 'smooth'}}); return true; }})()"
                ))
                .await?;
            }
            LiveAct::Key { key } => {
                const KEYS: [&str; 10] = [
                    "Enter",
                    "Tab",
                    "Escape",
                    "ArrowDown",
                    "ArrowUp",
                    "ArrowLeft",
                    "ArrowRight",
                    "Backspace",
                    "PageDown",
                    "PageUp",
                ];
                if !KEYS.contains(&key.as_str()) {
                    return Err(format!("Only these keys: {}.", KEYS.join(", ")));
                }
                page.press(key).await?;
            }
            LiveAct::Click { n } => {
                let (x, y) = live_target(&page, *n, false).await?;
                for t in ["mouseMoved", "mousePressed", "mouseReleased"] {
                    page.cmd(
                        "Input.dispatchMouseEvent",
                        json!({ "type": t, "x": x, "y": y, "button": "left", "clickCount": 1 }),
                    )
                    .await?;
                }
            }
            LiveAct::Type { n, text, submit } => {
                if text.chars().count() > 2000 {
                    return Err("That's too much text to type at once.".into());
                }
                let (x, y) = live_target(&page, *n, true).await?;
                for t in ["mouseMoved", "mousePressed", "mouseReleased"] {
                    page.cmd(
                        "Input.dispatchMouseEvent",
                        json!({ "type": t, "x": x, "y": y, "button": "left", "clickCount": 1 }),
                    )
                    .await?;
                }
                // Replace what's there: select it all first.
                page.eval("(() => { const e = document.activeElement; if (e && 'select' in e) e.select(); else document.execCommand('selectAll'); return true; })()").await?;
                page.insert_text(text).await?;
                if *submit {
                    page.press("Enter").await?;
                }
            }
        }
        // Let the page react (a new page, a menu opening) before looking again.
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        self.live_look(realm_id).await
    }

    /// True when this realm has a sign-in or recording window open.
    pub async fn has_window(&self, realm_id: &str) -> bool {
        self.recordings.lock().await.contains_key(realm_id)
    }

    pub fn stop(&self, id: &str) -> bool {
        self.lock().get(id).map(|s| s.cancel.cancel()).is_some()
    }

    /// Kill Switch: stop every Ghost-Tab and close every browser.
    pub async fn stop_all(&self) -> usize {
        let n = {
            let map = self.lock();
            map.values().for_each(|s| s.cancel.cancel());
            map.len()
        };
        for (_, b) in self.browsers.lock().await.drain() {
            b.shutdown().await;
        }
        for (_, r) in self.recordings.lock().await.drain() {
            r.task.abort();
            r.browser.shutdown().await;
        }
        n
    }

    fn begin(
        &self,
        realm_id: &str,
        parent: Option<&CancellationToken>,
    ) -> Result<(String, CancellationToken), String> {
        let mut map = self.lock();
        if map.len() >= MAX_CONCURRENT {
            return Err(format!(
                "{MAX_CONCURRENT} Ghost-Tabs are already running — stop one first."
            ));
        }
        let id = format!(
            "gt_{}",
            self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
        );
        let cancel = parent.map(|p| p.child_token()).unwrap_or_default();
        map.insert(
            id.clone(),
            Session {
                realm_id: realm_id.to_string(),
                cancel: cancel.clone(),
            },
        );
        Ok((id, cancel))
    }

    fn end(&self, id: &str) {
        self.lock().remove(id);
    }

    pub fn running_realms(&self) -> Vec<String> {
        self.lock().values().map(|s| s.realm_id.clone()).collect()
    }

    async fn frame(&self, page: &Page, ev: GhostEvent) {
        let url = page
            .eval("location.href")
            .await
            .ok()
            .and_then(|v| v.as_str().map(str::to_string));
        let title = page
            .eval("document.title")
            .await
            .ok()
            .and_then(|v| v.as_str().map(str::to_string));
        let frame = page.screenshot_jpeg().await.ok();
        (self.emit)(GhostEvent {
            url,
            title,
            frame,
            ..ev
        });
    }

    /// Open a page and return distilled, *untrusted* content for the agent.
    pub async fn browse(
        &self,
        realm_id: &str,
        url: &str,
        parent: Option<&CancellationToken>,
    ) -> Result<Value, String> {
        let u = check_url(url)?;
        let (id, cancel) = self.begin(realm_id, parent)?;
        let base = GhostEvent {
            id: id.clone(),
            realm_id: realm_id.into(),
            label: u.host_str().unwrap_or("page").into(),
            status: "running",
            step: 0,
            total: 1,
            url: None,
            title: None,
            frame: None,
            detail: None,
        };
        (self.emit)(base.clone());
        let result = async {
            let browser = self.browser(realm_id).await?;
            let page = browser.new_page().await?;
            let r = tokio::select! {
                _ = cancel.cancelled() => Err("Stopped.".to_string()),
                r = async {
                    page.navigate(u.as_str()).await?;
                    let first = page.eval(DISTILL_JS).await?;
                    // "Just a moment…" checks usually clear by themselves in a few seconds.
                    if block_kind(&first) == Some(Block::Checking) {
                        tokio::time::sleep(std::time::Duration::from_secs(7)).await;
                        return page.eval(DISTILL_JS).await;
                    }
                    Ok(first)
                } => r,
            };
            self.frame(
                &page,
                GhostEvent {
                    status: if r.is_ok() { "done" } else { "error" },
                    step: 1,
                    ..base.clone()
                },
            )
            .await;
            page.close().await;
            r
        }
        .await;
        self.end(&id);
        if let Err(e) = &result {
            (self.emit)(GhostEvent {
                status: if e == "Stopped." { "stopped" } else { "error" },
                detail: Some(e.clone()),
                ..base
            });
        }
        let mut v = result?;
        if let Some(t) = v.get("text").and_then(Value::as_str) {
            if t.len() > MAX_TEXT {
                let mut end = MAX_TEXT;
                while !t.is_char_boundary(end) {
                    end -= 1;
                }
                v["text"] = json!(format!("{}…(truncated)", &t[..end]));
            }
        }
        v["url"] = json!(u.as_str());
        if block_kind(&v).is_some() {
            v["blocked"] = json!(true);
            v["note"] = json!(format!(
                "{} blocked Kestrel's browser: it treats server addresses as bots. This is not the page's content — don't describe or guess it. Get the facts another way (web_search, or another site), and tell them plainly the site blocked it. {}",
                u.host_str().unwrap_or("This site"),
                if proxy_set() {
                    "The browser already goes out through their proxy, so the site blocks that address too."
                } else {
                    "A home or residential proxy (KESTREL_BROWSER_PROXY on their server) gets past this."
                }
            ));
        }
        Ok(v)
    }

    /// Run a saved recipe. Returns `{ data, url, title }`.
    pub async fn run_recipe(
        &self,
        realm_id: &str,
        recipe: &Recipe,
        inputs: &HashMap<String, String>,
        parent: Option<&CancellationToken>,
    ) -> Result<Value, String> {
        let (id, cancel) = self.begin(realm_id, parent)?;
        let total = recipe.steps.len();
        let base = GhostEvent {
            id: id.clone(),
            realm_id: realm_id.into(),
            label: recipe.name.clone(),
            status: "running",
            step: 0,
            total,
            url: None,
            title: None,
            frame: None,
            detail: None,
        };
        (self.emit)(base.clone());
        let result: Result<Value, String> = async {
            let browser = self.browser(realm_id).await?;
            let page = browser.new_page().await?;
            let mut out = Map::new();
            let mut failure = None;
            for (i, step) in recipe.steps.iter().enumerate() {
                let r = tokio::select! {
                    _ = cancel.cancelled() => Err("Stopped.".to_string()),
                    r = run_step(&page, step, inputs, &mut out, &cancel) => r,
                };
                if let Err(e) = r {
                    failure = Some(format!("Step {} ({}) failed: {e}", i + 1, step_label(step)));
                    break;
                }
                self.frame(
                    &page,
                    GhostEvent {
                        step: i + 1,
                        ..base.clone()
                    },
                )
                .await;
            }
            let url = page.eval("location.href").await.unwrap_or(Value::Null);
            let title = page.eval("document.title").await.unwrap_or(Value::Null);
            page.close().await;
            match failure {
                Some(f) => Err(f),
                None => Ok(json!({ "data": out, "url": url, "title": title })),
            }
        }
        .await;
        self.end(&id);
        match &result {
            Ok(_) => (self.emit)(GhostEvent {
                status: "done",
                step: total,
                ..base
            }),
            Err(e) => (self.emit)(GhostEvent {
                status: if e.ends_with("Stopped.") {
                    "stopped"
                } else {
                    "error"
                },
                detail: Some(e.clone()),
                ..base
            }),
        }
        result
    }
}

fn step_label(s: &Step) -> &'static str {
    match s {
        Step::Goto { .. } => "goto",
        Step::Click { .. } => "click",
        Step::Type { .. } => "type",
        Step::Press { .. } => "press",
        Step::Wait { .. } => "wait",
        Step::Extract { .. } => "extract",
    }
}

/// Fills a username/password form. Sets values the way typing would (so React and
/// friends see them) and returns which fields it filled. Values are arguments, never logged.
const FILL_LOGIN_JS: &str = r#"function (user, pass) {
  const vis = (el) => { const r = el.getBoundingClientRect(); const s = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none' && !el.disabled && !el.readOnly; };
  const set = (el, v) => { const d = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
    el.focus(); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const textish = (i) => /^(email|text|tel|)$/.test(i.getAttribute('type') || '');
  const inputs = [...document.querySelectorAll('input')].filter(vis);
  const pw = inputs.find((i) => i.type === 'password');
  let u = inputs.find((i) => /username|email/.test(i.autocomplete || ''));
  if (!u && pw) { const before = inputs.slice(0, inputs.indexOf(pw)).filter(textish); u = before[before.length - 1]; }
  if (!u) u = inputs.find((i) => textish(i) && /user|email|login|account|phone|identifier/i.test(
    [i.name, i.id, i.placeholder, i.getAttribute('aria-label')].join(' ')));
  const filled = [];
  if (u && user) { set(u, user); filled.push('username'); }
  if (pw && pass) { set(pw, pass); filled.push('password'); }
  return filled;
}"#;

/// Fills a two-step code: the `one-time-code` field, a field named like one, or a row of
/// one-digit boxes. Returns whether it found somewhere to put it.
const FILL_CODE_JS: &str = r#"function (code) {
  const vis = (el) => { const r = el.getBoundingClientRect(); const s = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && !el.disabled && !el.readOnly; };
  const set = (el, v) => { const d = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
    el.focus(); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); };
  const inputs = [...document.querySelectorAll('input')].filter(vis).filter((i) => !/^(password|hidden|checkbox|radio|submit|button|email)$/.test(i.type));
  const hint = (i) => [i.autocomplete, i.name, i.id, i.placeholder, i.getAttribute('aria-label')].join(' ');
  const boxes = inputs.filter((i) => i.maxLength === 1);
  if (boxes.length >= code.length) { boxes.slice(0, code.length).forEach((b, n) => set(b, code[n])); return true; }
  const one = inputs.find((i) => (i.autocomplete || '') === 'one-time-code')
    || inputs.find((i) => /otp|one.?time|totp|2fa|mfa|two.?factor|verification|security.?code|auth.?code|\bcode\b|pin/i.test(hint(i)))
    || (document.activeElement && inputs.includes(document.activeElement) ? document.activeElement : null);
  if (!one) return false;
  set(one, code);
  return true;
}"#;

/// Fills a card form found by autocomplete hints (cc-number, cc-exp, …), falling back
/// to field names. Returns `{filled, frames}`; `frames` counts cross-site iframes, where
/// payment companies often keep the card fields.
const FILL_CARD_JS: &str = r#"function (c) {
  const vis = (el) => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0 && !el.disabled; };
  const setIn = (el, v) => { const d = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
    el.focus(); d.set.call(el, v); el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); el.blur(); };
  const setSel = (el, wants) => { const o = [...el.options].find((o) => wants.includes(o.value) || wants.includes(o.text.trim()));
    if (!o) return false; el.value = o.value; el.dispatchEvent(new Event('change', { bubbles: true })); return true; };
  const fields = [...document.querySelectorAll('input, select')].filter(vis);
  const hint = (el) => [el.autocomplete, el.name, el.id, el.placeholder, el.getAttribute('aria-label')].join(' ').toLowerCase();
  const find = (ac, re) => fields.find((f) => (f.autocomplete || '').toLowerCase() === ac) || fields.find((f) => re.test(hint(f)));
  const mm = String(c.month).padStart(2, '0'), yy = String(c.year % 100).padStart(2, '0'), yyyy = String(c.year);
  const filled = [];
  const put = (el, v, label, wants) => { if (!el) return; if (el.tagName === 'SELECT') { if (setSel(el, wants || [v])) filled.push(label); } else { setIn(el, v); filled.push(label); } };
  put(find('cc-number', /card.?num|cardnumber|ccnum|card_number|\bcc\b.*num/), c.number, 'number');
  put(find('cc-name', /name.?on.?card|card.?holder|cc.?name/), c.name, 'name');
  const exp = find('cc-exp', /\bexp(iry|iration)?\b(?!.*(month|year|mm|yy))|mm.?\/.?yy/);
  if (exp && exp.tagName !== 'SELECT') put(exp, mm + '/' + yy, 'expiry');
  else {
    put(find('cc-exp-month', /exp.*(month|mm)|card.?month/), mm, 'expiry month', [mm, String(c.month)]);
    put(find('cc-exp-year', /exp.*(year|yy)|card.?year/), yyyy, 'expiry year', [yyyy, yy]);
  }
  put(find('cc-csc', /cvc|cvv|csc|security.?code|card.?code/), c.cvc, 'security code');
  if (c.zip) put(find('postal-code', /zip|postal/), c.zip, 'zip');
  const frames = [...document.querySelectorAll('iframe')].filter((f) => { try { return !f.contentDocument; } catch { return true; } }).length;
  return { filled, frames };
}"#;

#[cfg(test)]
mod live_tests {
    use super::*;

    #[test]
    fn typed_logins_are_offered_for_their_own_origin_only() {
        let o = parse_login(
            r#"{"url":"https://github.com/session?x=1","username":" sam ","password":"pw1"}"#,
        )
        .unwrap();
        assert_eq!(o.site, "https://github.com");
        assert_eq!(o.username, "sam");
        assert_eq!(&*o.password, "pw1");
        for bad in [
            r#"{"url":"file:///etc/passwd","username":"a","password":"b"}"#,
            r#"{"url":"https://x.com","username":"a","password":""}"#,
            r#"{"url":"javascript:alert(1)","username":"a","password":"b"}"#,
            "not json",
        ] {
            assert!(parse_login(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn risky_controls_are_known_by_their_label() {
        for l in [
            "Place order",
            "Send",
            "Pay $42.00",
            "Delete account",
            "Post",
            "Buy now",
            "Check out",
            "Confirm purchase",
        ] {
            assert!(live_label_is_risky(l), "{l}");
        }
        for l in [
            "Search",
            "Sender settings",
            "Payments help",
            "Next",
            "Show more",
            "Add filter",
            "Repost guide",
        ] {
            assert!(!live_label_is_risky(l), "{l}");
        }
    }

    /// Needs Chrome: `cargo test -p kestrel-core a_typed_login_is_offered -- --ignored`.
    #[tokio::test]
    #[ignore = "needs Chromium"]
    async fn a_typed_login_is_offered_for_saving() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut c, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let _ = c.read(&mut buf).await;
                    let body = "<title>Sign in</title><form action=/done><input id=u name=user type=email><input id=p name=pw type=password><button id=go>Sign in</button></form>";
                    let _ = c
                        .write_all(
                            format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                                .as_bytes(),
                        )
                        .await;
                });
            }
        });
        let seen = Arc::new(Mutex::new(Vec::<GhostEvent>::new()));
        let seen2 = seen.clone();
        let dir = std::env::temp_dir().join(format!("kestrel-login-{}", std::process::id()));
        let g = GhostManager::new(
            dir.clone(),
            Arc::new(move |e| seen2.lock().unwrap().push(e)),
        );
        g.open_window_unchecked("r1", &format!("http://127.0.0.1:{port}/login"), false, true)
            .await
            .unwrap();
        let page = g.live_page("r1").await.unwrap();
        page.wait_ready(Duration::from_secs(10)).await.unwrap();
        page.eval("document.getElementById('u').value='sam@example.com'; document.getElementById('p').value='S3cret-pass!'; document.getElementById('go').click(); true")
            .await
            .unwrap();
        let mut offer = None;
        for _ in 0..50 {
            offer = g.login_offer("r1");
            if offer.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let offer = offer.expect("the typed login is waiting to be saved");
        assert_eq!(offer.site, format!("http://127.0.0.1:{port}"));
        assert_eq!(offer.username, "sam@example.com");
        assert_eq!(&*offer.password, "S3cret-pass!");
        let ev = seen
            .lock()
            .unwrap()
            .iter()
            .find(|e| e.status == "offer")
            .cloned()
            .expect("the UI hears about it");
        assert_eq!(ev.title.as_deref(), Some("sam@example.com"));
        let wire = serde_json::to_string(&ev).unwrap();
        assert!(
            !wire.contains("S3cret"),
            "the password never goes to the UI"
        );
        // The next page asks for a two-step code: six one-digit boxes, then one field.
        let site = format!("http://127.0.0.1:{port}");
        // The form went on to /done: let that page load first.
        tokio::time::sleep(Duration::from_millis(500)).await;
        page.wait_ready(Duration::from_secs(10)).await.unwrap();
        page.eval("document.body.innerHTML = [0,1,2,3,4,5].map(i => '<input maxlength=1 id=b'+i+'>').join(''); true")
            .await
            .unwrap();
        g.fill_code("r1", &site, "123456").await.unwrap();
        let boxes = page
            .eval("[0,1,2,3,4,5].map(i => document.getElementById('b'+i).value).join('')")
            .await
            .unwrap();
        assert_eq!(boxes.as_str(), Some("123456"));
        page.eval("document.body.innerHTML = '<input id=c autocomplete=one-time-code>'; true")
            .await
            .unwrap();
        g.fill_code("r1", &site, "654321").await.unwrap();
        assert_eq!(
            page.eval("document.getElementById('c').value")
                .await
                .unwrap()
                .as_str(),
            Some("654321")
        );
        assert!(
            g.fill_code("r1", "https://github.com", "111111")
                .await
                .is_err(),
            "only on its own site"
        );
        g.close_window("r1").await.unwrap();
        assert!(g.login_offer("r1").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Needs Chrome: `cargo test -p kestrel-core live_control_in_a_real_browser -- --ignored`.
    #[tokio::test]
    #[ignore = "needs Chromium"]
    async fn a_second_viewer_takes_over_the_live_view() {
        let dir = std::env::temp_dir().join(format!("kestrel-cast-{}", std::process::id()));
        let g = GhostManager::new(dir.clone(), Arc::new(|_| {}));
        g.open_window_unchecked(
            "r1",
            "data:text/html,<title>t</title><h1 id=h>0</h1>",
            false,
            true,
        )
        .await
        .unwrap();
        let page = g.live_page("r1").await.unwrap();
        let tick = |n: u32| {
            let page = page.clone();
            async move {
                let _ = page
                    .eval(&format!("document.getElementById('h').textContent='{n}'"))
                    .await;
            }
        };
        let mut first = g.screencast("r1", 30).await.unwrap();
        tick(1).await;
        assert!(tokio::time::timeout(Duration::from_secs(5), first.recv())
            .await
            .unwrap()
            .is_some());
        // A reload / second device: used to fail with "already active" forever.
        let mut second = g
            .screencast("r1", 30)
            .await
            .expect("second viewer gets the live view");
        tick(2).await;
        let f = tokio::time::timeout(Duration::from_secs(5), second.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(!f.frame.is_empty());
        // The first stream ends rather than fighting over it.
        tick(3).await;
        let ended = tokio::time::timeout(Duration::from_secs(5), async {
            while first.recv().await.is_some() {}
        })
        .await;
        assert!(ended.is_ok(), "the old viewer's stream stops");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    #[ignore]
    async fn live_control_in_a_real_browser() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let mut buf = vec![0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let q = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let body = if let Some(term) = q.strip_prefix("/search?q=") {
                    format!("<title>Results</title><h1>You searched: {term}</h1><button onclick=\"document.body.dataset.bought=1\">Place order</button>")
                } else {
                    "<title>Shop</title><form action=/search><input name=q placeholder='Search products'><button>Search</button></form><input type=password name=pw placeholder=Password><a href=/search?q=help>Help</a>".to_string()
                };
                let _ = sock
                    .write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes())
                    .await;
            }
        });
        let dir = std::env::temp_dir().join(format!("kestrel-live-{port}"));
        let g = GhostManager::new(dir.clone(), Arc::new(|_| {}));
        g.open_window_unchecked("r1", &format!("http://127.0.0.1:{port}/"), false, true)
            .await
            .unwrap();
        let t0 = std::time::Instant::now();
        let look = g.live_look("r1").await.unwrap();
        let look_ms = t0.elapsed().as_millis();
        let items = look["items"].as_array().unwrap();
        let find = |v: &Value, label: &str| {
            v["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["label"].as_str().unwrap_or("").contains(label))
                .and_then(|i| i["n"].as_u64())
                .unwrap() as u32
        };
        assert!(items.len() >= 3, "{look}");
        let search = find(&look, "Search products");
        let pw = find(&look, "Password");
        // Password boxes are never typed into.
        let err = g
            .live_act(
                "r1",
                &LiveAct::Type {
                    n: pw,
                    text: "x".into(),
                    submit: false,
                },
            )
            .await
            .unwrap_err();
        assert!(err.contains("fill_saved_login"), "{err}");
        let t1 = std::time::Instant::now();
        let after = g
            .live_act(
                "r1",
                &LiveAct::Type {
                    n: search,
                    text: "tauri".into(),
                    submit: true,
                },
            )
            .await
            .unwrap();
        let step_ms = t1.elapsed().as_millis();
        assert!(
            after["url"].as_str().unwrap().contains("q=tauri"),
            "{after}"
        );
        assert!(
            after["text"]
                .as_str()
                .unwrap()
                .contains("You searched: tauri"),
            "{after}"
        );
        let order = find(&after, "Place order");
        assert!(live_label_is_risky(&g.live_label("r1", order).unwrap()));
        eprintln!("look {look_ms} ms, type+submit+look {step_ms} ms");
        g.close_window("r1").await.ok();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn steps_read_from_the_model() {
        let a: LiveAct =
            serde_json::from_value(json!({"action":"type","n":3,"text":"tauri","submit":true}))
                .unwrap();
        assert_eq!(
            a,
            LiveAct::Type {
                n: 3,
                text: "tauri".into(),
                submit: true
            }
        );
        let b: LiveAct = serde_json::from_value(json!({"action":"scroll"})).unwrap();
        assert_eq!(b, LiveAct::Scroll { down: true });
        assert!(serde_json::from_value::<LiveAct>(json!({"action":"click"})).is_err());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bot_walls_are_not_content() {
        let wall = json!({ "title": "Robot or human?", "text": "Activate and hold the button to confirm that you're human." });
        assert_eq!(block_kind(&wall), Some(Block::Refused));
        let wait = json!({ "title": "Just a moment...", "text": "Checking your browser before accessing example.com" });
        assert_eq!(block_kind(&wait), Some(Block::Checking));
        let real = json!({ "title": "Dog shampoo", "text": "Oatmeal shampoo for sensitive skin. ".repeat(100) + "captcha" });
        assert_eq!(block_kind(&real), None);
    }

    use super::*;

    #[test]
    fn url_policy_blocks_local_and_odd_schemes() {
        for ok in [
            "https://www.ebay.com/sch/i.html?_nkw=jacket",
            "http://example.com/",
        ] {
            assert!(check_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "chrome://settings",
            "http://localhost:3000",
            "http://127.0.0.1/",
            "http://192.168.1.1/admin",
            "http://10.0.0.5",
            "http://[::1]/",
            "http://169.254.169.254/latest/meta-data",
            "http://router.local/",
            "https://user:pw@example.com",
            "http://100.64.0.1/",
        ] {
            assert!(check_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn substitution_encodes_urls_and_requires_inputs() {
        let inputs = HashMap::from([("q".to_string(), "blue jacket & co".to_string())]);
        assert_eq!(
            substitute("https://x.com/s?q={{q}}", &inputs, true).unwrap(),
            "https://x.com/s?q=blue%20jacket%20%26%20co"
        );
        assert_eq!(
            substitute("{{ q }}", &inputs, false).unwrap(),
            "blue jacket & co"
        );
        assert!(substitute("{{missing}}", &inputs, false).is_err());
    }

    #[test]
    fn recipes_validate_save_and_classify_risk() {
        let s = RealmStore::in_memory().unwrap();
        let read = vec![
            Step::Goto {
                url: "https://www.ebay.com/sch/i.html?_nkw={{query}}&LH_Sold=1".into(),
            },
            Step::Extract {
                name: "prices".into(),
                selector: ".s-item__price".into(),
                attr: None,
                all: true,
            },
        ];
        let r = s
            .save_recipe(
                "realm_ebay",
                "ebay_sold_prices",
                "Sold comps",
                &json!({"type":"object","properties":{"query":{"type":"string"}}}),
                &read,
            )
            .unwrap();
        assert_eq!(r.domain, "www.ebay.com");
        assert_eq!(r.risk, Risk::Read);
        let write = vec![
            Step::Goto {
                url: "https://example.com".into(),
            },
            Step::Click {
                selector: "#buy".into(),
            },
        ];
        assert_eq!(
            s.save_recipe("realm_ebay", "buy_thing", "", &json!({}), &write)
                .unwrap()
                .risk,
            Risk::High
        );
        assert!(s
            .save_recipe("realm_ebay", "Bad-Name", "", &json!({}), &read)
            .is_err());
        assert!(s
            .save_recipe(
                "realm_ebay",
                "no_goto",
                "",
                &json!({}),
                &[Step::Press {
                    key: "Enter".into()
                }]
            )
            .is_err());
        assert!(s
            .save_recipe(
                "realm_ebay",
                "local",
                "",
                &json!({}),
                &[Step::Goto {
                    url: "http://localhost:8080".into()
                }]
            )
            .is_err());
        assert_eq!(s.recipes("realm_ebay").unwrap().len(), 2);
        assert!(
            s.recipes("realm_saas").unwrap().is_empty(),
            "recipes are per realm"
        );
        assert!(s.delete_recipe("realm_ebay", "buy_thing").unwrap());
    }

    /// Drives a real Chromium against a local page. Ghost-Tabs block local
    /// addresses, so the test talks to the page through run_step directly.
    #[tokio::test(flavor = "multi_thread")]
    async fn real_browser_steps_and_distill() {
        let Some(exe) = find_browser() else {
            eprintln!("no Chromium-family browser installed — skipping");
            return;
        };
        let html = r#"<html><head><title>Kestrel test</title></head><body><main>
            <h1>Sold listings</h1><ul><li class="p">$45.00</li><li class="p">$52.50</li></ul>
            <input id="q"><button id="go" onclick="document.getElementById('out').textContent='searched:'+document.getElementById('q').value">Go</button>
            <div id="out"></div><script>var hidden = 'never shown';</script></main></body></html>"#;
        let dir = std::env::temp_dir().join(format!("kestrel-ghost-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("page.html");
        std::fs::write(&file, html).unwrap();
        let browser = Browser::launch(&exe, &dir.join("profile"), true)
            .await
            .unwrap();
        let page = browser.new_page().await.unwrap();
        page.navigate(&format!("file://{}", file.display()))
            .await
            .unwrap();
        let cancel = CancellationToken::new();
        let mut out = Map::new();
        let inputs = HashMap::from([("q".to_string(), "blue jacket".to_string())]);
        for step in [
            Step::Extract {
                name: "prices".into(),
                selector: ".p".into(),
                attr: None,
                all: true,
            },
            Step::Type {
                selector: "#q".into(),
                text: "{{q}}".into(),
            },
            Step::Click {
                selector: "#go".into(),
            },
            Step::Extract {
                name: "result".into(),
                selector: "#out".into(),
                attr: None,
                all: false,
            },
        ] {
            run_step(&page, &step, &inputs, &mut out, &cancel)
                .await
                .unwrap();
        }
        assert_eq!(out["prices"], json!(["$45.00", "$52.50"]));
        assert_eq!(out["result"], json!("searched:blue jacket"));
        let d = page.eval(DISTILL_JS).await.unwrap();
        assert_eq!(d["title"], "Kestrel test");
        assert!(d["text"].as_str().unwrap().contains("Sold listings"));
        assert!(
            !d["text"].as_str().unwrap().contains("never shown"),
            "scripts stripped"
        );
        let shot = page.screenshot_jpeg().await.unwrap();
        assert!(shot.len() > 1000, "peek frame captured");
        let cancel2 = CancellationToken::new();
        cancel2.cancel();
        let stopped = run_step(
            &page,
            &Step::Click {
                selector: "#missing".into(),
            },
            &inputs,
            &mut out,
            &cancel2,
        )
        .await;
        assert_eq!(stopped, Err("Stopped.".into()));
        page.close().await;
        browser.shutdown().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn recorded_steps_are_parsed_and_merged() {
        let mut steps = vec![Step::Goto {
            url: "https://x.com".into(),
        }];
        for p in [
            r##"{"action":"type","selector":"#q","text":"b"}"##,
            r##"{"action":"type","selector":"#q","text":"blue jacket"}"##,
            r##"{"action":"press","key":"Enter"}"##,
            r##"{"action":"extract","selector":"li.price","all":true}"##,
            r##"{"action":"click","selector":"a.next"}"##,
            r##"{"action":"evil"}"##,
        ] {
            if let Some(s) = parse_recorded(p) {
                push_recorded(&mut steps, s);
            }
        }
        assert_eq!(steps.len(), 5);
        assert_eq!(
            steps[1],
            Step::Type {
                selector: "#q".into(),
                text: "blue jacket".into()
            },
            "typing merged"
        );
        assert_eq!(
            steps[3],
            Step::Extract {
                name: "field_1".into(),
                selector: "li.price".into(),
                attr: None,
                all: true
            }
        );
        validate_steps(&steps).unwrap();
    }

    /// The recorder captures real interactions in a real browser.
    #[tokio::test(flavor = "multi_thread")]
    async fn recorder_captures_real_interactions() {
        if find_browser().is_none() {
            eprintln!("no browser — skipping");
            return;
        }
        let dir = std::env::temp_dir().join(format!("kestrel-rec-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.html");
        std::fs::write(&file, r#"<html><body><input name="q"><button id="go">Go</button><ul><li class="price">$1</li><li class="price">$2</li></ul></body></html>"#).unwrap();
        let events: Arc<Mutex<Vec<GhostEvent>>> = Arc::default();
        let ev2 = events.clone();
        let gm = GhostManager::new(
            dir.join("profiles"),
            Arc::new(move |e| ev2.lock().unwrap().push(e)),
        );
        gm.open_window_unchecked(
            "realm_test",
            &format!("file://{}", file.display()),
            true,
            true,
        )
        .await
        .unwrap();
        assert!(
            gm.browser("realm_test").await.is_err(),
            "background runs wait while the window is open"
        );
        // Drive the page like a person would.
        {
            let recs = gm.recordings.lock().await;
            let rec = recs.get("realm_test").unwrap();
            rec.page.eval("const q=document.querySelector('input'); q.value='blue jacket'; q.dispatchEvent(new Event('change',{bubbles:true})); document.getElementById('go').click(); document.querySelectorAll('li')[1].dispatchEvent(new MouseEvent('click',{bubbles:true,altKey:true}));").await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        let steps = gm.close_window("realm_test").await.unwrap();
        assert_eq!(steps.len(), 4, "{steps:?}");
        assert_eq!(
            steps[1],
            Step::Type {
                selector: "input[name=\"q\"]".into(),
                text: "blue jacket".into()
            }
        );
        assert_eq!(
            steps[2],
            Step::Click {
                selector: "#go".into()
            }
        );
        assert!(
            matches!(&steps[3], Step::Extract { all: true, selector, .. } if selector.contains("li")),
            "{:?}",
            steps[3]
        );
        assert!(events
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.status == "done" && e.id == "rec_realm_test"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A headless window driven remotely (taps and typing from a phone) records real steps.
    #[tokio::test(flavor = "multi_thread")]
    async fn remote_control_drives_a_headless_window() {
        if find_browser().is_none() {
            eprintln!("no browser — skipping");
            return;
        }
        let dir = std::env::temp_dir().join(format!("kestrel-remote-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.html");
        std::fs::write(&file, r#"<html><head><title>Remote</title></head><body style="margin:0">
            <input name="q" style="position:absolute;left:0;top:0;width:300px;height:40px">
            <button id="go" style="position:absolute;left:0;top:100px;width:200px;height:60px" onclick="document.title='clicked:'+document.querySelector('input').value">Go</button>
            </body></html>"#).unwrap();
        let gm = GhostManager::new(dir.join("profiles"), Arc::new(|_| {}));
        assert!(
            gm.remote_frame("realm_test").await.is_err(),
            "no window yet"
        );
        gm.open_window_unchecked(
            "realm_test",
            &format!("file://{}", file.display()),
            true,
            true,
        )
        .await
        .unwrap();
        assert!(gm.has_window("realm_test").await);
        let f = gm.remote_frame("realm_test").await.unwrap();
        assert!(
            f.frame.len() > 100 && f.width > 0 && f.title == "Remote",
            "{}",
            f.title
        );
        gm.remote_input("realm_test", RemoteInput::Click { x: 50.0, y: 20.0 })
            .await
            .unwrap();
        gm.remote_input(
            "realm_test",
            RemoteInput::Type {
                text: "pikachu".into(),
            },
        )
        .await
        .unwrap();
        gm.remote_input(
            "realm_test",
            RemoteInput::Key {
                key: "Backspace".into(),
            },
        )
        .await
        .unwrap();
        gm.remote_input("realm_test", RemoteInput::Click { x: 100.0, y: 130.0 })
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
        let f = gm.remote_frame("realm_test").await.unwrap();
        assert_eq!(f.title, "clicked:pikach", "taps and typing reach the page");
        assert!(
            gm.remote_input(
                "realm_test",
                RemoteInput::Navigate {
                    url: "http://127.0.0.1/".into()
                }
            )
            .await
            .is_err(),
            "local addresses stay blocked"
        );
        let steps = gm.close_window("realm_test").await.unwrap();
        assert!(
            steps
                .iter()
                .any(|s| matches!(s, Step::Click { selector } if selector == "#go")),
            "{steps:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
