//! Worked-out fields in built apps (`compute: (r) => r.price - r.paid`), kept true in storage.
//!
//! An app shows its computed fields itself, but Spotlight, widgets and agents read the stored
//! rows. So every write fills in the plain arithmetic ones here, deterministically: field
//! references, numbers, `+ - * /`, parentheses, `Number(…)`, `a || b`, and a `cond ? x : ""`
//! guard. Anything else (method calls, strings, dates) is left exactly as stored.

use serde_json::Value;

/// One computed field: its key and the expression its value comes from.
struct Calc {
    key: String,
    arg: String,
    body: String,
}

/// The arithmetic computed fields declared in an app's source.
fn calcs(source: &str) -> Vec<Calc> {
    let mut out: Vec<Calc> = Vec::new();
    for (at, _) in source.match_indices("compute") {
        let before = &source[..at];
        let obj = &before[before.rfind('{').map_or(0, |i| i + 1)..];
        let Some(key) = quoted_after(obj, "key") else {
            continue;
        };
        let rest = &source[at + "compute".len()..];
        let Some(arrow) = rest.find("=>") else {
            continue;
        };
        // "(r) =>" or "r =>", after an optional ":".
        let head = rest[..arrow]
            .trim()
            .trim_start_matches(':')
            .trim()
            .trim_start_matches('(')
            .trim_end()
            .trim_end_matches(')')
            .trim();
        if head.is_empty() || !head.chars().all(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let body = &rest[arrow + 2..];
        let mut depth = 0i32;
        let mut end = body.len();
        for (i, c) in body.char_indices() {
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => {
                    end = i;
                    break;
                }
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        if out.iter().any(|c| c.key == key) {
            continue;
        }
        out.push(Calc {
            key,
            arg: head.to_string(),
            body: body[..end].trim().to_string(),
        });
    }
    out
}

fn quoted_after(text: &str, word: &str) -> Option<String> {
    let rest = &text[text.find(word)? + word.len()..];
    let q = rest.find(['"', '\''])?;
    let quote = rest[q..].chars().next()?;
    let rest = &rest[q + 1..];
    let end = rest.find(quote)?;
    Some(rest[..end].to_string()).filter(|k| !k.is_empty())
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Field(String),
    Op(char),
    Or,
    Open,
    Close,
    Empty,
}

fn lex(body: &str, arg: &str) -> Option<Vec<Tok>> {
    let b: Vec<char> = body.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == '.' && b.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            let s = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.') {
                i += 1;
            }
            out.push(Tok::Num(b[s..i].iter().collect::<String>().parse().ok()?));
        } else if "+-*/".contains(c) {
            out.push(Tok::Op(c));
            i += 1;
        } else if c == '|' && b.get(i + 1) == Some(&'|') {
            out.push(Tok::Or);
            i += 2;
        } else if c == '(' {
            out.push(Tok::Open);
            i += 1;
        } else if c == ')' {
            out.push(Tok::Close);
            i += 1;
        } else if (c == '"' || c == '\'') && b.get(i + 1) == Some(&c) {
            out.push(Tok::Empty);
            i += 2;
        } else if c.is_alphabetic() || c == '_' {
            let s = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
                i += 1;
            }
            let word: String = b[s..i].iter().collect();
            if word == arg && b.get(i) == Some(&'.') {
                let s = i + 1;
                i = s;
                while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
                    i += 1;
                }
                out.push(Tok::Field(b[s..i].iter().collect()));
            } else if word == arg && b.get(i) == Some(&'[') {
                let close = b[i..].iter().position(|&c| c == ']')? + i;
                let inner: String = b[i + 1..close].iter().collect();
                let inner = inner.trim().trim_matches(['"', '\'']);
                out.push(Tok::Field(inner.to_string()));
                i = close + 1;
            } else if word == "Number" && b.get(i) == Some(&'(') {
                // Number(x) is just x here.
            } else {
                return None;
            }
        } else {
            return None;
        }
    }
    Some(out)
}

/// A stored value as a number: 600, "600", "$1,200.50"; empty or missing is None.
fn number(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t: String = s
                .chars()
                .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect();
            if t.is_empty() {
                None
            } else {
                t.parse().ok()
            }
        }
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

