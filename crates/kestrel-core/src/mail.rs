//! Mail triggers: a small read-only IMAP client (TLS, port 993). Kestrel opens the inbox
//! with EXAMINE — it never marks anything read, moves or deletes mail — and fetches only the
//! sender, subject, date and the start of the text of messages newer than the last one it saw.
//! The mailbox password (an app password) lives in the vault, never in the realm database.

use crate::realms::{RealmError, RealmStore};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// Vault entry name for the mailbox (JSON [`MailAccount`]).
pub const VAULT_NAME: &str = "mail.imap";
const MAX_PER_CHECK: usize = 25;
const SNIPPET: usize = 1500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailAccount {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

/// What the UI may see about the mailbox (never the password).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MailStatus {
    pub connected: bool,
    pub user: String,
    pub host: String,
    pub last_check: Option<i64>,
    pub last_error: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mail {
    pub uid: u32,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub text: String,
}

impl Mail {
    /// The event text a routine receives.
    pub fn event(&self) -> String {
        format!(
            "New email\nFrom: {}\nSubject: {}\nDate: {}\n\n{}",
            self.from, self.subject, self.date, self.text
        )
    }
}

/// The IMAP server for common providers, from the address.
pub fn imap_host_for(email: &str) -> Option<&'static str> {
    let domain = email.rsplit('@').next()?.to_ascii_lowercase();
    Some(match domain.as_str() {
        "gmail.com" | "googlemail.com" => "imap.gmail.com",
        "aol.com" => "imap.aol.com",
        "yahoo.com" | "ymail.com" => "imap.mail.yahoo.com",
        "outlook.com" | "hotmail.com" | "live.com" | "msn.com" => "outlook.office365.com",
        "icloud.com" | "me.com" | "mac.com" => "imap.mail.me.com",
        "fastmail.com" => "imap.fastmail.com",
        "proton.me" | "protonmail.com" => return None, // needs the Bridge app
        _ => return None,
    })
}

/// Whether a message matches a routine's filters (each a comma-separated list; empty = any).
pub fn matches(m: &Mail, from: &str, subject: &str) -> bool {
    let any = |hay: &str, needles: &str| {
        let hay = hay.to_lowercase();
        let ns: Vec<String> = needles
            .split(',')
            .map(|n| n.trim().to_lowercase())
            .filter(|n| !n.is_empty())
            .collect();
        ns.is_empty() || ns.iter().any(|n| hay.contains(n))
    };
    any(&m.from, from) && any(&m.subject, subject)
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

type Tls = tokio_rustls::client::TlsStream<tokio::net::TcpStream>;

struct Conn {
    r: BufReader<Tls>,
    n: u32,
}

/// One response line, with any `{n}` literals read inline (as `\0LIT\0<bytes>` markers).
async fn read_line(r: &mut BufReader<Tls>) -> Result<(String, Vec<Vec<u8>>), String> {
    let mut line = String::new();
    let mut lits = Vec::new();
    loop {
        let mut part = Vec::new();
        let n = r
            .read_until(b'\n', &mut part)
            .await
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("The mail server closed the connection.".into());
        }
        let s = String::from_utf8_lossy(&part)
            .trim_end_matches(['\r', '\n'])
            .to_string();
        let lit = s
            .strip_suffix('}')
            .and_then(|x| x.rsplit_once('{'))
            .and_then(|(_, n)| n.parse::<usize>().ok());
        line.push_str(&s);
        match lit {
            Some(len) if len <= 8 * 1024 * 1024 => {
                let mut buf = vec![0u8; len];
                r.read_exact(&mut buf).await.map_err(|e| e.to_string())?;
                lits.push(buf);
            }
            _ => return Ok((line, lits)),
        }
    }
}

