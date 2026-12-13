//! Sending email as the operator: one SMTP account (their own address and an app password),
//! over TLS only (implicit TLS on 465, STARTTLS everywhere else — never plain text). The
//! password lives in the vault and the UI only learns whether an account is set.
//!
//! Sending is the agent's `send_email` tool. It is never decided here: the risk engine asks
//! the operator before every send, whatever the autonomy dial says, and unattended routines
//! decline (see `agent::always_asks`).

use lettre::message::{header::ContentType, Mailbox};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Vault entry name for the sending account (JSON [`SmtpAccount`]).
pub const VAULT_NAME: &str = "mail.smtp";
/// At most this many recipients in one email (to keep a slip from becoming a mass mailing).
pub const MAX_RECIPIENTS: usize = 10;
const MAX_BODY: usize = 20_000;
const MAX_SUBJECT: usize = 200;

#[derive(Clone, Serialize, Deserialize)]
pub struct SmtpAccount {
    pub host: String,
    pub port: u16,
    /// The address mail is sent from (also the login).
    pub address: String,
    pub password: String,
}

// Never print the password, even in a debug log.
impl std::fmt::Debug for SmtpAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SmtpAccount")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("address", &self.address)
            .field("password", &"***")
            .finish()
    }
}

/// What the UI may see about the sending account (never the password).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SendingStatus {
    pub connected: bool,
    pub address: String,
    pub host: String,
    pub port: u16,
}

/// The SMTP server for common providers, from the address.
pub fn smtp_host_for(email: &str) -> Option<&'static str> {
    let domain = email.rsplit('@').next()?.to_ascii_lowercase();
    Some(match domain.as_str() {
        "gmail.com" | "googlemail.com" => "smtp.gmail.com",
        "aol.com" => "smtp.aol.com",
        "yahoo.com" | "ymail.com" => "smtp.mail.yahoo.com",
        "outlook.com" | "hotmail.com" | "live.com" | "msn.com" => "smtp.office365.com",
        "icloud.com" | "me.com" | "mac.com" => "smtp.mail.me.com",
        "fastmail.com" => "smtp.fastmail.com",
        _ => return None,
    })
}

/// One email ready to go, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
    pub reply_to: Option<String>,
}

fn mailbox(addr: &str) -> Result<Mailbox, String> {
    let a = addr.trim();
    if a.is_empty() || a.contains(['\r', '\n']) {
        return Err(format!("“{a}” isn't an email address."));
    }
    a.parse::<Mailbox>()
        .map_err(|_| format!("“{a}” isn't an email address."))
}

/// Check what the agent asked to send: real addresses, a subject, a body without blanks.
pub fn outgoing(
    to: &str,
    subject: &str,
    body: &str,
    reply_to: Option<&str>,
) -> Result<Outgoing, String> {
    let to: Vec<String> = to
        .split([',', ';'])
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_string)
        .collect();
    if to.is_empty() {
        return Err("An email needs `to`: the person's email address (read it from their app or ask them for it).".into());
    }
    if to.len() > MAX_RECIPIENTS {
        return Err(format!(
            "That's {} recipients; one email goes to at most {MAX_RECIPIENTS}.",
            to.len()
        ));
    }
    for a in &to {
        let m = mailbox(a)?;
        if !m.email.to_string().contains('.') {
            return Err(format!("“{a}” isn't a full email address."));
        }
    }
    let subject = subject.trim();
    if subject.is_empty() {
        return Err("An email needs a `subject`.".into());
    }
    if subject.chars().count() > MAX_SUBJECT || subject.contains(['\r', '\n']) {
        return Err("The subject must be one line of at most 200 characters.".into());
    }
    let body = body.trim();
    if body.is_empty() {
        return Err("An email needs a `body`.".into());
    }
    if body.chars().count() > MAX_BODY {
        return Err("That email is too long (20,000 characters at most).".into());
    }
    // "[Your name]", "[amount]": a blank nobody filled in would go out as is.
    for text in [subject, body] {
        if let Some(open) = text.find('[') {
            if text[open..].find(']').is_some_and(|close| close < 40) {
                return Err("The email has a [blank] in it. Fill it from their data (their name, the amount, the date) or leave that part out, then try again.".into());
            }
        }
    }
    let reply_to = match reply_to.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => {
            mailbox(r)?;
            Some(r.to_string())
        }
        None => None,
    };
    Ok(Outgoing {
        to,
        subject: subject.to_string(),
        body: body.to_string(),
        reply_to,
    })
}