struct Eval<'a> {
    toks: &'a [Tok],
    at: usize,
    row: &'a serde_json::Map<String, Value>,
    /// A field it needs is empty: the app shows "" then.
    missing: bool,
}

impl Eval<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }
    fn or(&mut self) -> Option<f64> {
        let mut v = self.sum()?;
        while self.peek() == Some(&Tok::Or) {
            self.at += 1;
            let was = self.missing;
            self.missing = false;
            let r = self.sum()?;
            if v == 0.0 || was {
                v = r;
            } else {
                self.missing = was;
            }
        }
        Some(v)
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        while let Some(Tok::Op(op @ ('+' | '-'))) = self.peek().cloned() {
            self.at += 1;
            let r = self.product()?;
            v = if op == '+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        while let Some(Tok::Op(op @ ('*' | '/'))) = self.peek().cloned() {
            self.at += 1;
            let r = self.atom()?;
            v = if op == '*' { v * r } else { v / r };
        }
        Some(v)
    }
    fn atom(&mut self) -> Option<f64> {
        let t = self.peek()?.clone();
        self.at += 1;
        match t {
            Tok::Num(n) => Some(n),
            Tok::Field(k) => Some(number(self.row.get(&k)).unwrap_or_else(|| {
                self.missing = true;
                0.0
            })),
            Tok::Op('-') => Some(-self.atom()?),
            Tok::Open => {
                let v = self.or()?;
                (self.peek() == Some(&Tok::Close)).then(|| self.at += 1)?;
                Some(v)
            }
            _ => None,
        }
    }
}

/// The value a computed field shows for this row, or None when it isn't plain arithmetic.
fn value_of(c: &Calc, row: &serde_json::Map<String, Value>) -> Option<Value> {
    // "cond ? expr : ''": the app shows the expression once its fields are filled in.
    let body = match c.body.split_once('?') {
        Some((_, rest)) => {
            let (yes, no) = rest.rsplit_once(':')?;
            if !matches!(no.trim(), "\"\"" | "''" | "null" | "0") {
                return None;
            }
            yes
        }
        None => c.body.as_str(),
    };
    let toks = lex(body, &c.arg)?;
    let mut e = Eval {
        toks: &toks,
        at: 0,
        row,
        missing: false,
    };
    let v = e.or()?;
    if e.at != toks.len() || !v.is_finite() {
        return None;
    }
    if e.missing && body.len() != c.body.len() {
        return Some(Value::String(String::new()));
    }
    let v = (v * 100.0).round() / 100.0;
    Some(if v.fract() == 0.0 {
        Value::from(v as i64)
    } else {
        Value::from(v)
    })
}

/// `value` (an app's stored JSON) with its computed fields filled in, if any changed.
pub fn fill(source: &str, value: &str) -> Option<String> {
    let calcs = calcs(source);
    if calcs.is_empty() {
        return None;
    }
    let Ok(Value::Array(mut rows)) = serde_json::from_str::<Value>(value) else {
        return None;
    };
    let mut changed = false;
    for row in rows.iter_mut() {
        let Some(obj) = row.as_object_mut() else {
            continue;
        };
        let nothing_owed = owes_nothing(obj);
        for c in &calcs {
            // Paid (or only quoted, or cancelled): nothing is owed on it, whatever the
            // arithmetic says, so every total, widget and agent reads the same $0.
            if nothing_owed && is_owed_key(&c.key) {
                if obj.get(&c.key) != Some(&Value::from(0)) {
                    obj.insert(c.key.clone(), Value::from(0));
                    changed = true;
                }
                continue;
            }
            if let Some(v) = value_of(c, obj) {
                if obj.get(&c.key) != Some(&v) {
                    obj.insert(c.key.clone(), v);
                    changed = true;
                }
            }
        }
    }
    changed.then(|| serde_json::to_string(&rows).ok()).flatten()
}