impl Conn {
    async fn open(acct: &MailAccount) -> Result<Conn, String> {
        use rustls_platform_verifier::ConfigVerifierExt;
        let cfg = tokio_rustls::rustls::ClientConfig::with_platform_verifier()
            .map_err(|e| format!("TLS setup: {e}"))?;
        let tcp = tokio::time::timeout(
            Duration::from_secs(15),
            tokio::net::TcpStream::connect((acct.host.as_str(), acct.port)),
        )
        .await
        .map_err(|_| format!("Couldn't reach {} (timed out).", acct.host))?
        .map_err(|e| format!("Couldn't reach {}: {e}", acct.host))?;
        let name = tokio_rustls::rustls::pki_types::ServerName::try_from(acct.host.clone())
            .map_err(|_| "Bad mail server name.".to_string())?;
        let tls = tokio_rustls::TlsConnector::from(Arc::new(cfg))
            .connect(name, tcp)
            .await
            .map_err(|e| format!("Secure connection to {} failed: {e}", acct.host))?;
        let mut c = Conn {
            r: BufReader::new(tls),
            n: 0,
        };
        let (greet, _) = read_line(&mut c.r).await?;
        if !greet.starts_with("* OK") {
            return Err(format!("The mail server said: {greet}"));
        }
        Ok(c)
    }

    /// Send a command; returns the untagged lines (with literals) and the final status line.
    async fn cmd(&mut self, text: &str) -> Result<Vec<(String, Vec<Vec<u8>>)>, String> {
        self.n += 1;
        let tag = format!("k{}", self.n);
        let line = format!("{tag} {text}\r\n");
        self.r
            .get_mut()
            .write_all(line.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        loop {
            let (l, lits) = tokio::time::timeout(Duration::from_secs(30), read_line(&mut self.r))
                .await
                .map_err(|_| "The mail server stopped answering.".to_string())??;
            if let Some(rest) = l.strip_prefix(&format!("{tag} ")) {
                if rest.starts_with("OK") {
                    return Ok(out);
                }
                return Err(rest
                    .trim_start_matches("NO ")
                    .trim_start_matches("BAD ")
                    .to_string());
            }
            out.push((l, lits));
        }
    }
}

fn bracket_num(lines: &[(String, Vec<Vec<u8>>)], key: &str) -> Option<u32> {
    lines.iter().find_map(|(l, _)| {
        let i = l.find(&format!("[{key} "))?;
        l[i + key.len() + 2..]
            .split(']')
            .next()?
            .trim()
            .parse()
            .ok()
    })
}

/// New mail since `seen` = (UIDVALIDITY, last UID). With no `seen` (first check) or a
/// reset mailbox, returns no messages, only the current position — old mail never fires.
pub async fn fetch_new(
    acct: &MailAccount,
    seen: Option<(u32, u32)>,
) -> Result<((u32, u32), Vec<Mail>), String> {
    let mut c = sign_in(acct).await?;
    let sel = c.cmd("EXAMINE INBOX").await?;
    let validity = bracket_num(&sel, "UIDVALIDITY").unwrap_or(0);
    let next = bracket_num(&sel, "UIDNEXT").unwrap_or(1).max(1);
    let last = next - 1;
    let since = match seen {
        Some((v, uid)) if v == validity && uid <= last => uid,
        _ => {
            let _ = c.cmd("LOGOUT").await;
            return Ok(((validity, last), vec![]));
        }
    };
    if since >= last {
        let _ = c.cmd("LOGOUT").await;
        return Ok(((validity, since), vec![]));
    }
    let from_uid = since + 1;
    let mut mails: Vec<Mail> = fetch(&mut c, &format!("{from_uid}:*")).await?;
    let _ = c.cmd("LOGOUT").await;
    mails.retain(|m| m.uid > since);
    mails.sort_by_key(|m| m.uid);
    let newest = mails.last().map(|m| m.uid).unwrap_or(since).max(since);
    mails.truncate(MAX_PER_CHECK);
    Ok(((validity, newest), mails))
}

/// Sender, subject, date and the start of the text of the messages in a UID set (PEEK:
/// nothing is marked read).
async fn fetch(c: &mut Conn, set: &str) -> Result<Vec<Mail>, String> {
    let lines = c
        .cmd(&format!(
            "UID FETCH {set} (UID BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE CONTENT-TYPE CONTENT-TRANSFER-ENCODING)] BODY.PEEK[TEXT]<0.6000>)"
        ))
        .await?;
    Ok(lines
        .iter()
        .filter(|(l, _)| l.contains(" FETCH ("))
        .filter_map(|(l, lits)| {
            let uid: u32 = l
                .split("UID ")
                .nth(1)?
                .split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()?;
            let head = String::from_utf8_lossy(lits.first()?).to_string();
            let body = lits
                .get(1)
                .map(|b| String::from_utf8_lossy(b).to_string())
                .unwrap_or_default();
            Some(parse_mail(uid, &head, &body))
        })
        .collect())
}

async fn sign_in(acct: &MailAccount) -> Result<Conn, String> {
    let mut c = Conn::open(acct).await?;
    c.cmd(&format!(
        "LOGIN {} {}",
        quote(&acct.user),
        quote(&acct.password)
    ))
    .await
    .map_err(|e| {
        format!(
            "The mail server refused the sign-in ({e}). Use an app password, not your normal one."
        )
    })?;
    Ok(c)
}

/// IMAP SEARCH for the inbox, read-only: mail from the last `days` days whose text, sender or
/// subject contains `query` (empty = everything). Quotes and control characters are dropped.
pub fn search_command(query: &str, days: u32, today: chrono::NaiveDate) -> String {
    let since = today - chrono::Duration::days(days.clamp(1, 365) as i64);
    let q: String = query
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != '\\')
        .take(100)
        .collect();
    let q = q.trim();
    let charset = if q.is_ascii() { "" } else { "CHARSET UTF-8 " };
    let mut cmd = format!("UID SEARCH {charset}SINCE {}", since.format("%-d-%b-%Y"));
    if !q.is_empty() {
        cmd.push_str(&format!(" TEXT \"{q}\""));
    }
    cmd
}