/// The message as it goes on the wire, with a Message-ID on the sender's own domain.
pub fn build(acct: &SmtpAccount, out: &Outgoing) -> Result<(Message, String), String> {
    let from = mailbox(&acct.address)?;
    let domain = acct.address.rsplit('@').next().unwrap_or("localhost");
    let stamp = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
    let tag = {
        use sha2::Digest;
        let h = sha2::Sha256::digest(format!("{stamp}{}{}", out.subject, out.to.join(",")));
        h.iter()
            .take(6)
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let message_id = format!("<{stamp:x}.{tag}@{domain}>");
    let mut b = Message::builder()
        .from(from)
        .subject(out.subject.clone())
        .message_id(Some(message_id.clone()))
        .header(ContentType::TEXT_PLAIN);
    for a in &out.to {
        b = b.to(mailbox(a)?);
    }
    if let Some(r) = &out.reply_to {
        b = b.reply_to(mailbox(r)?);
    }
    let msg = b
        .body(out.body.clone())
        .map_err(|e| format!("Couldn't build that email: {e}"))?;
    Ok((msg, message_id))
}

/// How the connection is secured. There is no plain-text mode outside tests.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Security {
    /// TLS from the first byte (port 465).
    Implicit,
    /// Plain greeting, then STARTTLS is required before anything is sent (587, 25, 2525).
    StartTls,
    #[cfg(test)]
    Plain,
}

fn security_for(port: u16) -> Security {
    if port == 465 {
        Security::Implicit
    } else {
        Security::StartTls
    }
}

fn transport(
    acct: &SmtpAccount,
    sec: Security,
) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
    let builder = match sec {
        Security::Implicit => AsyncSmtpTransport::<Tokio1Executor>::relay(&acct.host),
        Security::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&acct.host),
        #[cfg(test)]
        Security::Plain => Ok(AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(
            acct.host.clone(),
        )),
    }
    .map_err(|e| format!("TLS setup for {}: {e}", acct.host))?;
    Ok(builder
        .port(acct.port)
        .credentials(Credentials::new(
            acct.address.clone(),
            acct.password.clone(),
        ))
        .timeout(Some(Duration::from_secs(20)))
        .build())
}

/// A send error in plain words, never echoing the password.
fn explain(acct: &SmtpAccount, e: lettre::transport::smtp::Error) -> String {
    let raw = e.to_string();
    let raw = if acct.password.len() >= 4 {
        raw.replace(&acct.password, "***")
    } else {
        raw
    };
    if e.is_permanent() && (raw.contains("535") || raw.to_lowercase().contains("auth")) {
        return format!("{} turned down the sign-in: check the app password in Settings → Connections → Email sending.", acct.host);
    }
    if e.is_timeout() {
        return format!("Couldn't reach {} (timed out).", acct.host);
    }
    format!("{} didn't take the email: {raw}", acct.host)
}

async fn send_with(acct: &SmtpAccount, out: &Outgoing, sec: Security) -> Result<String, String> {
    let (msg, id) = build(acct, out)?;
    transport(acct, sec)?
        .send(msg)
        .await
        .map_err(|e| explain(acct, e))?;
    Ok(id)
}

/// Send one email from their account. Returns the Message-ID.
pub async fn send(acct: &SmtpAccount, out: &Outgoing) -> Result<String, String> {
    // Tests talk to a mock server on localhost without TLS; real accounts never can.
    #[cfg(test)]
    if acct.host == "127.0.0.1" {
        return send_with(acct, out, Security::Plain).await;
    }
    send_with(acct, out, security_for(acct.port)).await
}

async fn check_with(acct: &SmtpAccount, sec: Security) -> Result<(), String> {
    match transport(acct, sec)?.test_connection().await {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("{} didn't answer.", acct.host)),
        Err(e) => Err(explain(acct, e)),
    }
}