/// The top-level `{…}` objects inside the `[…]` that follows `word` (`totals={[{…},{…}]}`).
fn objects_after(source: &str, word: &str) -> Vec<String> {
    let Some(at) = source.find(word) else {
        return Vec::new();
    };
    let rest = &source[at + word.len()..];
    let Some(open) = rest.find('[') else {
        return Vec::new();
    };
    if !rest[..open]
        .chars()
        .all(|c| c.is_whitespace() || matches!(c, '=' | ':' | '{'))
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = None;
    for (i, c) in rest[open + 1..].char_indices() {
        match c {
            '{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(st) = start.take() {
                        out.push(rest[open + 1 + st..open + 1 + i + 1].to_string());
                    }
                }
            }
            ']' if depth == 0 => break,
            _ => {}
        }
    }
    out
}

/// `where: { status: "Unpaid", paid: false }` as pairs.
fn where_pairs(obj: &str) -> Vec<(String, Value)> {
    let Some(at) = obj.find("where") else {
        return Vec::new();
    };
    let rest = &obj[at + 5..];
    let (Some(o), Some(c)) = (rest.find('{'), rest.find('}')) else {
        return Vec::new();
    };
    if c < o {
        return Vec::new();
    }
    rest[o + 1..c]
        .split(',')
        .filter_map(|pair| {
            let (k, v) = pair.split_once(':')?;
            let k = k.trim().trim_matches(['"', '\'']).to_string();
            let v = v.trim();
            let v = match v {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => Value::String(v.trim_matches(['"', '\'']).to_string()),
            };
            (!k.is_empty()).then_some((k, v))
        })
        .collect()
}

fn same_value(a: Option<&Value>, b: &Value) -> bool {
    let norm = |v: Option<&Value>| match v {
        None | Some(Value::Null) => "no".to_string(),
        Some(Value::Bool(true)) => "yes".to_string(),
        Some(Value::Bool(false)) => "no".to_string(),
        Some(Value::String(t)) => match t.trim().to_lowercase().as_str() {
            "true" => "yes".to_string(),
            "false" | "" => "no".to_string(),
            o => o.to_string(),
        },
        Some(o) => o.to_string(),
    };
    norm(a) == norm(Some(b))
}

fn money(v: f64) -> String {
    let neg = v < 0.0;
    let cents = (v.abs() * 100.0).round() as i64;
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!(
        "{}${grouped}.{:02}",
        if neg { "-" } else { "" },
        cents % 100
    )
}

/// The totals an app shows at its top (`totals={[{label:"Owed", sum:"balance", where:{…}}]}`),
/// worked out from its rows the way the app does — so a widget or an agent quoting "Owed"
/// shows the app's own number. `(label, shown value)`.
pub fn totals(source: &str, rows_json: &str, today: chrono::NaiveDate) -> Vec<(String, String)> {
    let defs = objects_after(source, "totals");
    if defs.is_empty() {
        return Vec::new();
    }
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(rows_json) else {
        return Vec::new();
    };
    let rows: Vec<&serde_json::Map<String, Value>> =
        rows.iter().filter_map(Value::as_object).collect();
    // A due-type date field, for "Late" totals.
    let fields = objects_after(source, "fields");
    let due_key = fields.iter().find_map(|f| {
        let key = quoted_after(f, "key")?;
        let label = quoted_after(f, "label").unwrap_or_default();
        let text = format!("{key} {label}").to_lowercase();
        (f.contains("\"date\"") || f.contains("'date'"))
            .then_some(())
            .filter(|_| {
                ["due", "deadline", "ship", "until", "expires"]
                    .iter()
                    .any(|w| text.contains(w))
            })
            .map(|_| key)
    });
    let money_keys: Vec<String> = fields
        .iter()
        .filter(|f| f.contains("money"))
        .filter_map(|f| quoted_after(f, "key"))
        .collect();
    let today = today.format("%Y-%m-%d").to_string();
    let finished = |r: &serde_json::Map<String, Value>| {
        r.values().any(|v| {
            v.as_str().is_some_and(|t| {
                matches!(
                    t.trim().to_lowercase().as_str(),
                    "paid"
                        | "done"
                        | "shipped"
                        | "closed"
                        | "complete"
                        | "completed"
                        | "cancelled"
                        | "canceled"
                        | "delivered"
                        | "archived"
                        | "sold out"
                        | "returned"
                )
            })
        })
    };
    let mut out = Vec::new();
    for d in defs {
        let Some(label) = quoted_after(&d, "label") else {
            continue;
        };
        let wh = where_pairs(&d);
        let late_only = {
            let l = label.to_lowercase();
            l.contains("late") || l.contains("overdue") || l.contains("past due")
        };
        if late_only && due_key.is_none() {
            continue;
        }
        let picked: Vec<_> = rows
            .iter()
            .filter(|r| wh.iter().all(|(k, v)| same_value(r.get(k), v)))
            .filter(|r| {
                !late_only || {
                    let d = r
                        .get(due_key.as_deref().unwrap_or(""))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    d.len() >= 10 && d[..10] < *today && !finished(r)
                }
            })
            .collect();
        let shown = match quoted_after(&d, "sum") {
            Some(f) => {
                let s: f64 = picked.iter().filter_map(|r| number(r.get(&f))).sum();
                if money_keys.contains(&f) || is_owed_key(&f) {
                    money(s)
                } else {
                    let v = (s * 100.0).round() / 100.0;
                    if v.fract() == 0.0 {
                        format!("{}", v as i64)
                    } else {
                        v.to_string()
                    }
                }
            }
            None => picked.len().to_string(),
        };
        out.push((label, shown));
    }
    out
}

