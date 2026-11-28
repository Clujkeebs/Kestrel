//! Web push: notifications on the operator's iPad, iPhone, Android or computer, even
//! when Kestrel isn't open (an installed home-screen app on iOS 16.4+).
//!
//! Pure Rust, no third-party push service sees the content: messages are encrypted for
//! each device (RFC 8291, aes128gcm) and the request is signed with this server's VAPID
//! key (RFC 8292), kept in `/data/push.key`. Browser vendors' push services (Apple,
//! Google, Mozilla) only relay the ciphertext.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One browser's push subscription (what `PushSubscription.toJSON()` gives).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Subscription {
    pub endpoint: String,
    pub keys: SubKeys,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SubKeys {
    pub p256dh: String,
    pub auth: String,
}

/// Push endpoints we deliver to: the browser vendors' push services only.
const ALLOWED_HOSTS: &[&str] = &[
    "web.push.apple.com",
    "fcm.googleapis.com",
    "updates.push.services.mozilla.com",
    "wns2-",
    "notify.windows.com",
];

fn endpoint_ok(endpoint: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(endpoint) else {
        return false;
    };
    u.scheme() == "https"
        && u.host_str().is_some_and(|h| {
            ALLOWED_HOSTS.iter().any(|a| {
                h == *a || h.ends_with(&format!(".{a}")) || (a.ends_with('-') && h.starts_with(a))
            })
        })
}

impl Subscription {
    pub fn validate(&self) -> Result<(), String> {
        if !endpoint_ok(&self.endpoint) || self.endpoint.len() > 1024 {
            return Err("That isn't a browser push endpoint.".into());
        }
        let p = B64
            .decode(self.keys.p256dh.trim_end_matches('='))
            .map_err(|_| "bad p256dh key")?;
        let a = B64
            .decode(self.keys.auth.trim_end_matches('='))
            .map_err(|_| "bad auth secret")?;
        if p.len() != 65 || PublicKey::from_sec1_bytes(&p).is_err() || a.len() != 16 {
            return Err("The push subscription keys are malformed.".into());
        }
        Ok(())
    }
}

/// RFC 8291 aes128gcm body for one device. `salt` and the ephemeral key are random per message.
pub fn encrypt(
    sub: &Subscription,
    plaintext: &[u8],
    as_secret: &SecretKey,
    salt: [u8; 16],
) -> Result<Vec<u8>, String> {
    let ua_pub_bytes = B64
        .decode(sub.keys.p256dh.trim_end_matches('='))
        .map_err(|e| e.to_string())?;
    let auth = B64
        .decode(sub.keys.auth.trim_end_matches('='))
        .map_err(|e| e.to_string())?;
    let ua_pub = PublicKey::from_sec1_bytes(&ua_pub_bytes).map_err(|e| e.to_string())?;
    let as_pub_bytes = as_secret
        .public_key()
        .to_encoded_point(false)
        .as_bytes()
        .to_vec();
    let shared = p256::ecdh::diffie_hellman(as_secret.to_nonzero_scalar(), ua_pub.as_affine());

    // IKM = HKDF(auth_secret, ecdh_secret, "WebPush: info\0" || ua_public || as_public)
    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(&ua_pub_bytes);
    key_info.extend_from_slice(&as_pub_bytes);
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&auth), shared.raw_secret_bytes())
        .expand(&key_info, &mut ikm)
        .map_err(|e| e.to_string())?;
    let hk = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek)
        .map_err(|e| e.to_string())?;
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce)
        .map_err(|e| e.to_string())?;

    let mut record = plaintext.to_vec();
    record.push(0x02); // last (and only) record
    let ct = Aes128Gcm::new_from_slice(&cek)
        .map_err(|e| e.to_string())?
        .encrypt(Nonce::from_slice(&nonce), record.as_ref())
        .map_err(|e| e.to_string())?;

    let mut body = Vec::with_capacity(16 + 4 + 1 + 65 + ct.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&4096u32.to_be_bytes());
    body.push(as_pub_bytes.len() as u8);
    body.extend_from_slice(&as_pub_bytes);
    body.extend_from_slice(&ct);
    Ok(body)
}