/// The account from the vault, if one is set.
pub fn account(vault: &crate::vault::Vault) -> Option<SmtpAccount> {
    vault
        .named_secret(VAULT_NAME)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_str::<SmtpAccount>(&v).ok())
}

fn checked_account(
    address: &str,
    password: &str,
    host: Option<&str>,
    port: Option<u16>,
) -> Result<SmtpAccount, String> {
    let address = address.trim();
    if mailbox(address).is_err() || !address.contains('@') {
        return Err("Enter the full email address you send from.".into());
    }
    let password: String = password.chars().filter(|c| *c != ' ').collect();
    if password.is_empty() {
        return Err("Enter the app password for this address.".into());
    }
    let host = match host.map(str::trim).filter(|h| !h.is_empty()) {
        Some(h) => {
            if !h
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
                || !h.contains('.')
            {
                return Err(
                    "That mail server name doesn't look right (e.g. smtp.example.com).".into(),
                );
            }
            h.to_ascii_lowercase()
        }
        None => smtp_host_for(address)
            .ok_or("Kestrel doesn't know this provider's sending server — enter it (e.g. smtp.example.com).")?
            .to_string(),
    };
    let port = port.unwrap_or(587);
    if !matches!(port, 465 | 587 | 25 | 2525) {
        return Err("Use port 587 (STARTTLS) or 465 (TLS).".into());
    }
    Ok(SmtpAccount {
        host,
        port,
        address: address.to_string(),
        password,
    })
}