/// Search the inbox (newest first, at most `limit`): for agents reading your email. Never
/// marks anything read, moves or deletes.
pub async fn search(
    acct: &MailAccount,
    query: &str,
    days: u32,
    limit: usize,
) -> Result<Vec<Mail>, String> {
    let mut c = sign_in(acct).await?;
    c.cmd("EXAMINE INBOX").await?;
    let lines = c
        .cmd(&search_command(
            query,
            days,
            chrono::Local::now().date_naive(),
        ))
        .await?;
    let mut uids: Vec<u32> = lines
        .iter()
        .filter_map(|(l, _)| l.strip_prefix("* SEARCH"))
        .flat_map(|rest| {
            rest.split_whitespace()
                .filter_map(|n| n.parse().ok())
                .collect::<Vec<u32>>()
        })
        .collect();
    uids.sort_unstable();
    let newest: Vec<String> = uids
        .iter()
        .rev()
        .take(limit.clamp(1, 20))
        .map(|u| u.to_string())
        .collect();
    if newest.is_empty() {
        let _ = c.cmd("LOGOUT").await;
        return Ok(vec![]);
    }
    let mut mails = fetch(&mut c, &newest.join(",")).await?;
    let _ = c.cmd("LOGOUT").await;
    mails.sort_by_key(|m| std::cmp::Reverse(m.uid));
    Ok(mails)
}

fn header(head: &str, name: &str) -> String {
    let mut out = String::new();
    let mut on = false;
    for line in head.lines() {
        if line.starts_with([' ', '\t']) && on {
            out.push(' ');
            out.push_str(line.trim());
            continue;
        }
        on = line.len() > name.len()
            && line[..name.len()].eq_ignore_ascii_case(name)
            && line[name.len()..].starts_with(':');
        if on {
            out.push_str(line[name.len() + 1..].trim());
        }
    }
    decode_words(&out)
}

fn parse_mail(uid: u32, head: &str, body: &str) -> Mail {
    // Keep the case: multipart boundaries are case-sensitive.
    let ctype = header(head, "Content-Type");
    let enc = header(head, "Content-Transfer-Encoding").to_lowercase();
    Mail {
        uid,
        from: header(head, "From"),
        subject: header(head, "Subject"),
        date: header(head, "Date"),
        text: snippet(body, &ctype, &enc),
    }
}