/// A worked-out field that means money still owed (balance, owed, outstanding, remaining).
pub fn is_owed_key(key: &str) -> bool {
    let k = key.to_lowercase();
    [
        "owed",
        "owing",
        "balance",
        "outstanding",
        "remaining",
        "amountdue",
        "due_amount",
        "unpaid",
    ]
    .iter()
    .any(|w| k.contains(w))
}

/// A row nobody owes anything on: marked paid, or only a quote, or called off.
pub fn owes_nothing(row: &serde_json::Map<String, Value>) -> bool {
    row.iter().any(|(k, v)| match v {
        Value::String(t) => matches!(
            t.trim().to_lowercase().as_str(),
            "paid"
                | "paid in full"
                | "fully paid"
                | "cancelled"
                | "canceled"
                | "declined"
                | "quote"
                | "quoted"
                | "estimate"
                | "quote sent"
                | "not booked"
                | "lead"
        ),
        Value::Bool(true) => {
            let k = k.to_lowercase();
            k.contains("paid") && !k.contains("deposit") && !k.contains("part")
        }
        _ => false,
    })
}

/// Dropdown fields and their choices (`{key:"status", type:"select", options:["Ordered","Ready"]}`).
pub fn select_options(source: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (at, _) in source.match_indices("options") {
        let before = &source[..at];
        let obj = &before[before.rfind('{').map_or(0, |i| i + 1)..];
        let Some(key) = quoted_after(obj, "key") else {
            continue;
        };
        let rest = &source[at + "options".len()..];
        let Some(open) = rest.find('[') else { continue };
        // "options:" must be followed by the list itself.
        if !rest[..open]
            .chars()
            .all(|c| c.is_whitespace() || c == ':' || c == '"' || c == '\'')
        {
            continue;
        }
        let Some(close) = rest[open..].find(']') else {
            continue;
        };
        let list = &rest[open + 1..open + close];
        if list.contains('{') {
            continue;
        }
        let mut opts = Vec::new();
        let mut cur = list;
        while let Some(q) = cur.find(['"', '\'']) {
            let quote = cur[q..].chars().next().unwrap_or('"');
            let after = &cur[q + 1..];
            let Some(end) = after.find(quote) else { break };
            opts.push(after[..end].to_string());
            cur = &after[end + 1..];
        }
        if !opts.is_empty() && !out.iter().any(|(k, _)| *k == key) {
            out.push((key, opts));
        }
    }
    out
}