/// The server's VAPID identity plus every account's device subscriptions.
pub struct Push {
    key: SigningKey,
    dir: PathBuf,
    lock: Mutex<()>,
    http: reqwest::Client,
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    let hex = kestrel_core::realms::random_hex(N);
    for (i, chunk) in hex.as_bytes().chunks(2).enumerate().take(N) {
        b[i] = u8::from_str_radix(std::str::from_utf8(chunk).unwrap_or("00"), 16).unwrap_or(0);
    }
    b
}

impl Push {
    /// Load (or create) `push.key` in the data folder.
    pub fn open(data: &Path) -> Result<Self, String> {
        let path = data.join("push.key");
        let key = match std::fs::read(&path) {
            Ok(b) if b.len() == 32 => SigningKey::from_slice(&b).map_err(|e| e.to_string())?,
            _ => {
                let secret = SecretKey::from_slice(&random::<32>()).map_err(|e| e.to_string())?;
                let k = SigningKey::from(secret);
                crate::write_private_bytes(&path, &k.to_bytes()).map_err(|e| e.to_string())?;
                k
            }
        };
        Ok(Self {
            key,
            dir: data.join("users"),
            lock: Mutex::new(()),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .map_err(|e| e.to_string())?,
        })
    }

    /// The public key browsers subscribe with (`applicationServerKey`), base64url.
    pub fn public_key(&self) -> String {
        B64.encode(self.key.verifying_key().to_encoded_point(false).as_bytes())
    }

    fn file(&self, account: &str) -> PathBuf {
        self.dir.join(account).join("push.json")
    }

    pub fn subscriptions(&self, account: &str) -> Vec<Subscription> {
        std::fs::read(self.file(account))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save(&self, account: &str, subs: &[Subscription]) -> Result<(), String> {
        let json = serde_json::to_vec(subs).map_err(|e| e.to_string())?;
        crate::write_private_bytes(&self.file(account), &json).map_err(|e| e.to_string())
    }

    /// Add a device (max 10 per account; the oldest goes first).
    pub fn subscribe(&self, account: &str, sub: Subscription) -> Result<usize, String> {
        sub.validate()?;
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut subs = self.subscriptions(account);
        subs.retain(|s| s.endpoint != sub.endpoint);
        subs.push(sub);
        while subs.len() > 10 {
            subs.remove(0);
        }
        self.save(account, &subs)?;
        Ok(subs.len())
    }

    pub fn unsubscribe(&self, account: &str, endpoint: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut subs = self.subscriptions(account);
        subs.retain(|s| s.endpoint != endpoint);
        self.save(account, &subs)
    }

    fn vapid(&self, endpoint: &str) -> Result<String, String> {
        let u = reqwest::Url::parse(endpoint).map_err(|e| e.to_string())?;
        let aud = format!("{}://{}", u.scheme(), u.host_str().unwrap_or_default());
        let exp = kestrel_core::realms::now_ms() / 1000 + 12 * 3600;
        let header = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let sub =
            std::env::var("KESTREL_PUSH_CONTACT").unwrap_or_else(|_| "https://kestrel.sh".into());
        let claims =
            B64.encode(serde_json::json!({ "aud": aud, "exp": exp, "sub": sub }).to_string());
        let unsigned = format!("{header}.{claims}");
        let sig: Signature = self.key.sign(unsigned.as_bytes());
        Ok(format!(
            "vapid t={unsigned}.{}, k={}",
            B64.encode(sig.to_bytes()),
            self.public_key()
        ))
    }

    /// Send a notification to every device of an account. Gone devices are dropped.
    /// Returns how many devices accepted it.
    pub async fn notify(&self, account: &str, title: &str, body: &str, tag: &str) -> usize {
        let subs = self.subscriptions(account);
        if subs.is_empty() {
            return 0;
        }
        let payload = serde_json::json!({
            "title": title.chars().take(120).collect::<String>(),
            "body": body.chars().take(400).collect::<String>(),
            "tag": tag,
        })
        .to_string();
        let mut sent = 0;
        let mut gone = vec![];
        for s in subs {
            let Ok(secret) = SecretKey::from_slice(&random::<32>()) else {
                continue;
            };
            let Ok(body) = encrypt(&s, payload.as_bytes(), &secret, random::<16>()) else {
                continue;
            };
            let Ok(auth) = self.vapid(&s.endpoint) else {
                continue;
            };
            let r = self
                .http
                .post(&s.endpoint)
                .header("Content-Encoding", "aes128gcm")
                .header("Content-Type", "application/octet-stream")
                .header("TTL", "86400")
                .header("Urgency", "normal")
                .header("Authorization", auth)
                .body(body)
                .send()
                .await;
            match r {
                Ok(resp) if resp.status().is_success() => sent += 1,
                Ok(resp) if matches!(resp.status().as_u16(), 404 | 410) => gone.push(s.endpoint),
                _ => {}
            }
        }
        for e in gone {
            let _ = self.unsubscribe(account, &e);
        }
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decrypt as the browser would, to prove the encryption round-trips.
    fn decrypt(ua_secret: &SecretKey, auth: &[u8], body: &[u8]) -> Vec<u8> {
        let salt = &body[..16];
        let idlen = body[20] as usize;
        let as_pub = &body[21..21 + idlen];
        let ct = &body[21 + idlen..];
        let ua_pub = ua_secret
            .public_key()
            .to_encoded_point(false)
            .as_bytes()
            .to_vec();
        let shared = p256::ecdh::diffie_hellman(
            ua_secret.to_nonzero_scalar(),
            PublicKey::from_sec1_bytes(as_pub).unwrap().as_affine(),
        );
        let mut info = b"WebPush: info\0".to_vec();
        info.extend_from_slice(&ua_pub);
        info.extend_from_slice(as_pub);
        let mut ikm = [0u8; 32];
        Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes())
            .expand(&info, &mut ikm)
            .unwrap();
        let hk = Hkdf::<Sha256>::new(Some(salt), &ikm);
        let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
        hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek)
            .unwrap();
        hk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
        let mut pt = Aes128Gcm::new_from_slice(&cek)
            .unwrap()
            .decrypt(Nonce::from_slice(&nonce), ct)
            .unwrap();
        assert_eq!(pt.pop(), Some(0x02));
        pt
    }

