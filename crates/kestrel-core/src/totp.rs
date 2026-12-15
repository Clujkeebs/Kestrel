//! Two-step codes (RFC 6238 TOTP): the 6-digit codes authenticator apps show. Used for
//! Kestrel's own two-step sign-in and for the codes saved with logins in Passwords & cards.

use hmac::{Hmac, Mac};

/// RFC 4648 base32, no padding (what authenticator apps read).
pub fn base32(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    let (mut buf, mut bits) = (0u32, 0);
    for b in bytes {
        buf = (buf << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            out.push(A[((buf >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(A[((buf << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub fn base32_decode(s: &str) -> Option<Vec<u8>> {
    let (mut buf, mut bits, mut out) = (0u32, 0, vec![]);
    for c in s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '=' && *c != '-')
    {
        let v = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u32 - 'A' as u32,
            c @ '2'..='7' => c as u32 - '2' as u32 + 26,
            _ => return None,
        };
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            out.push((buf >> (bits - 8)) as u8);
            bits -= 8;
        }
    }
    Some(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algo {
    Sha1,
    Sha256,
    Sha512,
}

/// One authenticator entry: the key and how its codes are made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Totp {
    pub key: Vec<u8>,
    pub digits: u32,
    pub period: u64,
    pub algo: Algo,
}

fn hotp(key: &[u8], counter: u64, algo: Algo) -> u32 {
    fn mac<M: Mac + hmac::digest::KeyInit>(key: &[u8], msg: &[u8]) -> Vec<u8> {
        let mut m = <M as hmac::digest::KeyInit>::new_from_slice(key).expect("any key length");
        m.update(msg);
        m.finalize().into_bytes().to_vec()
    }
    let msg = counter.to_be_bytes();
    let h = match algo {
        Algo::Sha1 => mac::<Hmac<sha1::Sha1>>(key, &msg),
        Algo::Sha256 => mac::<Hmac<sha2::Sha256>>(key, &msg),
        Algo::Sha512 => mac::<Hmac<sha2::Sha512>>(key, &msg),
    };
    let o = (h[h.len() - 1] & 0xf) as usize;
    (u32::from(h[o] & 0x7f) << 24)
        | (u32::from(h[o + 1]) << 16)
        | (u32::from(h[o + 2]) << 8)
        | u32::from(h[o + 3])
}

/// The 6-digit SHA-1 code for one 30-second step (Kestrel's own two-step sign-in).
pub fn code(key: &[u8], step: i64) -> u32 {
    hotp(key, step as u64, Algo::Sha1) % 1_000_000
}

/// The step a typed code belongs to, allowing a phone clock 30 s off either way.
pub fn matches(secret: &str, typed: &str, unix: i64) -> Option<i64> {
    let digits: String = typed.chars().filter(char::is_ascii_digit).collect();
    let typed: u32 = (digits.len() == 6).then(|| digits.parse().ok())??;
    let key = base32_decode(secret)?;
    let now = unix / 30;
    (now - 1..=now + 1).find(|s| code(&key, *s) == typed)
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Totp {
    /// What a site shows when you turn on two-step sign-in: an `otpauth://totp/…` link (from
    /// its QR code) or the plain setup key ("JBSW Y3DP EHPK 3PXP").
    pub fn parse(input: &str) -> Result<Totp, String> {
        let input = input.trim();
        let bad = || {
            "That isn't a two-step key. Paste the setup key the site shows (letters A–Z and digits 2–7), or its otpauth:// link.".to_string()
        };
        let (mut secret, mut digits, mut period, mut algo) = (input.to_string(), 6, 30, Algo::Sha1);
        if let Some(rest) = input.strip_prefix("otpauth://") {
            if !rest.to_ascii_lowercase().starts_with("totp/") {
                return Err("Only time-based codes (TOTP) are supported.".into());
            }
            let query = rest.split_once('?').map(|(_, q)| q).unwrap_or("");
            secret.clear();
            for pair in query.split('&') {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                let v = pct_decode(v);
                match k.to_ascii_lowercase().as_str() {
                    "secret" => secret = v,
                    "digits" => digits = v.parse().map_err(|_| bad())?,
                    "period" => period = v.parse().map_err(|_| bad())?,
                    "algorithm" => {
                        algo = match v.to_ascii_uppercase().as_str() {
                            "SHA1" => Algo::Sha1,
                            "SHA256" => Algo::Sha256,
                            "SHA512" => Algo::Sha512,
                            _ => return Err(bad()),
                        }
                    }
                    _ => {}
                }
            }
        }
        let key = base32_decode(&secret).ok_or_else(bad)?;
        if key.len() < 10
            || key.len() > 128
            || !(6..=8).contains(&digits)
            || !(15..=120).contains(&period)
        {
            return Err(bad());
        }
        Ok(Totp {
            key,
            digits,
            period,
            algo,
        })
    }

    /// The code right now and the seconds it stays valid.
    pub fn now(&self, unix: u64) -> (String, u64) {
        let n = hotp(&self.key, unix / self.period, self.algo) % 10u32.pow(self.digits);
        (
            format!("{n:0width$}", width = self.digits as usize),
            self.period - unix % self.period,
        )
    }

    /// How it's stored: a plain otpauth link (round-trips through [`Totp::parse`]).
    pub fn to_uri(&self) -> String {
        let algo = match self.algo {
            Algo::Sha1 => "SHA1",
            Algo::Sha256 => "SHA256",
            Algo::Sha512 => "SHA512",
        };
        format!(
            "otpauth://totp/Kestrel?secret={}&digits={}&period={}&algorithm={algo}",
            base32(&self.key),
            self.digits,
            self.period
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_6238_vectors_and_typed_codes() {
        let key = b"12345678901234567890";
        assert_eq!(code(key, 59 / 30), 287_082);
        assert_eq!(code(key, 1_111_111_109 / 30), 81_804);
        let secret = base32(key);
        assert_eq!(base32_decode(&secret).unwrap(), key);
        assert_eq!(matches(&secret, "287 082", 59), Some(1));
        assert_eq!(
            matches(&secret, "287082", 59 + 30),
            Some(1),
            "a clock 30 s off"
        );
        assert_eq!(matches(&secret, "287082", 59 + 90), None);
        assert_eq!(matches(&secret, "12345", 59), None);
        // RFC 6238 appendix B, 8 digits, all three algorithms.
        let t = |algo, key: &[u8]| Totp {
            key: key.to_vec(),
            digits: 8,
            period: 30,
            algo,
        };
        assert_eq!(t(Algo::Sha1, key).now(59).0, "94287082");
        assert_eq!(
            t(Algo::Sha256, b"12345678901234567890123456789012")
                .now(59)
                .0,
            "46119246"
        );
        assert_eq!(
            t(
                Algo::Sha512,
                b"1234567890123456789012345678901234567890123456789012345678901234"
            )
            .now(59)
            .0,
            "90693936"
        );
    }

    #[test]
    fn setup_keys_and_links_parse() {
        let plain = Totp::parse("jbsw y3dp ehpk 3pxp jbsw y3dp").unwrap();
        assert_eq!(plain.digits, 6);
        assert_eq!(plain.period, 30);
        let link = Totp::parse(
            "otpauth://totp/GitHub:sam?secret=JBSWY3DPEHPK3PXPJBSWY3DP&issuer=GitHub&digits=6&period=30",
        )
        .unwrap();
        assert_eq!(link, plain);
        assert_eq!(Totp::parse(&plain.to_uri()).unwrap(), plain);
        let (code, left) = plain.now(1_000_000_000);
        assert_eq!(code.len(), 6);
        assert!((1..=30).contains(&left));
        for bad in [
            "",
            "hello!",
            "otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP",
            "AAAA",
        ] {
            assert!(Totp::parse(bad).is_err(), "{bad}");
        }
    }
}