/// Readable start of the body: the first text/plain part of a multipart message, with
/// quoted-printable or base64 undone, and HTML tags dropped if that's all there is.
fn snippet(body: &str, ctype: &str, enc: &str) -> String {
    let mut text = body.to_string();
    let mut enc = enc.to_string();
    let lower = ctype.to_lowercase();
    if lower.contains("multipart/") {
        let at = lower.find("boundary=").map(|i| i + "boundary=".len());
        if let Some(b) = at.map(|i| &ctype[i..]) {
            let b = b
                .trim_matches(['"', ';', ' '])
                .split(';')
                .next()
                .unwrap_or("")
                .trim_matches('"');
            let parts: Vec<&str> = body.split(&format!("--{b}")).collect();
            let pick = parts
                .iter()
                .find(|p| p.to_lowercase().contains("content-type: text/plain"))
                .or_else(|| {
                    parts
                        .iter()
                        .find(|p| p.to_lowercase().contains("content-type: text/html"))
                });
            if let Some(p) = pick {
                let (h, rest) = p
                    .split_once("\r\n\r\n")
                    .or_else(|| p.split_once("\n\n"))
                    .unwrap_or(("", p));
                enc = header(h, "Content-Transfer-Encoding").to_lowercase();
                text = rest.to_string();
            }
        }
    }
    if enc.contains("quoted-printable") {
        text = decode_qp(&text);
    } else if enc.contains("base64") {
        use base64::Engine;
        let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        text = base64::engine::general_purpose::STANDARD
            .decode(clean.as_bytes())
            .map(|b| String::from_utf8_lossy(&b).to_string())
            .unwrap_or_default();
    }
    if text.contains("<html") || text.contains("<div") || text.contains("<p") {
        let mut out = String::new();
        let mut tag = false;
        for ch in text.chars() {
            match ch {
                '<' => tag = true,
                '>' => {
                    tag = false;
                    out.push(' ');
                }
                c if !tag => out.push(c),
                _ => {}
            }
        }
        text = out.replace("&nbsp;", " ").replace("&amp;", "&");
    }
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(SNIPPET).collect()
}

