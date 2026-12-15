//! The password manager's plain logic: strong passwords on demand, how strong a saved
//! one is, a private fingerprint to spot one password used on several sites, and reading
//! the CSV that Chrome, 1Password and Bitwarden export. No storage here — that's
//! [`crate::wallet`].

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Random bytes from the OS.
fn random_bytes(n: usize) -> Vec<u8> {
    let hex = crate::realms::random_hex(n);
    (0..n)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0))
        .collect()
}

/// A new password: `len` characters (12–64) with lower and upper case, digits and symbols,
/// leaving out look-alikes (l, 1, I, O, 0) so it can be read off a screen.
pub fn generate(len: usize) -> Zeroizing<String> {
    const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const DIGIT: &[u8] = b"23456789";
    const SYMBOL: &[u8] = b"-_.!@#%+=?";
    let len = len.clamp(12, 64);
    let all: Vec<u8> = [LOWER, UPPER, DIGIT, SYMBOL].concat();
    loop {
        let mut out = Zeroizing::new(String::with_capacity(len));
        // Rejection sampling: no character more likely than another.
        let limit = 256 - (256 % all.len());
        while out.len() < len {
            for b in random_bytes(len * 2) {
                if (b as usize) < limit && out.len() < len {
                    out.push(all[b as usize % all.len()] as char);
                }
            }
        }
        let has = |set: &[u8]| out.bytes().any(|c| set.contains(&c));
        if has(LOWER) && has(UPPER) && has(DIGIT) && has(SYMBOL) {
            return out;
        }
    }
}

/// Passwords people pick most (and close variants): always weak, however long.
const COMMON: &[&str] = &[
    "password",
    "123456",
    "12345678",
    "123456789",
    "1234567890",
    "qwerty",
    "qwertyuiop",
    "abc123",
    "111111",
    "123123",
    "letmein",
    "welcome",
    "monkey",
    "dragon",
    "football",
    "baseball",
    "iloveyou",
    "admin",
    "login",
    "master",
    "sunshine",
    "princess",
    "shadow",
    "superman",
    "trustno1",
    "passw0rd",
    "starwars",
    "whatever",
    "freedom",
    "hello",
    "charlie",
    "donald",
    "michael",
    "jordan",
    "hunter",
    "secret",
    "zaq12wsx",
    "1q2w3e4r",
    "asdfghjkl",
    "computer",
    "internet",
    "changeme",
    "default",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    Weak,
    Fair,
    Strong,
}

impl Strength {
    pub fn as_str(self) -> &'static str {
        match self {
            Strength::Weak => "weak",
            Strength::Fair => "fair",
            Strength::Strong => "strong",
        }
    }
}

/// How hard a password is to guess, roughly: length times the kinds of characters in it,
/// and never better than weak for a common password with a few digits stuck on.
pub fn strength(pw: &str) -> Strength {
    let n = pw.chars().count();
    let lower = pw.to_lowercase();
    let core: String = lower
        .trim_end_matches(|c: char| c.is_ascii_digit() || "!.?@#$".contains(c))
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .to_string();
    if n < 8
        || COMMON.contains(&lower.as_str())
        || COMMON.contains(&core.as_str())
        || pw.chars().all(|c| pw.starts_with(c))
    {
        return Strength::Weak;
    }
    let kinds = [
        pw.chars().any(|c| c.is_ascii_lowercase()),
        pw.chars().any(|c| c.is_ascii_uppercase()),
        pw.chars().any(|c| c.is_ascii_digit()),
        pw.chars().any(|c| !c.is_ascii_alphanumeric()),
    ]
    .iter()
    .filter(|k| **k)
    .count();
    match (n, kinds) {
        (16.., 2..) | (12.., 3..) => Strength::Strong,
        (10.., 2..) | (8.., 3..) => Strength::Fair,
        _ => Strength::Weak,
    }
}