fn store(vault: &crate::vault::Vault, acct: &SmtpAccount) -> Result<SendingStatus, String> {
    vault
        .set_named_secret(
            VAULT_NAME,
            &serde_json::to_string(acct).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    Ok(status(vault))
}

/// Save a sending account after signing in once to check it works.
pub async fn connect(
    vault: &crate::vault::Vault,
    address: &str,
    password: &str,
    host: Option<&str>,
    port: Option<u16>,
) -> Result<SendingStatus, String> {
    let acct = checked_account(address, password, host, port)?;
    check_with(&acct, security_for(acct.port)).await?;
    store(vault, &acct)
}

pub fn status(vault: &crate::vault::Vault) -> SendingStatus {
    match account(vault) {
        Some(a) => SendingStatus {
            connected: true,
            address: a.address,
            host: a.host,
            port: a.port,
        },
        None => SendingStatus {
            connected: false,
            address: String::new(),
            host: String::new(),
            port: 0,
        },
    }
}

pub fn disconnect(vault: &crate::vault::Vault) -> Result<(), String> {
    vault
        .clear_named_secret(VAULT_NAME)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::vault::{MemoryStore, Vault};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    /// A one-connection SMTP server on localhost that accepts everything (or turns the
    /// sign-in down) and hands back the whole conversation.
    pub(crate) async fn mock_smtp(accept_auth: bool) -> (u16, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let h = tokio::spawn(async move {
            let (sock, _) = listener.accept().await.unwrap();
            let (r, mut w) = sock.into_split();
            let mut r = BufReader::new(r);
            let mut log = String::new();
            w.write_all(b"220 mock ESMTP\r\n").await.unwrap();
            let mut in_data = false;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).await.unwrap_or(0) == 0 {
                    break;
                }
                log.push_str(&line);
                if in_data {
                    if line == ".\r\n" {
                        in_data = false;
                        w.write_all(b"250 2.0.0 queued\r\n").await.unwrap();
                    }
                    continue;
                }
                let up = line.to_ascii_uppercase();
                let reply: &[u8] = if up.starts_with("EHLO") {
                    b"250-mock\r\n250 AUTH PLAIN LOGIN\r\n"
                } else if up.starts_with("AUTH") {
                    if accept_auth {
                        b"235 2.7.0 ok\r\n"
                    } else {
                        b"535 5.7.8 Authentication credentials invalid\r\n"
                    }
                } else if up.starts_with("DATA") {
                    in_data = true;
                    b"354 go ahead\r\n"
                } else if up.starts_with("QUIT") {
                    w.write_all(b"221 bye\r\n").await.unwrap();
                    break;
                } else {
                    b"250 ok\r\n"
                };
                w.write_all(reply).await.unwrap();
            }
            log
        });
        (port, h)
    }

    fn acct(port: u16) -> SmtpAccount {
        SmtpAccount {
            host: "127.0.0.1".into(),
            port,
            address: "owner@example.com".into(),
            password: "app-pass-1234".into(),
        }
    }

    #[test]
    fn checks_what_goes_out() {
        let o = outgoing(
            "jane@shop.com, lee@shop.com",
            "Invoice 12",
            "Hi Jane,\nHere's the link.",
            Some("me@x.com"),
        )
        .unwrap();
        assert_eq!(o.to, vec!["jane@shop.com", "lee@shop.com"]);
        assert_eq!(o.reply_to.as_deref(), Some("me@x.com"));
        assert!(outgoing("", "s", "b", None).is_err());
        assert!(outgoing("jane", "s", "b", None).is_err());
        assert!(outgoing("jane@shop", "s", "b", None).is_err());
        assert!(outgoing("jane@shop.com", "", "b", None).is_err());
        assert!(outgoing("jane@shop.com", "a\r\nBcc: x@y.com", "b", None).is_err());
        assert!(outgoing("jane@shop.com", "s", "Thanks, [Your name]", None).is_err());
        let many = (0..11)
            .map(|i| format!("p{i}@x.com"))
            .collect::<Vec<_>>()
            .join(",");
        assert!(outgoing(&many, "s", "b", None).is_err());
    }

    #[test]
    fn knows_common_servers_and_hides_the_password() {
        assert_eq!(smtp_host_for("a@gmail.com"), Some("smtp.gmail.com"));
        assert_eq!(smtp_host_for("a@unknown.biz"), None);
        let a = acct(587);
        assert!(!format!("{a:?}").contains("app-pass-1234"));
        assert_eq!(security_for(465), Security::Implicit);
        assert_eq!(security_for(587), Security::StartTls);
        assert!(checked_account("a@unknown.biz", "pw", None, None).is_err());
        assert!(checked_account("a@gmail.com", "pw", None, Some(8080)).is_err());
        let ok = checked_account("a@gmail.com", "abcd efgh", None, None).unwrap();
        assert_eq!(
            (ok.host.as_str(), ok.port, ok.password.as_str()),
            ("smtp.gmail.com", 587, "abcdefgh")
        );
    }

    #[test]
    fn status_never_shows_the_password() {
        let v = Vault::new(Box::new(MemoryStore::default()));
        assert!(!status(&v).connected);
        store(&v, &acct(587)).unwrap();
        let s = status(&v);
        assert!(s.connected);
        assert_eq!(s.address, "owner@example.com");
        assert!(!serde_json::to_string(&s).unwrap().contains("app-pass"));
        disconnect(&v).unwrap();
        assert!(!status(&v).connected);
    }

    #[tokio::test]
    async fn sends_through_the_server() {
        let (port, server) = mock_smtp(true).await;
        let out = outgoing(
            "jane@shop.com",
            "Your invoice",
            "Hi Jane,\nPay here: https://buy.stripe.com/x",
            Some("help@example.com"),
        )
        .unwrap();
        let id = send_with(&acct(port), &out, Security::Plain).await.unwrap();
        let log = server.await.unwrap();
        assert!(id.ends_with("@example.com>"), "{id}");
        assert!(log.contains("MAIL FROM:<owner@example.com>"), "{log}");
        assert!(log.contains("RCPT TO:<jane@shop.com>"), "{log}");
        assert!(log.contains("Subject: Your invoice"), "{log}");
        assert!(log.contains("Reply-To: help@example.com"), "{log}");
        assert!(log.contains("https://buy.stripe.com/x"), "{log}");
    }

    #[tokio::test]
    async fn a_refused_sign_in_is_explained_without_the_password() {
        let (port, _server) = mock_smtp(false).await;
        let e = check_with(&acct(port), Security::Plain).await.unwrap_err();
        assert!(e.contains("app password"), "{e}");
        assert!(!e.contains("app-pass-1234"), "{e}");
    }
}
