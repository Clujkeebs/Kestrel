//! Passkeys (WebAuthn): sign in with Face ID, Touch ID, Windows Hello or a security key.
//!
//! Deterministic checks only, no attestation (the browser registering the key is the one
//! signed in with the password). Registration takes the public key the browser reports
//! (`getPublicKey()`, SPKI DER) and checks the authenticator data names this server and the
//! same credential id. Sign-in checks the challenge, the origin, the server's RP id hash,
//! that the person was verified (biometric or PIN), and the signature.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// ES256, EdDSA and RS256: what every passkey provider uses.
pub const ALGS: [i64; 3] = [-7, -8, -257];

const CHALLENGE_LIFE: Duration = Duration::from_secs(300);

/// What a challenge was issued for.
#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    /// Sign in (no account yet).
    Login,
    /// Add a passkey to this account.
    Register(String),
}

struct Issued {
    purpose: Purpose,
    rp_id: String,
    at: Instant,
}

fn issued() -> std::sync::MutexGuard<'static, HashMap<String, Issued>> {
    static M: OnceLock<Mutex<HashMap<String, Issued>>> = OnceLock::new();
    M.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// A fresh challenge (base64url) for this purpose on this host. Each works once, for 5 minutes.
pub fn challenge(purpose: Purpose, rp_id: &str) -> String {
    let mut bytes = [0u8; 32];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes);
    let c = URL_SAFE_NO_PAD.encode(bytes);
    let mut m = issued();
    m.retain(|_, v| v.at.elapsed() < CHALLENGE_LIFE);
    if m.len() > 20_000 {
        m.clear();
    }
    m.insert(
        c.clone(),
        Issued {
            purpose,
            rp_id: rp_id.to_string(),
            at: Instant::now(),
        },
    );
    c
}

/// Use up a challenge: what it was for, if it's live and was issued for this host.
fn take(c: &str, rp_id: &str) -> Option<Purpose> {
    let v = issued().remove(c)?;
    (v.at.elapsed() < CHALLENGE_LIFE && v.rp_id == rp_id).then_some(v.purpose)
}

pub fn b64(s: &str) -> Result<Vec<u8>, String> {
    URL_SAFE_NO_PAD
        .decode(s.trim_end_matches('='))
        .map_err(|_| "That passkey answer was garbled.".to_string())
}

/// The RP id is the host without a port; the origin the browser reports must match it.
pub fn rp_id(host: &str) -> String {
    let h = host.trim().to_ascii_lowercase();
    match h.rsplit_once(':') {
        Some((name, port)) if port.chars().all(|c| c.is_ascii_digit()) && !name.ends_with(']') => {
            name.to_string()
        }
        _ => h,
    }
}

pub fn origin(host: &str, https: bool) -> String {
    format!(
        "{}://{}",
        if https { "https" } else { "http" },
        host.trim().to_ascii_lowercase()
    )
}

/// Checks clientDataJSON; returns the challenge's purpose and SHA-256 of the JSON.
fn client_data(
    raw: &[u8],
    typ: &str,
    rp_id: &str,
    origin: &str,
) -> Result<(Purpose, [u8; 32]), String> {
    let v: serde_json::Value =
        serde_json::from_slice(raw).map_err(|_| "That passkey answer was garbled.".to_string())?;
    if v["type"].as_str() != Some(typ) {
        return Err("That passkey answer was for something else.".into());
    }
    if v["origin"].as_str().map(str::to_ascii_lowercase).as_deref() != Some(origin) {
        return Err("That passkey answer came from another site.".into());
    }
    if v["crossOrigin"].as_bool() == Some(true) {
        return Err("That passkey answer came from another site.".into());
    }
    let purpose = take(v["challenge"].as_str().unwrap_or(""), rp_id)
        .ok_or("That passkey request ran out. Try again.")?;
    Ok((purpose, Sha256::digest(raw).into()))
}

/// Flags and counter from authenticator data, after checking it's for this server and the
/// person was present and verified.
fn auth_data(ad: &[u8], rp_id: &str) -> Result<(u8, u32), String> {
    if ad.len() < 37 {
        return Err("That passkey answer was garbled.".into());
    }
    if ad[..32] != Sha256::digest(rp_id.as_bytes())[..] {
        return Err("That passkey belongs to another site.".into());
    }
    let flags = ad[32];
    if flags & 0x01 == 0 || flags & 0x04 == 0 {
        return Err("The passkey didn't confirm it was you (Face ID, fingerprint or PIN).".into());
    }
    Ok((flags, u32::from_be_bytes([ad[33], ad[34], ad[35], ad[36]])))
}