/// A short private fingerprint of a password, salted per vault: equal fingerprints mean the
/// same password, but the fingerprint can't be turned back into it.
pub fn fingerprint(salt: &str, pw: &str) -> String {
    let mut h = Sha256::new();
    h.update(salt.as_bytes());
    h.update([0u8]);
    h.update(pw.as_bytes());
    h.finalize()[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One login read from an export.
pub struct ImportRow {
    pub label: String,
    pub site: String,
    pub username: String,
    pub password: Zeroizing<String>,
    /// Bitwarden's `login_totp` / 1Password's `OTPAuth`: the two-step key, if exported.
    pub totp: Zeroizing<String>,
}

/// RFC 4180 CSV: quoted fields, doubled quotes, newlines inside quotes.
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![];
    let mut row = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    rows
}

/// Logins from a password export: Chrome / Edge / Brave (`name,url,username,password`),
/// 1Password (`Title,Url,Username,Password`), Bitwarden (`login_uri,login_username,
/// login_password`), Firefox (`url,username,password`) and most others with similar headers.
/// Rows without a website or password come back empty, for the caller to count as skipped.
pub fn parse_export(text: &str) -> Result<Vec<ImportRow>, String> {
    let rows = csv_rows(text);
    let Some((head, body)) = rows.split_first() else {
        return Err("That file is empty.".into());
    };
    let head: Vec<String> = head
        .iter()
        .map(|h| h.trim().to_ascii_lowercase().replace([' ', '-'], "_"))
        .collect();
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let (Some(url), Some(pass)) = (
        col(&[
            "url",
            "login_uri",
            "website",
            "web_site",
            "site",
            "uri",
            "urls",
            "login_url",
        ]),
        col(&["password", "login_password", "pass"]),
    ) else {
        return Err(
            "That doesn't look like a password export — it needs a website and a password column. Export a CSV from Chrome (Settings → Passwords → Export), 1Password or Bitwarden.".into(),
        );
    };
    let user = col(&[
        "username",
        "login_username",
        "user",
        "email",
        "login",
        "user_name",
    ]);
    let name = col(&["name", "title", "label"]);
    let otp = col(&["login_totp", "totp", "otpauth", "otp", "one_time_password"]);
    let kind = col(&["type"]);
    let cell = |r: &Vec<String>, i: Option<usize>| -> String {
        i.and_then(|i| r.get(i))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    Ok(body
        .iter()
        .filter(|r| {
            // Bitwarden puts notes and cards in the same file.
            kind.is_none_or(|k| {
                r.get(k)
                    .is_none_or(|t| t.trim().is_empty() || t.trim() == "login")
            })
        })
        .filter_map(|r| {
            let password = Zeroizing::new(r.get(pass)?.to_string());
            // 1Password lists several addresses in one cell: the first one.
            let site = cell(r, Some(url))
                .split([',', ' ', '\n'])
                .find(|s| !s.is_empty())
                .unwrap_or("")
                .to_string();
            Some(ImportRow {
                label: cell(r, name),
                site,
                username: cell(r, user),
                password,
                totp: Zeroizing::new(cell(r, otp)),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_passwords_are_long_mixed_and_different() {
        let a = generate(20);
        let b = generate(20);
        assert_eq!(a.chars().count(), 20);
        assert_ne!(*a, *b);
        assert_eq!(strength(&a), Strength::Strong);
        assert_eq!(generate(3).len(), 12, "never shorter than 12");
        assert!(!a.contains(['l', '1', 'I', 'O', '0']));
    }

    #[test]
    fn common_and_short_passwords_are_weak() {
        for pw in [
            "password123",
            "Password1!",
            "qwerty",
            "abc",
            "aaaaaaaaaaaa",
            "123456789",
        ] {
            assert_eq!(strength(pw), Strength::Weak, "{pw}");
        }
        assert_eq!(strength("bluehouse42"), Strength::Fair);
        assert_eq!(strength("correct-horse-battery-staple"), Strength::Strong);
        assert_eq!(strength("T7#kq9!vR2pz"), Strength::Strong);
    }

    #[test]
    fn same_password_same_fingerprint_only_within_a_vault() {
        assert_eq!(fingerprint("s", "hunter2"), fingerprint("s", "hunter2"));
        assert_ne!(fingerprint("s", "hunter2"), fingerprint("s", "hunter3"));
        assert_ne!(fingerprint("s", "hunter2"), fingerprint("t", "hunter2"));
    }

    #[test]
    fn reads_chrome_1password_and_bitwarden_exports() {
        let chrome = "name,url,username,password,note\ngithub.com,https://github.com/login,sam,\"pa,ss\"\"word\",\nexample.com,https://example.com/,,,\n";
        let r = parse_export(chrome).unwrap();
        assert_eq!(r.len(), 2);
        assert!(
            r[1].password.is_empty(),
            "a row without a password comes back empty"
        );
        assert_eq!(r[0].site, "https://github.com/login");
        assert_eq!(r[0].username, "sam");
        assert_eq!(&*r[0].password, "pa,ss\"word");

        let op = "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\r\neBay,\"https://ebay.com, https://signin.ebay.com\",sam@x.com,s3cret!,,false,false,,\r\n";
        let r = parse_export(op).unwrap();
        assert_eq!(
            (r[0].label.as_str(), r[0].site.as_str()),
            ("eBay", "https://ebay.com")
        );

        let bw = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,,login,Netflix,,,0,https://netflix.com,me,pw1,\n,,note,Secret note,hi,,0,,,,\n";
        let r = parse_export(bw).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].label, "Netflix");

        assert!(parse_export("a,b\n1,2\n").is_err());
    }
}