/// A dropdown value checked against the app's choices: the choice as the app spells it, or
/// an error naming the choices.
pub fn check_choice(
    choices: &[(String, Vec<String>)],
    key: &str,
    value: &Value,
) -> Result<Option<String>, String> {
    let Some((_, opts)) = choices.iter().find(|(k, _)| k == key) else {
        return Ok(None);
    };
    let Some(v) = value.as_str() else {
        return Ok(None);
    };
    if v.trim().is_empty() {
        return Ok(None);
    }
    match opts.iter().find(|o| o.eq_ignore_ascii_case(v.trim())) {
        Some(o) if o == v => Ok(None),
        Some(o) => Ok(Some(o.clone())),
        None => Err(format!(
            "{key} can only be one of: {}. \"{v}\" isn't one of them",
            opts.join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = r#"<Tracker fields={[{key:"name",label:"Client"},{key:"price",type:"money"},{key:"paid",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.price - (r.paid || 0)},{key:"left",label:"Sessions left",compute: r => Number(r.bought) - Number(r.used)},{ key: 'profit', compute: (r) => r.price !== "" && r.cost !== "" ? r.price - r.cost : "" },{key:"tag",compute:(r)=>r.name.toUpperCase()}]} />"#;

    #[test]
    fn dropdown_values_must_be_one_of_the_choices() {
        let src = r#"fields={[{key:"status",type:"select",options:["Ordered","Baking","Ready","Picked up"]},{key:"name"}]}"#;
        let c = select_options(src);
        assert_eq!(c[0].0, "status");
        assert!(check_choice(&c, "status", &Value::from("Paid")).is_err());
        assert_eq!(
            check_choice(&c, "status", &Value::from("ready")).unwrap(),
            Some("Ready".into())
        );
        assert_eq!(check_choice(&c, "name", &Value::from("x")).unwrap(), None);
    }

    #[test]
    fn stale_worked_out_values_are_refilled() {
        let rows = r#"[{"name":"Marcus","price":600,"paid":"$600","owed":400,"bought":10,"used":3,"cost":""}]"#;
        let out: Value = serde_json::from_str(&fill(SRC, rows).unwrap()).unwrap();
        assert_eq!(out[0]["owed"], 0);
        assert_eq!(out[0]["left"], 7);
        // A guard on an empty field shows nothing, like the app.
        assert_eq!(out[0]["profit"], "");
        // Not arithmetic: left alone.
        assert!(out[0].get("tag").is_none());
    }

    #[test]
    fn totals_match_the_app() {
        let src = r#"<Tracker fields={[{key:"name",label:"Client"},{key:"due",label:"Due date",type:"date"},{key:"price",type:"money"},{key:"status",type:"select",options:["Sent","Paid"]}]} totals={[{ label: "Owed", sum: "price", where: { status: "Sent" }, tone: "bad" }, { label: "Late", sum: "price", where: { status: "Sent" } }, { label: "Jobs", count: true }]} />"#;
        let rows = r#"[{"name":"A","due":"2026-11-01","price":1200,"status":"Sent"},{"name":"B","due":"2026-12-30","price":320.5,"status":"Sent"},{"name":"C","due":"2026-11-01","price":99,"status":"Paid"}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let t = totals(src, rows, today);
        assert_eq!(t[0], ("Owed".to_string(), "$1,520.50".to_string()));
        assert_eq!(t[1], ("Late".to_string(), "$1,200.00".to_string()));
        assert_eq!(t[2], ("Jobs".to_string(), "3".to_string()));
    }

    #[test]
    fn paid_or_quoted_rows_owe_nothing() {
        let rows = r#"[{"name":"Linda","price":480,"paid":300,"status":"Paid"},{"name":"Dave","price":640,"status":"Quote"},{"name":"Tom","price":320,"status":"Booked"}]"#;
        let out: Value = serde_json::from_str(&fill(SRC, rows).unwrap()).unwrap();
        assert_eq!(out[0]["owed"], 0);
        assert_eq!(out[1]["owed"], 0);
        assert_eq!(out[2]["owed"], 320);
        assert!(!is_owed_key("depositPaid"));
        assert!(is_owed_key("balanceOwed"));
    }

    #[test]
    fn unpaid_counts_as_zero_and_nothing_changes_twice() {
        let rows = r#"[{"name":"Dev","price":325,"bought":5,"used":0}]"#;
        let once = fill(SRC, rows).unwrap();
        let out: Value = serde_json::from_str(&once).unwrap();
        assert_eq!(out[0]["owed"], 325);
        assert!(fill(SRC, &once).is_none());
        assert!(fill("no computes here", rows).is_none());
    }
}