/// One DER element at the start of `d`: (tag, content, rest).
fn der(d: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let tag = *d.first()?;
    let first = *d.get(1)? as usize;
    let (len, hdr) = if first < 0x80 {
        (first, 2)
    } else {
        let n = first & 0x7f;
        if n == 0 || n > 3 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | *d.get(2 + i)? as usize;
        }
        (len, 2 + n)
    };
    let end = hdr.checked_add(len)?;
    Some((tag, d.get(hdr..end)?, d.get(end..)?))
}

/// The key bytes inside a SubjectPublicKeyInfo (the BIT STRING's content).
fn spki_key(spki: &[u8]) -> Option<&[u8]> {
    let (0x30, inner, _) = der(spki)? else {
        return None;
    };
    let (0x30, _alg, rest) = der(inner)? else {
        return None;
    };
    let (0x03, bits, _) = der(rest)? else {
        return None;
    };
    match bits.split_first()? {
        (0, key) if !key.is_empty() => Some(key),
        _ => None,
    }
}

/// Checks a signature with a stored key.
pub fn verify(alg: i64, spki: &[u8], msg: &[u8], sig: &[u8]) -> bool {
    use ring::signature::{
        UnparsedPublicKey, ECDSA_P256_SHA256_ASN1, ED25519, RSA_PKCS1_2048_8192_SHA256,
    };
    let Some(key) = spki_key(spki) else {
        return false;
    };
    match alg {
        -7 => UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, key)
            .verify(msg, sig)
            .is_ok(),
        -8 => UnparsedPublicKey::new(&ED25519, key)
            .verify(msg, sig)
            .is_ok(),
        -257 => UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, key)
            .verify(msg, sig)
            .is_ok(),
        _ => false,
    }
}

/// A new passkey, checked and ready to keep.
pub struct NewKey {
    pub account: String,
    pub id: String,
    pub alg: i64,
    pub spki: Vec<u8>,
    pub count: u32,
}

/// Checks a registration (`navigator.credentials.create`) answer.
#[allow(clippy::too_many_arguments)]
pub fn register(
    rp_id: &str,
    origin: &str,
    id: &str,
    client_json: &[u8],
    auth: &[u8],
    spki: &[u8],
    alg: i64,
) -> Result<NewKey, String> {
    let (purpose, _) = client_data(client_json, "webauthn.create", rp_id, origin)?;
    let Purpose::Register(account) = purpose else {
        return Err("That passkey request was for signing in.".into());
    };
    let (flags, count) = auth_data(auth, rp_id)?;
    if flags & 0x40 == 0 || auth.len() < 55 {
        return Err("That passkey answer was garbled.".into());
    }
    let n = u16::from_be_bytes([auth[53], auth[54]]) as usize;
    let cred = auth
        .get(55..55 + n)
        .ok_or("That passkey answer was garbled.")?;
    if b64(id)? != cred || cred.is_empty() || cred.len() > 1023 {
        return Err("That passkey answer was garbled.".into());
    }
    if !ALGS.contains(&alg) || spki_key(spki).is_none() {
        return Err("This passkey uses a kind of key Kestrel can't check yet.".into());
    }
    Ok(NewKey {
        account,
        id: URL_SAFE_NO_PAD.encode(cred),
        alg,
        spki: spki.to_vec(),
        count,
    })
}