    #[test]
    fn push_messages_round_trip_and_endpoints_are_checked() {
        let ua = SecretKey::from_slice(&random::<32>()).unwrap();
        let auth = random::<16>();
        let sub = Subscription {
            endpoint: "https://web.push.apple.com/QGuQyavXutnMH1".into(),
            keys: SubKeys {
                p256dh: B64.encode(ua.public_key().to_encoded_point(false).as_bytes()),
                auth: B64.encode(auth),
            },
        };
        sub.validate().unwrap();
        let body = encrypt(
            &sub,
            b"{\"title\":\"Routine done\"}",
            &SecretKey::from_slice(&random::<32>()).unwrap(),
            random::<16>(),
        )
        .unwrap();
        assert_eq!(decrypt(&ua, &auth, &body), b"{\"title\":\"Routine done\"}");
        for bad in [
            "http://web.push.apple.com/x",
            "https://evil.example/x",
            "https://169.254.169.254/x",
        ] {
            assert!(
                Subscription {
                    endpoint: bad.into(),
                    ..sub.clone()
                }
                .validate()
                .is_err(),
                "{bad}"
            );
        }
        assert!(endpoint_ok("https://fcm.googleapis.com/fcm/send/abc"));

        let dir =
            std::env::temp_dir().join(format!("kestrel-push-{}", kestrel_core::realms::now_ms()));
        std::fs::create_dir_all(dir.join("users").join("acct_1")).unwrap();
        let p = Push::open(&dir).unwrap();
        assert_eq!(B64.decode(p.public_key()).unwrap().len(), 65);
        assert_eq!(
            Push::open(&dir).unwrap().public_key(),
            p.public_key(),
            "the key persists"
        );
        assert_eq!(p.subscribe("acct_1", sub.clone()).unwrap(), 1);
        assert_eq!(
            p.subscribe("acct_1", sub.clone()).unwrap(),
            1,
            "same device once"
        );
        let jwt = p.vapid(&sub.endpoint).unwrap();
        assert!(jwt.starts_with("vapid t=") && jwt.contains(", k="));
        p.unsubscribe("acct_1", &sub.endpoint).unwrap();
        assert!(p.subscriptions("acct_1").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