fn decode_qp(s: &str) -> String {
    let s = s.replace("=\r\n", "").replace("=\n", "");
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'=' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// RFC 2047 encoded words in headers (=?UTF-8?B?…?= and =?UTF-8?Q?…?=).
fn decode_words(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find("=?") {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 2..];
        let parts: Vec<&str> = tail.splitn(3, '?').collect();
        let end = parts.get(2).and_then(|p| p.find("?="));
        match (parts.as_slice(), end) {
            ([_charset, enc, text_and_more], Some(e)) => {
                let text = &text_and_more[..e];
                let decoded = if enc.eq_ignore_ascii_case("b") {
                    use base64::Engine;
                    base64::engine::general_purpose::STANDARD
                        .decode(text)
                        .map(|b| String::from_utf8_lossy(&b).to_string())
                        .unwrap_or_else(|_| text.to_string())
                } else {
                    decode_qp(&text.replace('_', " "))
                };
                out.push_str(&decoded);
                let consumed = start + 2 + parts[0].len() + 1 + parts[1].len() + 1 + e + 2;
                rest = &rest[consumed..];
                // Whitespace between two encoded words is dropped.
                if rest.trim_start().starts_with("=?") {
                    rest = rest.trim_start();
                }
            }
            _ => {
                out.push_str("=?");
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Connect a mailbox: sign in once to check it works, remember where the inbox is now (only
/// mail after this point starts routines), and keep the password in the vault.
pub async fn connect(
    vault: &crate::vault::Vault,
    store: &RealmStore,
    email: &str,
    password: &str,
    host: Option<&str>,
) -> Result<MailStatus, String> {
    let email = email.trim();
    if !email.contains('@') {
        return Err("Enter the full email address.".into());
    }
    let password: String = password.chars().filter(|c| *c != ' ').collect();
    if password.is_empty() {
        return Err("Enter the app password for this mailbox.".into());
    }
    let host = match host.map(str::trim).filter(|h| !h.is_empty()) {
        Some(h) => {
            if !h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
                return Err("That mail server name doesn't look right (e.g. imap.example.com).".into());
            }
            h.to_string()
        }
        None => imap_host_for(email)
            .ok_or("Kestrel doesn't know this provider's mail server — enter it (e.g. imap.example.com).")?
            .to_string(),
    };
    let acct = MailAccount {
        host,
        port: 993,
        user: email.to_string(),
        password,
    };
    let ((validity, uid), _) = fetch_new(&acct, None).await?;
    vault
        .set_named_secret(
            VAULT_NAME,
            &serde_json::to_string(&acct).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    let s = |e: RealmError| e.to_string();
    store
        .set_setting("mail.seen", &format!("{validity}:{uid}"))
        .map_err(s)?;
    store
        .set_setting("mail.last_check", &crate::realms::now_ms().to_string())
        .map_err(s)?;
    store.set_setting("mail.last_error", "").map_err(s)?;
    store.clear_setting("mail.next_check").map_err(s)?;
    Ok(status(vault, store))
}

pub fn status(vault: &crate::vault::Vault, store: &RealmStore) -> MailStatus {
    let acct = vault
        .named_secret(VAULT_NAME)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_str::<MailAccount>(&v).ok());
    let get = |k: &str| store.setting(k).ok().flatten().unwrap_or_default();
    MailStatus {
        connected: acct.is_some(),
        user: acct.as_ref().map(|a| a.user.clone()).unwrap_or_default(),
        host: acct.as_ref().map(|a| a.host.clone()).unwrap_or_default(),
        last_check: get("mail.last_check").parse().ok(),
        last_error: get("mail.last_error"),
    }
}

pub fn disconnect(vault: &crate::vault::Vault, store: &RealmStore) -> Result<(), String> {
    vault
        .clear_named_secret(VAULT_NAME)
        .map_err(|e| e.to_string())?;
    for k in [
        "mail.seen",
        "mail.last_check",
        "mail.last_error",
        "mail.next_check",
    ] {
        store.clear_setting(k).map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl RealmStore {
    pub fn setting(&self, key: &str) -> Result<Option<String>, RealmError> {
        use rusqlite::OptionalExtension;
        Ok(self
            .db()
            .query_row("SELECT value FROM app_settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), RealmError> {
        self.db().execute(
            "INSERT INTO app_settings (key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            rusqlite::params![key, value],
        )?;
        Ok(())
    }

    pub fn clear_setting(&self, key: &str) -> Result<(), RealmError> {
        self.db()
            .execute("DELETE FROM app_settings WHERE key=?1", [key])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn search_is_read_only_and_safe() {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        assert_eq!(search_command("", 14, d), "UID SEARCH SINCE 16-Nov-2026");
        assert_eq!(
            search_command("in\"voice\r\n A1 DELETE", 7, d),
            "UID SEARCH SINCE 23-Nov-2026 TEXT \"invoice A1 DELETE\""
        );
        assert!(
            search_command("café", 1, d).starts_with("UID SEARCH CHARSET UTF-8 SINCE 29-Nov-2026")
        );
    }

    use super::*;

    #[test]
    fn headers_and_bodies_decode() {
        let head = "From: =?UTF-8?B?V2hhdG5vdA==?= <orders@whatnot.com>\r\nSubject: =?utf-8?Q?You_sold_a_card_=E2=9C=93?=\r\n Pikachu\r\nDate: Sat, 28 Nov 2026 10:00:00 -0800\r\n";
        let m = parse_mail(7, head, "Hello=20there,=\r\nyour order shipped.");
        assert_eq!(m.from, "Whatnot <orders@whatnot.com>");
        assert_eq!(m.subject, "You sold a card ✓ Pikachu");
        assert!(m.date.starts_with("Sat, 28 Nov"));
        assert_eq!(
            m.text, "Hello=20there,= your order shipped.",
            "left alone without the header"
        );

        let head2 = "From: a@b.com\r\nSubject: x\r\nContent-Type: multipart/alternative; boundary=\"XX\"\r\n";
        let body = "--XX\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nShip by Fri=\r\nday =E2=80=94 order 112\r\n--XX\r\nContent-Type: text/html\r\n\r\n<p>html</p>\r\n--XX--";
        assert_eq!(
            parse_mail(1, head2, body).text,
            "Ship by Friday — order 112"
        );
    }

    #[test]
    fn filters_and_hosts() {
        let m = Mail {
            uid: 1,
            from: "Whatnot <orders@whatnot.com>".into(),
            subject: "You sold a card".into(),
            date: String::new(),
            text: String::new(),
        };
        assert!(matches(&m, "whatnot", ""));
        assert!(matches(&m, "ebay.com, whatnot.com", "sold"));
        assert!(!matches(&m, "ebay", ""));
        assert!(!matches(&m, "", "refund"));
        assert!(matches(&m, "", ""));
        assert_eq!(imap_host_for("x@aol.com"), Some("imap.aol.com"));
        assert_eq!(imap_host_for("x@gmail.com"), Some("imap.gmail.com"));
        assert_eq!(imap_host_for("x@mycompany.dev"), None);
        assert_eq!(quote(r#"pa"ss\w"#), r#""pa\"ss\\w""#);
    }
}