/// Checks a sign-in (`navigator.credentials.get`) answer against the stored key; returns the
/// authenticator's new counter.
#[allow(clippy::too_many_arguments)]
pub fn login(
    rp_id: &str,
    origin: &str,
    client_json: &[u8],
    auth: &[u8],
    sig: &[u8],
    alg: i64,
    spki: &[u8],
    stored_count: u32,
) -> Result<u32, String> {
    let (purpose, hash) = client_data(client_json, "webauthn.get", rp_id, origin)?;
    if purpose != Purpose::Login {
        return Err("That passkey request was for something else.".into());
    }
    let (_, count) = auth_data(auth, rp_id)?;
    let mut msg = auth.to_vec();
    msg.extend_from_slice(&hash);
    if !verify(alg, spki, &msg, sig) {
        return Err("That passkey didn't match.".into());
    }
    // A counter that goes backwards means a copied key (synced passkeys always send 0).
    if (count != 0 || stored_count != 0) && count <= stored_count {
        return Err(
            "That passkey looks copied. Remove it in Settings → Account and add it again.".into(),
        );
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};

    fn spki_for(point: &[u8]) -> Vec<u8> {
        // SEQ { SEQ { ecPublicKey, prime256v1 }, BIT STRING { 0, point } }
        let alg = [
            0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
            0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07,
        ];
        let mut bits = vec![0x03, (point.len() + 1) as u8, 0x00];
        bits.extend_from_slice(point);
        let mut out = vec![0x30, (alg.len() + bits.len()) as u8];
        out.extend_from_slice(&alg);
        out.extend_from_slice(&bits);
        out
    }

    fn auth(rp: &str, flags: u8, count: u32, cred: Option<&[u8]>) -> Vec<u8> {
        let mut a = Sha256::digest(rp.as_bytes()).to_vec();
        a.push(flags);
        a.extend_from_slice(&count.to_be_bytes());
        if let Some(c) = cred {
            a.extend_from_slice(&[0u8; 16]);
            a.extend_from_slice(&(c.len() as u16).to_be_bytes());
            a.extend_from_slice(c);
        }
        a
    }

    fn cdj(typ: &str, ch: &str, origin: &str) -> Vec<u8> {
        serde_json::json!({ "type": typ, "challenge": ch, "origin": origin })
            .to_string()
            .into_bytes()
    }

    #[test]
    fn a_passkey_registers_and_signs_in_only_on_its_own_site() {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
            .unwrap();
        let spki = spki_for(kp.public_key().as_ref());
        let (rp, org) = ("kestrel.example.com", "https://kestrel.example.com");
        let cred = [7u8; 16];
        let id = URL_SAFE_NO_PAD.encode(cred);

        // Registration.
        let ch = challenge(Purpose::Register("acct_1".into()), rp);
        let key = register(
            rp,
            org,
            &id,
            &cdj("webauthn.create", &ch, org),
            &auth(rp, 0x45, 0, Some(&cred)),
            &spki,
            -7,
        )
        .unwrap();
        assert_eq!(key.account, "acct_1");
        // The same challenge doesn't work twice.
        assert!(register(
            rp,
            org,
            &id,
            &cdj("webauthn.create", &ch, org),
            &auth(rp, 0x45, 0, Some(&cred)),
            &spki,
            -7
        )
        .is_err());

        // Sign-in.
        let sign = |ch: &str, origin: &str, rp_in_auth: &str, flags: u8, count: u32| {
            let cj = cdj("webauthn.get", ch, origin);
            let ad = auth(rp_in_auth, flags, count, None);
            let mut msg = ad.clone();
            msg.extend_from_slice(&Sha256::digest(&cj));
            let sig = kp.sign(&rng, &msg).unwrap();
            (cj, ad, sig.as_ref().to_vec())
        };
        let ch = challenge(Purpose::Login, rp);
        let (cj, ad, sig) = sign(&ch, org, rp, 0x05, 3);
        assert_eq!(login(rp, org, &cj, &ad, &sig, -7, &key.spki, 0), Ok(3));

        // Another site, an unverified person, a replayed counter, a bad signature: all refused.
        let ch = challenge(Purpose::Login, rp);
        let (cj, ad, sig) = sign(&ch, "https://evil.example", rp, 0x05, 4);
        assert!(login(rp, org, &cj, &ad, &sig, -7, &key.spki, 3).is_err());
        let ch = challenge(Purpose::Login, rp);
        let (cj, ad, sig) = sign(&ch, org, "evil.example", 0x05, 4);
        assert!(login(rp, org, &cj, &ad, &sig, -7, &key.spki, 3).is_err());
        let ch = challenge(Purpose::Login, rp);
        let (cj, ad, sig) = sign(&ch, org, rp, 0x01, 4);
        assert!(login(rp, org, &cj, &ad, &sig, -7, &key.spki, 3).is_err());
        let ch = challenge(Purpose::Login, rp);
        let (cj, ad, sig) = sign(&ch, org, rp, 0x05, 2);
        assert!(login(rp, org, &cj, &ad, &sig, -7, &key.spki, 3).is_err());
        let ch = challenge(Purpose::Login, rp);
        let (cj, ad, mut sig) = sign(&ch, org, rp, 0x05, 9);
        sig[10] ^= 1;
        assert!(login(rp, org, &cj, &ad, &sig, -7, &key.spki, 3).is_err());
        // A challenge from another host doesn't work here.
        let ch = challenge(Purpose::Login, "other.example.com");
        let (cj, ad, sig) = sign(&ch, org, rp, 0x05, 9);
        assert!(login(rp, org, &cj, &ad, &sig, -7, &key.spki, 3).is_err());
    }

    #[test]
    fn rp_id_drops_the_port() {
        assert_eq!(rp_id("Localhost:8787"), "localhost");
        assert_eq!(rp_id("kestrel.sh"), "kestrel.sh");
        assert_eq!(origin("localhost:8787", false), "http://localhost:8787");
    }
}
