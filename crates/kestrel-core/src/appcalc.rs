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
        // "(r) =>", "r =>" or "(r: any) =>", after an optional ":".
        let head = rest[..arrow]
            .trim()
            .trim_start_matches(':')
            .trim()
            .trim_start_matches('(')
            .trim_end()
            .trim_end_matches(')')
            .trim();
        let head = head.split(':').next().unwrap_or("").trim();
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
        let body = body[..end].trim();
        // A block of `if (…) return …;` lines and a last `return …;` reads as one expression
        // (review 107: a groomer's prices and balances were never worked out on the server).
        let body = if body.starts_with('{') {
            // Anything else stays as written, so `uncomputable` sends it back.
            block_expr(body).unwrap_or_else(|| body.to_string())
        } else {
            body.to_string()
        };
        out.push(Calc {
            key,
            arg: head.to_string(),
            body,
        });
    }
    out
}

/// The text up to the bracket that closes the one `t` starts with, and what follows it.
fn balanced(t: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for (i, c) in t.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&t[1..i], &t[i + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// An expression up to the `;` (or the end) at its own level, and what follows it.
fn until_semi(t: &str) -> (&str, &str) {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for (i, c) in t.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ';' if depth == 0 => return (&t[..i], &t[i + 1..]),
            _ => {}
        }
    }
    (t, "")
}

/// `{ if (a) return x; if (b) { return y; } return z; }` → `(a) ? (x) : ((b) ? (y) : (z))`.
/// None for anything else (a variable, a loop): that formula is left to the app.
fn block_expr(block: &str) -> Option<String> {
    let (inner, _) = balanced(block.trim())?;
    let mut rest = inner.trim();
    let mut branches: Vec<(String, String)> = Vec::new();
    let mut last: Option<String> = None;
    while !rest.is_empty() {
        if last.is_some() {
            return None;
        }
        if let Some(after) = rest.strip_prefix("if") {
            let after = after.trim_start();
            if !after.starts_with('(') {
                return None;
            }
            let (cond, after) = balanced(after)?;
            let after = after.trim_start();
            let (value, after) = if after.starts_with('{') {
                let (b, a) = balanced(after)?;
                (block_expr(&format!("{{{b}}}"))?, a)
            } else {
                let stmt = after.strip_prefix("return")?;
                let (e, a) = until_semi(stmt);
                (e.trim().to_string(), a)
            };
            branches.push((cond.trim().to_string(), value));
            rest = after.trim_start().trim_start_matches(';').trim_start();
        } else {
            let stmt = rest.strip_prefix("return")?;
            let (e, a) = until_semi(stmt);
            last = Some(e.trim().to_string());
            rest = a.trim();
        }
    }
    let mut out = last.unwrap_or_else(|| "\"\"".into());
    for (cond, value) in branches.into_iter().rev() {
        out = format!("({cond}) ? ({value}) : ({out})");
    }
    Some(out)
}

fn quoted_after(text: &str, word: &str) -> Option<String> {
    let rest = &text[text.find(word)? + word.len()..];
    let q = rest.find(['"', '\''])?;
    let quote = rest[q..].chars().next()?;
    let rest = &rest[q + 1..];
    let end = rest.find(quote)?;
    Some(rest[..end].to_string()).filter(|k| !k.is_empty())
}

/// A value inside a computed field, as JavaScript would see it.
#[derive(Debug, Clone, PartialEq)]
enum V {
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
}

impl V {
    fn truthy(&self) -> bool {
        match self {
            V::Num(n) => *n != 0.0 && !n.is_nan(),
            V::Str(s) => !s.is_empty(),
            V::Bool(b) => *b,
            V::Null => false,
        }
    }
    fn num(&self) -> f64 {
        match self {
            V::Num(n) => *n,
            V::Str(s) if s.trim().is_empty() => 0.0,
            V::Str(s) => s.trim().parse().unwrap_or(f64::NAN),
            V::Bool(b) => f64::from(u8::from(*b)),
            V::Null => 0.0,
        }
    }
    fn text(&self) -> String {
        match self {
            V::Num(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", *n as i64),
            V::Num(n) => n.to_string(),
            V::Str(s) => s.clone(),
            V::Bool(b) => b.to_string(),
            V::Null => "null".into(),
        }
    }
    fn from_json(v: Option<&Value>) -> V {
        match v {
            Some(Value::Number(n)) => V::Num(n.as_f64().unwrap_or(f64::NAN)),
            Some(Value::String(s)) => V::Str(s.clone()),
            Some(Value::Bool(b)) => V::Bool(*b),
            _ => V::Null,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Id(String),
    P(&'static str),
}

const PUNCT: [&str; 26] = [
    "===", "!==", "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "+", "-", "*", "/", "%", "(",
    ")", "[", "]", ",", ".", "?", ":", "!", "<", ">",
];

fn lex(body: &str) -> Option<Vec<Tok>> {
    let b: Vec<char> = body.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    'next: while i < b.len() {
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
        } else if c == '"' || c == '\'' || c == '`' {
            let end = b[i + 1..].iter().position(|&x| x == c)? + i + 1;
            let text: String = b[i + 1..end].iter().collect();
            if c == '`' && text.contains("${") {
                return None;
            }
            out.push(Tok::Str(text));
            i = end + 1;
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let s = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_' || b[i] == '$') {
                i += 1;
            }
            out.push(Tok::Id(b[s..i].iter().collect()));
        } else {
            for p in PUNCT {
                if b[i..].starts_with(&p.chars().collect::<Vec<_>>()) {
                    out.push(Tok::P(p));
                    i += p.len();
                    continue 'next;
                }
            }
            return None;
        }
    }
    Some(out)
}

/// A stored value as a number: 600, "600", "$1,200.50"; empty or missing is None.
/// A number as a field holds it: 40, "40", "$40.00".
pub fn number_of(v: &Value) -> Option<f64> {
    number(Some(v))
}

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

/// Number fields an app declares (`type:"money"`), each with whether a blank counts as 0
/// (deposits, discounts) rather than "not entered yet". The app reads these as numbers.
fn number_fields(source: &str) -> std::collections::HashMap<String, bool> {
    objects_after(source, "fields")
        .iter()
        .filter(|f| {
            ["\"money\"", "'money'", "\"number\"", "'number'"]
                .iter()
                .any(|t| f.contains(t))
        })
        .filter_map(|f| {
            let key = quoted_after(f, "key")?;
            let label = quoted_after(f, "label").unwrap_or_default();
            let text = format!("{key} {label}").to_lowercase();
            let zero = [
                "deposit",
                "paid",
                "discount",
                "tip",
                "credit",
                "adjust",
                "extra",
                "refund",
                "fee",
                "addon",
                "add-on",
                "add on",
                "cost",
                "supplies",
                "supply",
                "expense",
                "labor",
                "labour",
                "helper",
                "hours",
                "mileage",
                "material",
                "wage",
                "custom",
                "override",
                "special",
                "manual",
                "taken",
                "received",
                "collected",
                "payment",
            ]
            .iter()
            .any(|w| text.contains(w));
            Some((key, zero))
        })
        .collect()
}

/// Works out a computed field the way the app does (a small, side-effect-free slice of
/// JavaScript). Anything outside that slice gives None and the stored value is left alone.
struct Eval<'a> {
    toks: &'a [Tok],
    at: usize,
    arg: &'a str,
    row: &'a serde_json::Map<String, Value>,
    nums: &'a std::collections::HashMap<String, bool>,
    /// A number field it read was blank: the app shows "" then.
    missing: bool,
}

impl Eval<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }
    fn eat(&mut self, p: &str) -> bool {
        if matches!(self.peek(), Some(Tok::P(x)) if *x == p) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn field(&mut self, k: &str) -> V {
        match self.nums.get(k) {
            Some(&zero) => {
                let v = self.row.get(k);
                let blank = match v {
                    None | Some(Value::Null) => true,
                    Some(Value::String(s)) => s.trim().is_empty(),
                    _ => false,
                };
                // Compared as it is: `r.laborHours !== "" && r.laborHours != null ? … : ""` on
                // a booked job with no hours yet is blank, as in the app, not "$35" (review 106).
                if blank && matches!(self.peek(), Some(Tok::P("===" | "==" | "!==" | "!="))) {
                    return V::from_json(v);
                }
                if blank && !zero {
                    self.missing = true;
                }
                V::Num(number(v).unwrap_or(0.0))
            }
            None => V::from_json(self.row.get(k)),
        }
    }
    fn expr(&mut self) -> Option<V> {
        let c = self.nullish()?;
        if !self.eat("?") {
            return Some(c);
        }
        let before = self.missing;
        self.missing = false;
        let yes = self.expr()?;
        let yes_missing = self.missing;
        if !self.eat(":") {
            return None;
        }
        self.missing = false;
        let no = self.expr()?;
        let no_missing = self.missing;
        if c.truthy() {
            self.missing = before || yes_missing;
            Some(yes)
        } else {
            self.missing = before || no_missing;
            Some(no)
        }
    }
    /// `a op b` where b only counts when `take(a)` says JavaScript would evaluate it.
    fn lazy(
        &mut self,
        op: &str,
        next: fn(&mut Self) -> Option<V>,
        take: fn(&V) -> bool,
    ) -> Option<V> {
        let mut v = next(self)?;
        while self.eat(op) {
            let before = self.missing;
            let r = next(self)?;
            if take(&v) {
                v = r;
            } else {
                self.missing = before;
            }
        }
        Some(v)
    }
    fn nullish(&mut self) -> Option<V> {
        self.lazy("??", Self::or, |v| *v == V::Null)
    }
    fn or(&mut self) -> Option<V> {
        self.lazy("||", Self::and, |v| !v.truthy())
    }
    fn and(&mut self) -> Option<V> {
        self.lazy("&&", Self::eq, V::truthy)
    }
    fn eq(&mut self) -> Option<V> {
        let mut v = self.rel()?;
        loop {
            let op = match self.peek() {
                Some(Tok::P(p @ ("===" | "==" | "!==" | "!="))) => *p,
                _ => return Some(v),
            };
            self.at += 1;
            let r = self.rel()?;
            let same = match (&v, &r) {
                (V::Str(a), V::Str(b)) => a == b,
                (V::Null, V::Null) => true,
                (V::Bool(a), V::Bool(b)) => a == b,
                (V::Num(a), V::Num(b)) => a == b,
                (V::Null, _) | (_, V::Null) => false,
                (a, b) if op.len() == 2 => a.num() == b.num(),
                _ => false,
            };
            v = V::Bool(if op.starts_with('!') { !same } else { same });
        }
    }
    fn rel(&mut self) -> Option<V> {
        let mut v = self.add()?;
        loop {
            let op = match self.peek() {
                Some(Tok::P(p @ ("<" | "<=" | ">" | ">="))) => *p,
                _ => return Some(v),
            };
            self.at += 1;
            let r = self.add()?;
            let ord = match (&v, &r) {
                (V::Str(a), V::Str(b)) => a.partial_cmp(b),
                (a, b) => a.num().partial_cmp(&b.num()),
            };
            v = V::Bool(ord.is_some_and(|o| match op {
                "<" => o.is_lt(),
                "<=" => o.is_le(),
                ">" => o.is_gt(),
                _ => o.is_ge(),
            }));
        }
    }
    fn add(&mut self) -> Option<V> {
        let mut v = self.mul()?;
        loop {
            if self.eat("+") {
                let r = self.mul()?;
                v = match (&v, &r) {
                    (V::Str(_), _) | (_, V::Str(_)) => V::Str(v.text() + &r.text()),
                    _ => V::Num(v.num() + r.num()),
                };
            } else if self.eat("-") {
                let r = self.mul()?;
                v = V::Num(v.num() - r.num());
            } else {
                return Some(v);
            }
        }
    }
    fn mul(&mut self) -> Option<V> {
        let mut v = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::P(p @ ("*" | "/" | "%"))) => *p,
                _ => return Some(v),
            };
            self.at += 1;
            let (a, b) = (v.num(), self.unary()?.num());
            v = V::Num(match op {
                "*" => a * b,
                "/" => a / b,
                _ => a % b,
            });
        }
    }
    fn unary(&mut self) -> Option<V> {
        if self.eat("!") {
            return Some(V::Bool(!self.unary()?.truthy()));
        }
        if self.eat("-") {
            return Some(V::Num(-self.unary()?.num()));
        }
        if self.eat("+") {
            return Some(V::Num(self.unary()?.num()));
        }
        self.postfix()
    }
    fn args(&mut self) -> Option<Vec<V>> {
        let mut out = Vec::new();
        if self.eat(")") {
            return Some(out);
        }
        loop {
            out.push(self.expr()?);
            if self.eat(")") {
                return Some(out);
            }
            if !self.eat(",") {
                return None;
            }
        }
    }
    fn name(&mut self) -> Option<String> {
        match self.peek()?.clone() {
            Tok::Id(n) => {
                self.at += 1;
                Some(n)
            }
            _ => None,
        }
    }
    fn postfix(&mut self) -> Option<V> {
        let mut v = self.primary()?;
        while self.eat(".") || self.eat("?.") {
            let m = self.name()?;
            if self.eat("(") {
                let a = self.args()?;
                v = match (m.as_str(), &v) {
                    ("toFixed", _) => {
                        let d = a.first().map_or(0.0, V::num).clamp(0.0, 10.0) as usize;
                        V::Str(format!("{:.*}", d, v.num()))
                    }
                    ("toString", _) => V::Str(v.text()),
                    ("trim", V::Str(s)) => V::Str(s.trim().to_string()),
                    ("toLowerCase", V::Str(s)) => V::Str(s.to_lowercase()),
                    ("toUpperCase", V::Str(s)) => V::Str(s.to_uppercase()),
                    _ => return None,
                };
            } else {
                v = match (m.as_str(), &v) {
                    ("length", V::Str(s)) => V::Num(s.chars().count() as f64),
                    _ => return None,
                };
            }
        }
        Some(v)
    }
    fn primary(&mut self) -> Option<V> {
        let t = self.peek()?.clone();
        self.at += 1;
        match t {
            Tok::Num(n) => Some(V::Num(n)),
            Tok::Str(s) => Some(V::Str(s)),
            Tok::P("(") => {
                let v = self.expr()?;
                self.eat(")").then_some(v)
            }
            Tok::Id(w) => match w.as_str() {
                "true" => Some(V::Bool(true)),
                "false" => Some(V::Bool(false)),
                "null" | "undefined" => Some(V::Null),
                _ if w == self.arg => {
                    if self.eat(".") || self.eat("?.") {
                        let k = self.name()?;
                        Some(self.field(&k))
                    } else if self.eat("[") {
                        let Tok::Str(k) = self.peek()?.clone() else {
                            return None;
                        };
                        self.at += 1;
                        self.eat("]").then_some(())?;
                        Some(self.field(&k))
                    } else {
                        None
                    }
                }
                "Number" | "parseFloat" | "parseInt" | "String" | "Boolean" => {
                    self.eat("(").then_some(())?;
                    let a = self.args()?;
                    let x = a.first().cloned().unwrap_or(V::Null);
                    Some(match w.as_str() {
                        "String" => V::Str(x.text()),
                        "Boolean" => V::Bool(x.truthy()),
                        "parseInt" => V::Num(x.num().trunc()),
                        _ => V::Num(x.num()),
                    })
                }
                "Math" => {
                    self.eat(".").then_some(())?;
                    let f = self.name()?;
                    self.eat("(").then_some(())?;
                    let a: Vec<f64> = self.args()?.iter().map(V::num).collect();
                    let first = a.first().copied().unwrap_or(f64::NAN);
                    Some(V::Num(match f.as_str() {
                        "max" => a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                        "min" => a.iter().copied().fold(f64::INFINITY, f64::min),
                        "round" => (first + 0.5).floor(),
                        "abs" => first.abs(),
                        "floor" => first.floor(),
                        "ceil" => first.ceil(),
                        _ => return None,
                    }))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

/// The value a computed field shows for this row, or None when it can't be worked out here.
fn value_of(
    c: &Calc,
    row: &serde_json::Map<String, Value>,
    nums: &std::collections::HashMap<String, bool>,
) -> Option<Value> {
    let toks = lex(&c.body)?;
    let mut e = Eval {
        toks: &toks,
        at: 0,
        arg: &c.arg,
        row,
        nums,
        missing: false,
    };
    let v = e.expr()?;
    if e.at != toks.len() {
        return None;
    }
    Some(match v {
        // Like the app: a sum that needs a number nobody entered yet is blank.
        V::Num(_) if e.missing => Value::String(String::new()),
        V::Num(n) if !n.is_finite() => return None,
        V::Num(n) => {
            let n = (n * 100.0).round() / 100.0;
            if n.fract() == 0.0 {
                Value::from(n as i64)
            } else {
                Value::from(n)
            }
        }
        V::Str(s) => Value::String(s),
        V::Bool(b) => Value::Bool(b),
        V::Null => Value::Null,
    })
}

/// "Supplies bought" ticks itself the moment an order's ingredient or material cost is first
/// recorded (review 99: Grace's $42 of ingredients logged, her cake still listed as needing
/// them). Only on that change, so they can untick it themselves.
pub fn tick_supplies(source: &str, before: Option<&str>, after: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    let text_of = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    let stuff = [
        "suppl",
        "ingredient",
        "material",
        "flower",
        "fabric",
        "lumber",
    ];
    let tick = fields.iter().find(|f| {
        let t = text_of(f);
        f.contains("checkbox")
            && stuff.iter().any(|w| t.contains(w))
            && ["bought", "purchased", "got", "ordered", "have"]
                .iter()
                .any(|w| t.contains(w))
    })?;
    let tick = quoted_after(tick, "key")?;
    let costs: Vec<String> = fields
        .iter()
        .filter(|f| f.contains("money") && !f.contains("compute"))
        .filter(|f| {
            let t = text_of(f);
            stuff.iter().any(|w| t.contains(w)) || t.contains("cost")
        })
        .filter_map(|f| quoted_after(f, "key"))
        .collect();
    if costs.is_empty() {
        return None;
    }
    let spent = |o: &serde_json::Map<String, Value>| {
        costs.iter().filter_map(|k| number(o.get(k))).sum::<f64>() > 0.0
    };
    let prior: Vec<Value> = before
        .and_then(|b| serde_json::from_str::<Value>(b).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let Ok(Value::Array(mut rows)) = serde_json::from_str::<Value>(after) else {
        return None;
    };
    let mut changed = false;
    for row in rows.iter_mut() {
        let Some(obj) = row.as_object_mut() else {
            continue;
        };
        if !spent(obj) || obj.get(&tick) == Some(&Value::Bool(true)) {
            continue;
        }
        let id = obj.get("id").cloned();
        let was = prior
            .iter()
            .filter_map(Value::as_object)
            .find(|p| id.is_some() && p.get("id") == id.as_ref());
        if was.is_some_and(&spent) {
            continue;
        }
        obj.insert(tick.clone(), Value::Bool(true));
        changed = true;
    }
    changed.then(|| serde_json::to_string(&rows).ok()).flatten()
}

/// Whether the app's balance takes only a running "amount paid" off the price, leaving the
/// deposit out: then that amount already includes the deposit.
fn paid_includes_deposit(source: &str, paid: &[String]) -> bool {
    let deposits: Vec<&String> = paid
        .iter()
        .filter(|k| k.to_lowercase().contains("deposit"))
        .collect();
    let others: Vec<&String> = paid
        .iter()
        .filter(|k| !k.to_lowercase().contains("deposit"))
        .collect();
    if deposits.is_empty() || others.is_empty() {
        return false;
    }
    calcs(source)
        .iter()
        .filter(|c| is_owed_key(&c.key))
        .any(|c| {
            let names_field = |k: &String| {
                c.body
                    .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
                    .any(|w| w == k.as_str())
            };
            others.iter().any(|k| names_field(k)) && !deposits.iter().any(|k| names_field(k))
        })
}

/// `value` (an app's stored JSON) with its computed fields filled in, if any changed.
/// Money fields holding a fee (no-show fee, late-cancel fee) and money already paid against a
/// row (deposit, amount paid).
fn fee_and_paid_keys(source: &str) -> (Vec<String>, Vec<String>) {
    let mut fees = Vec::new();
    let mut paid = Vec::new();
    for f in objects_after(source, "fields") {
        if !(f.contains("\"money\"") || f.contains("'money'") || f.contains("\"number\"")) {
            continue;
        }
        let Some(key) = quoted_after(&f, "key") else {
            continue;
        };
        if f.contains("compute") {
            continue;
        }
        let text =
            format!("{key} {}", quoted_after(&f, "label").unwrap_or_default()).to_lowercase();
        if text.contains("fee") && !text.contains("coffee") {
            fees.push(key);
        } else if owner_spent(&text) {
            continue;
        } else if (text.contains("deposit")
            || text.contains("paid")
            || text.contains("taken in")
            || text.contains("received")
            || text.contains("collected"))
            && !text.contains("unpaid")
        {
            paid.push(key);
        }
    }
    // "Amount paid" that already holds the deposit (its balance is price − amount paid, with
    // no deposit in it): counting the deposit as well doubled money in (review 99: "Taken in
    // $1,012" for $597).
    if paid.len() > 1 && paid_includes_deposit(source, &paid) {
        paid.retain(|k| !k.to_lowercase().contains("deposit"));
    }
    (fees, paid)
}

/// A visit that didn't happen: a no-show or a cancellation.
fn called_off(row: &serde_json::Map<String, Value>) -> bool {
    row.values().any(|v| {
        v.as_str().is_some_and(|t| {
            let t = t.trim().to_lowercase();
            t.len() <= 30
                && (t.contains("cancel")
                    || t.contains("no-show")
                    || t.contains("no show")
                    || t == "noshow")
        })
    })
}

/// Marked paid: a paid tick or a "Paid" status.
fn marked_paid(row: &serde_json::Map<String, Value>) -> bool {
    row.iter().any(|(k, v)| match v {
        Value::String(t) => matches!(
            t.trim().to_lowercase().as_str(),
            "paid" | "paid in full" | "fully paid"
        ),
        Value::Bool(true) => {
            let k = k.to_lowercase();
            k.contains("paid") && !k.contains("deposit") && !k.contains("part")
        }
        _ => false,
    })
}

/// What a no-show or late cancel owes: its fee, less what was already paid — never the price
/// of the visit that didn't happen. None when the row isn't called off or has no fee.
fn fee_owed(row: &serde_json::Map<String, Value>, fees: &[String], paid: &[String]) -> Option<f64> {
    // With a fee field, a called-off visit owes the fee (waived: $0). Without one, the app's
    // own arithmetic stands (the price may be the fee).
    if fees.is_empty() || !called_off(row) {
        return None;
    }
    let fee: f64 = fees.iter().filter_map(|k| number(row.get(k))).sum();
    if marked_paid(row) {
        return Some(0.0);
    }
    let already: f64 = paid.iter().filter_map(|k| number(row.get(k))).sum();
    Some((fee - already).max(0.0))
}

/// Amounts spent on a job: materials, ingredients, supplies, parts, costs.
fn cost_keys(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for f in objects_after(source, "fields") {
        if !(f.contains("\"money\"") || f.contains("'money'") || f.contains("\"number\"")) {
            continue;
        }
        if f.contains("compute") {
            continue;
        }
        let Some(key) = quoted_after(&f, "key") else {
            continue;
        };
        let text =
            format!("{key} {}", quoted_after(&f, "label").unwrap_or_default()).to_lowercase();
        if [
            "material",
            "ingredient",
            "cost",
            "suppl",
            "parts",
            "expense",
            "spent",
        ]
        .iter()
        .any(|w| text.contains(w))
            || owner_spent(&text)
        {
            out.push(key);
        }
    }
    out
}

/// What a called-off job made: the money kept (its fee once paid, or the deposit and part
/// payments) less what was spent on it. None when nothing was kept or spent.
fn kept_less_spent(
    row: &serde_json::Map<String, Value>,
    fees: &[String],
    paid: &[String],
    costs: &[String],
) -> Option<f64> {
    let sum = |ks: &[String]| -> f64 { ks.iter().filter_map(|k| number(row.get(k))).sum() };
    let part = sum(paid);
    let kept = if marked_paid(row) && !fees.is_empty() {
        sum(fees).max(part)
    } else {
        part
    };
    let spent = sum(costs);
    (kept > 0.0 || spent > 0.0).then_some(kept - spent)
}

fn money_value(n: f64) -> Value {
    if n.fract() == 0.0 {
        Value::from(n as i64)
    } else {
        Value::from((n * 100.0).round() / 100.0)
    }
}

/// A worked-out profit, margin or net figure.
fn is_profit_key(k: &str) -> bool {
    let k = k.to_lowercase();
    k.contains("profit") || k.contains("margin") || (k.contains("net") && !k.contains("network"))
}

/// A row that isn't work done: only quoted, declined, or called off.
fn not_done_work(row: &serde_json::Map<String, Value>) -> bool {
    row.values().any(|v| {
        v.as_str().is_some_and(|t| {
            matches!(
                t.trim().to_lowercase().as_str(),
                "quote"
                    | "quoted"
                    | "quote sent"
                    | "estimate"
                    | "declined"
                    | "lost"
                    | "not booked"
                    | "inquiry"
                    | "enquiry"
                    | "cancelled"
                    | "canceled"
            )
        })
    })
}

/// This week's and this month's sums of each money field, by each date field ("by Date paid:
/// this week (Dec 7–13) Amount paid $115.00 · this month (December) Amount paid $210.00"), so
/// an agent quotes period totals instead of adding rows up itself (review 78 got December
/// wrong by hand). Quotes, inquiries and declined rows are left out. None with no dates.
pub fn period_sums(source: &str, value: &str, today: chrono::NaiveDate) -> Option<String> {
    use chrono::Datelike;
    let fields = objects_after(source, "fields");
    let label = |f: &String| {
        let k = quoted_after(f, "key").unwrap_or_default();
        quoted_after(f, "label").unwrap_or(k)
    };
    let dates: Vec<(String, String)> = fields
        .iter()
        .filter(|f| f.contains("\"date\"") || f.contains("'date'"))
        .filter_map(|f| Some((quoted_after(f, "key")?, label(f))))
        .take(3)
        .collect();
    let amounts: Vec<(String, String)> = fields
        .iter()
        .filter(|f| f.contains("\"money\"") || f.contains("'money'"))
        .filter_map(|f| Some((quoted_after(f, "key")?, label(f))))
        .take(6)
        .collect();
    if dates.is_empty() || amounts.is_empty() {
        return None;
    }
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(value) else {
        return None;
    };
    let rows: Vec<_> = rows
        .iter()
        .filter_map(Value::as_object)
        .filter(|r| !not_done_work(r) || called_off(r))
        .collect();
    let monday = today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64);
    let sunday = monday + chrono::Duration::days(6);
    let day = |r: &&serde_json::Map<String, Value>, k: &str| {
        r.get(k)
            .and_then(Value::as_str)
            .and_then(|d| chrono::NaiveDate::parse_from_str(d.get(..10)?, "%Y-%m-%d").ok())
    };
    let received = |k: &str, l: &str| {
        let t = format!("{k} {l}").to_lowercase();
        (t.contains("paid")
            || t.contains("deposit")
            || t.contains("received")
            || t.contains("taken in")
            || t.contains("collected"))
            && !t.contains("unpaid")
            && !is_profit_key(k)
    };
    let paid_words = |k: &str, l: &str| {
        let t = format!("{k} {l}").to_lowercase();
        t.contains("paid") || t.contains("received") || t.contains("deposit")
    };
    let kept_paid_day = dates.iter().any(|(k, l)| paid_words(k, l));
    let own_paid_day = |dk: &str| dates.iter().any(|(k, l)| k == dk && paid_words(k, l));
    let mut lines = Vec::new();
    for (dk, dl) in &dates {
        let mut parts = Vec::new();
        for (name, keep) in [
            (
                format!(
                    "this week up to today ({}–{})",
                    monday.format("%b %-d"),
                    sunday.format("%b %-d")
                ),
                // Up to today only: a pickup next Saturday isn't money or profit yet (review
                // 82: "this month" profit $1,405 counted every order still to come).
                Box::new(|d: chrono::NaiveDate| d >= monday && d <= sunday)
                    as Box<dyn Fn(chrono::NaiveDate) -> bool>,
            ),
            (
                format!("this month up to today ({})", today.format("%B")),
                Box::new(|d: chrono::NaiveDate| {
                    d.year() == today.year() && d.month() == today.month()
                }),
            ),
        ] {
            let sums: Vec<String> = amounts
                .iter()
                .filter_map(|(mk, ml)| {
                    let n: f64 = rows
                        .iter()
                        // Money already received (a deposit on next week's booking, review
                        // 83) counts now; a price or profit only once its day has come.
                        .filter(|r| {
                            day(r, dk).is_some_and(|d| keep(d) && (received(mk, ml) || d <= today))
                        })
                        // Money received is counted on the day it came in, in the money-in
                        // line below, wherever the app keeps that day.
                        .filter(|_| !(received(mk, ml) && kept_paid_day && !own_paid_day(dk)))
                        .filter_map(|r| number(r.get(mk)))
                        .sum();
                    (n != 0.0).then(|| format!("{ml} {}", money(n)))
                })
                .collect();
            if !sums.is_empty() {
                parts.push(format!("{name}: {}", sums.join(", ")));
            }
        }
        if !parts.is_empty() {
            lines.push(format!("by {dl}: {}", parts.join(" · ")));
        }
    }
    // One "money in" figure, counted the way the app's Paid total counts it: every deposit and
    // payment, on the day it was paid where a paid date is kept, else on the job's own date
    // (review 85: chat said $60 came in from one "date paid" line while the app showed $100).
    // Typed-in amounts only: a worked-out "Taken in" (deposit + paid) counted beside them
    // counted Ana's $80 twice (review 86: $220 for $140).
    let worked_out: Vec<String> = calcs(source).into_iter().map(|c| c.key).collect();
    let got: Vec<&(String, String)> = amounts
        .iter()
        .filter(|(k, l)| received(k, l) && !worked_out.contains(k))
        .collect();
    let paid_day = dates.iter().find(|(k, l)| {
        let t = format!("{k} {l}").to_lowercase();
        t.contains("paid") || t.contains("received")
    });
    let job_day = dates.iter().find(|d| Some(*d) != paid_day);
    if !got.is_empty() && (paid_day.is_some() || job_day.is_some()) {
        // A deposit counts on its own date when one is kept (review 87: a deposit taken Nov 29
        // was counted in "this month (December)" on the final payment's date).
        let deposit_day = dates
            .iter()
            .find(|(k, l)| format!("{k} {l}").to_lowercase().contains("deposit"));
        let is_deposit = |k: &str, l: &str| format!("{k} {l}").to_lowercase().contains("deposit");
        let when = |r: &&serde_json::Map<String, Value>, k: &str, l: &str| {
            // No deposit date kept: a paid-on date with nothing paid beyond the deposit is the
            // day the deposit came in (review 103: a Nov 20 deposit on a Dec 19 wedding cake
            // was counted as December money by the cake's day).
            let only_deposit = || {
                got.iter()
                    .filter(|(gk, gl)| !is_deposit(gk, gl))
                    .filter_map(|(gk, _)| number(r.get(gk)))
                    .sum::<f64>()
                    <= 0.0
            };
            // Each payment on its own date: "balancePaid" on "balancePaidOn", never on the
            // deposit's (review 154).
            let stem = k
                .to_lowercase()
                .replace("paid", "")
                .replace("amount", "")
                .replace("received", "")
                .replace('_', "");
            let stem_day = (stem.len() >= 3)
                .then(|| {
                    dates
                        .iter()
                        .find(|(dk, _)| dk.to_lowercase().contains(&stem))
                })
                .flatten();
            let own = if is_deposit(k, l) {
                stem_day
                    .or(deposit_day)
                    .or_else(|| paid_day.filter(|_| only_deposit()))
            } else {
                stem_day.or_else(|| {
                    dates
                        .iter()
                        .find(|(dk, dl)| {
                            let t = format!("{dk} {dl}").to_lowercase();
                            (t.contains("paid") || t.contains("received")) && !t.contains("deposit")
                        })
                        .or(paid_day)
                })
            };
            own.and_then(|(dk, _)| day(r, dk))
                .or_else(|| job_day.and_then(|(dk, _)| day(r, dk)))
        };
        let sum_in = |keep: &dyn Fn(chrono::NaiveDate) -> bool| -> f64 {
            rows.iter()
                .map(|r| {
                    got.iter()
                        .filter(|(k, l)| when(r, k, l).is_some_and(keep))
                        .filter_map(|(k, _)| number(r.get(k)))
                        .sum::<f64>()
                })
                .sum()
        };
        let week = sum_in(&|d| d >= monday && d <= sunday);
        let month = sum_in(&|d| d.year() == today.year() && d.month() == today.month());
        if week != 0.0 || month != 0.0 {
            lines.push(format!(
                "money in (every deposit and payment: {}; by the day paid where kept, else the job's date): this week {} · this month ({}) {}",
                got.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join(" + "),
                money(week),
                today.format("%B"),
                money(month)
            ));
        }
    }
    // Only a price and a Paid tick (review 146: "What did I earn this week?" got $0 when Ben
    // paid $450 and two singles were paid): money in is each ticked row's price, on its date.
    if got.is_empty() {
        if let (Some(pk), Some((dk, _))) = (ticked_price_key(&fields), dates.first()) {
            let sum_in = |keep: &dyn Fn(chrono::NaiveDate) -> bool| -> f64 {
                rows.iter()
                    .filter(|r| marked_paid(r) && day(r, dk).is_some_and(keep))
                    .filter_map(|r| number(r.get(&pk)))
                    .sum()
            };
            let week = sum_in(&|d| d >= monday && d <= sunday);
            let month = sum_in(&|d| d.year() == today.year() && d.month() == today.month());
            if week != 0.0 || month != 0.0 {
                lines.push(format!(
                    "money in (the price of each row ticked paid): this week {} · this month ({}) {}",
                    money(week),
                    today.format("%B"),
                    money(month)
                ));
            }
        }
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The most profit these rows can show from `from` to `today`: each row with a date in that span
/// brings its largest money value (price, total — never a cost, balance or profit field); one
/// called off or only quoted brings what was paid on it. A widget showing more counts orders not
/// picked up yet (review 81: "Profit this month $990" when $430 had come in).
pub fn profit_ceiling(
    source: &str,
    value: &str,
    from: chrono::NaiveDate,
    today: chrono::NaiveDate,
) -> Option<f64> {
    let fields = objects_after(source, "fields");
    let dates: Vec<String> = fields
        .iter()
        .filter(|f| f.contains("\"date\"") || f.contains("'date'"))
        .filter_map(|f| quoted_after(f, "key"))
        .collect();
    let costs = cost_keys(source);
    let money: Vec<String> = fields
        .iter()
        .filter(|f| f.contains("\"money\"") || f.contains("'money'"))
        .filter_map(|f| quoted_after(f, "key"))
        .filter(|k| !costs.contains(k) && !is_owed_key(k) && !is_profit_key(k))
        .collect();
    if dates.is_empty() || money.is_empty() {
        return None;
    }
    let (_, paid) = fee_and_paid_keys(source);
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(value) else {
        return None;
    };
    let mut total = 0.0;
    for r in rows.iter().filter_map(Value::as_object) {
        let inside = dates.iter().any(|k| {
            r.get(k)
                .and_then(Value::as_str)
                .and_then(|d| chrono::NaiveDate::parse_from_str(d.get(..10)?, "%Y-%m-%d").ok())
                .is_some_and(|d| d >= from && d <= today)
        });
        if !inside {
            continue;
        }
        total += if not_done_work(r) {
            paid.iter().filter_map(|k| number(r.get(k))).sum::<f64>()
        } else {
            money
                .iter()
                .filter_map(|k| number(r.get(k)))
                .fold(0.0, f64::max)
        };
    }
    Some(total)
}

/// A row's price: its first typed-in money field named like one (price, rate, fee, total).
fn price_of(source: &str, row: &serde_json::Map<String, Value>) -> Option<f64> {
    let worked_out: Vec<String> = calcs(source).into_iter().map(|c| c.key).collect();
    let fields = objects_after(source, "fields");
    let price_key = |f: &String, words: &[&str]| -> Option<String> {
        if !(f.contains("money") || f.contains("number")) {
            return None;
        }
        let key = quoted_after(f, "key")?;
        let t = format!("{key} {}", quoted_after(f, "label").unwrap_or_default()).to_lowercase();
        let pricey = words.iter().any(|w| t.contains(w));
        let other = [
            "paid", "deposit", "owed", "balance", "cost", "profit", "tip", "taken",
        ]
        .iter()
        .any(|w| t.contains(w));
        (pricey && !other).then_some(key)
    };
    // A total the app works out (call-out + hours + parts) is the price: blank until the work
    // is known, never the call-out fee alone (review 106: booked jobs read "Owed $35").
    if let Some(key) = fields
        .iter()
        .filter_map(|f| price_key(f, &["price", "total", "charge"]))
        .find(|k| worked_out.contains(k))
    {
        return number(row.get(&key)).filter(|n| *n > 0.0);
    }
    fields.iter().find_map(|f| {
        let key = price_key(f, &["price", "rate", "total", "charge", "amount", "fee"])?;
        (!worked_out.contains(&key))
            .then(|| number(row.get(&key)))
            .flatten()
            .filter(|n| *n > 0.0)
    })
}

/// Rows of work that still owe money, with what each owes (filled in where the app works it
/// out). Quotes, inquiries and called-off rows owe nothing.
/// An app for money the owner pays out (a helper's pay, wages): what it shows as "owed" is owed
/// BY them, so it never makes "Collect $100 from …" (review 108: Tia's pay became a debt).
pub fn owner_pays(source: &str) -> bool {
    let title = quoted_after(source, "title=")
        .unwrap_or_default()
        .to_lowercase();
    owed_by_owner(&title)
        || title.ends_with(" pay")
        || title.ends_with("'s pay")
        || title.contains("wages")
}

/// No owed field, but a price and a Paid tick (review 144: "Cleaning Jobs" kept price + paid,
/// so Dr. Patel's unpaid $260 never made "Collect $260 from Dr. Patel"): a row that's done
/// work, not ticked paid and has no part payment owes its price.
fn price_unless_ticked(
    fields: &[String],
    rows: Vec<Value>,
) -> Vec<(serde_json::Map<String, Value>, f64)> {
    let Some(pk) = ticked_price_key(fields) else {
        return Vec::new();
    };
    rows.into_iter()
        .filter_map(|r| match r {
            Value::Object(o) => Some(o),
            _ => None,
        })
        .filter(|o| !not_done_work(o) && !marked_paid(o))
        .filter_map(|o| {
            let n = number(o.get(&pk))?;
            (n > 0.005).then_some((o, n))
        })
        .collect()
}

/// The price key of an app that keeps only a price and a Paid tick (no paid amount field).
fn ticked_price_key(fields: &[String]) -> Option<String> {
    let text = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    let tick = fields.iter().any(|f| {
        (f.contains("\"checkbox\"") || f.contains("'checkbox'"))
            && text(f).contains("paid")
            && !text(f).contains("deposit")
    });
    let price = fields.iter().find(|f| {
        (f.contains("\"money\"") || f.contains("'money'"))
            && ["price", "charge", "amount", "total", "fee"]
                .iter()
                .any(|w| text(f).contains(w))
            && !["paid", "deposit", "cost", "tip", "pay ", "wage"]
                .iter()
                .any(|w| text(f).contains(w))
    });
    let part = fields.iter().any(|f| {
        let t = text(f);
        (t.contains("paid") || t.contains("deposit"))
            && (f.contains("money") || f.contains("number"))
    });
    let (true, Some(price), false) = (tick, price, part) else {
        return None;
    };
    quoted_after(price, "key")
}

pub fn owed_rows(source: &str, value: &str) -> Vec<(serde_json::Map<String, Value>, f64)> {
    if owner_pays(source) {
        return Vec::new();
    }
    let filled = fill(source, value).unwrap_or_else(|| value.to_string());
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(&filled) else {
        return Vec::new();
    };
    let words = [
        "owed",
        "owing",
        "balance",
        "outstanding",
        "amount due",
        "left to pay",
        "remaining",
    ];
    let fields = objects_after(source, "fields");
    let Some(key) = fields.iter().find_map(|f| {
        let k = quoted_after(f, "key")?;
        let t = format!("{k} {}", quoted_after(f, "label").unwrap_or_default()).to_lowercase();
        (words.iter().any(|w| t.contains(w)) && !owed_by_owner(&t)).then_some(k)
    }) else {
        return price_unless_ticked(&fields, rows);
    };
    rows.into_iter()
        .filter_map(|r| match r {
            Value::Object(o) => Some(o),
            _ => None,
        })
        .filter(|o| !not_done_work(o))
        .filter_map(|o| {
            let n = number(o.get(&key))?;
            (n > 0.005).then_some((o, n))
        })
        .collect()
}

/// What's owed, split by whether the work's day has come: "who owes me" answers with the first
/// group and says the second is due later (review 90: chat's "Total owed now" mixed them).
pub fn owed_split(source: &str, value: &str, today: chrono::NaiveDate) -> Option<String> {
    let rows = owed_rows(source, value);
    if rows.is_empty() {
        return None;
    }
    let name = |o: &serde_json::Map<String, Value>| {
        [
            "name", "client", "customer", "student", "patient", "member", "guest", "family", "pet",
            "dog", "buyer", "title", "item",
        ]
        .iter()
        .find_map(|k| {
            o.iter()
                .find(|(f, _)| f.eq_ignore_ascii_case(k))
                .and_then(|(_, v)| v.as_str())
                .filter(|v| !v.trim().is_empty())
        })
        .unwrap_or("an entry")
        .to_string()
    };
    let work_day = |o: &serde_json::Map<String, Value>| {
        o.iter()
            .filter(|(k, _)| {
                let k = k.to_lowercase();
                (k.contains("date") || k.contains("pickup") || k.contains("deliver") || k == "when")
                    && !["paid", "deposit", "due", "sent", "created", "ordered"]
                        .iter()
                        .any(|w| k.contains(w))
            })
            .filter_map(|(_, v)| v.as_str())
            .filter_map(|t| chrono::NaiveDate::parse_from_str(t.get(..10)?, "%Y-%m-%d").ok())
            .next()
    };
    let (mut now, mut later) = (Vec::new(), Vec::new());
    let (mut now_sum, mut later_sum) = (0.0, 0.0);
    for (o, owed) in &rows {
        let d = work_day(o);
        let line = match d {
            Some(d) => format!("{} {} ({})", name(o), money(*owed), d.format("%b %-d")),
            None => format!("{} {}", name(o), money(*owed)),
        };
        if d.is_some_and(|d| d > today) {
            later_sum += owed;
            later.push(line);
        } else {
            now_sum += owed;
            now.push(line);
        }
    }
    let mut out = format!(
        "Owed, split by date: owed now (work done) {}{}",
        money(now_sum),
        if now.is_empty() {
            String::new()
        } else {
            format!(" — {}", now.join(", "))
        }
    );
    if !later.is_empty() {
        out.push_str(&format!(
            "; not due yet (work still to come) {} — {}",
            money(later_sum),
            later.join(", ")
        ));
    }
    out.push_str(". For \"who owes me\", give the owed-now group and its total, then the not-due-yet group separately; never one total of both.");
    Some(out)
}

pub fn fill(source: &str, value: &str) -> Option<String> {
    let calcs = calcs(source);
    if calcs.is_empty() {
        return None;
    }
    let Ok(Value::Array(mut rows)) = serde_json::from_str::<Value>(value) else {
        return None;
    };
    let nums = number_fields(source);
    let (fees, paid) = fee_and_paid_keys(source);
    let costs = cost_keys(source);
    let mut changed = false;
    for row in rows.iter_mut() {
        let Some(obj) = row.as_object_mut() else {
            continue;
        };
        let nothing_owed = owes_nothing(obj);
        let fee = fee_owed(obj, &fees, &paid);
        for c in &calcs {
            // A no-show owes its fee, not the groom that never happened.
            if let (Some(f), true) = (fee, is_owed_key(&c.key)) {
                let v = money_value(f);
                if obj.get(&c.key) != Some(&v) {
                    obj.insert(c.key.clone(), v);
                    changed = true;
                }
                continue;
            }
            // Paid (or only quoted, or cancelled): nothing is owed on it, whatever the
            // arithmetic says, so every total, widget and agent reads the same $0.
            if nothing_owed && is_owed_key(&c.key) {
                if obj.get(&c.key) != Some(&Value::from(0)) {
                    obj.insert(c.key.clone(), Value::from(0));
                    changed = true;
                }
                continue;
            }
            // A called-off job made what was kept (a deposit, a fee) less what was already
            // spent on it: a cancelled cake keeps its deposit, the ingredients are gone.
            if is_profit_key(&c.key) && called_off(obj) {
                if let Some(n) = kept_less_spent(obj, &fees, &paid, &costs) {
                    let v = money_value(n);
                    if obj.get(&c.key) != Some(&v) {
                        obj.insert(c.key.clone(), v);
                        changed = true;
                    }
                    continue;
                }
            }
            // A quote hasn't made anything yet, and a cancelled job's price never came in:
            // "profit $2,400" on a quote (review 74) read as money made. Blank, not a guess.
            if is_profit_key(&c.key) && not_done_work(obj) {
                if obj.get(&c.key) != Some(&Value::from("")) {
                    obj.insert(c.key.clone(), Value::from(""));
                    changed = true;
                }
                continue;
            }
            let mut got = value_of(c, obj, &nums);
            // An Owed formula that leaves a booked, unpaid job blank (review 86: Eve's $80
            // dropped out of Owed): it owes its price less what was paid, like every other row.
            // Or gives $0 for it (review 87: Eli's booked lesson owed nothing, so Owed hid it).
            let blank = matches!(&got, None | Some(Value::Null))
                || matches!(&got, Some(Value::String(t)) if t.trim().is_empty())
                || got.as_ref().and_then(Value::as_f64) == Some(0.0);
            if blank && is_owed_key(&c.key) && !not_done_work(obj) {
                if let Some(p) = price_of(source, obj) {
                    let paid_in: f64 = paid.iter().filter_map(|k| number(obj.get(k))).sum();
                    if paid_in < p {
                        got = Some(money_value(p - paid_in));
                    }
                }
            }
            if let Some(v) = got {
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
/// The app's money and number field keys.
pub fn number_field_keys(source: &str) -> Vec<String> {
    number_fields(source).into_keys().collect()
}

/// Each field's key and type ("date", "money", …).
pub fn field_types(source: &str) -> Vec<(String, String)> {
    objects_after(source, "fields")
        .iter()
        .filter_map(|f| {
            Some((
                quoted_after(f, "key")?,
                quoted_after(f, "type").unwrap_or_default(),
            ))
        })
        .collect()
}

/// An app total for money taken in over a period in an app whose rows are paid in parts on
/// different days (a deposit in October, the balance in December): one summed field can't
/// count each part on its own day (review 156: "Taken in this month" summed the price of
/// December shoots and showed $3,400 when $2,800 came in).
pub fn period_money_in_total(source: &str) -> Option<String> {
    let deposit = objects_after(source, "fields")
        .iter()
        .any(|f| f.to_lowercase().contains("deposit"));
    if !deposit {
        return None;
    }
    for t in objects_after(source, "totals") {
        let label = quoted_after(&t, "label").unwrap_or_default();
        let l = label.to_lowercase();
        let money_in = [
            "taken in",
            "received",
            "collected",
            "deposits",
            "income",
            "earned",
            "revenue",
            "money in",
            "paid",
        ]
        .iter()
        .any(|w| l.contains(w))
            && !l.contains("unpaid");
        let lower = t.to_lowercase();
        let period = ["this month", "this week", "today", "month's", "week's"]
            .iter()
            .any(|w| l.contains(w))
            || lower.contains("inthismonth")
            || lower.contains("inthisweek");
        if money_in && period {
            return Some(format!(
                "Not saved: the \"{label}\" total can't count money in for a period here — a deposit and a balance come in on different days, and one summed field counts them on the same one. Leave money taken in this week or month to a widget (moneyIn(rows, inThisMonth) counts each payment on its own day), keep app totals to what's owed and all-time sums, and keep every other field and total as it was."
            ));
        }
    }
    None
}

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

/// The source with the total labelled `label` taken out of its `totals` list, or None when
/// there's no such total. Used when a free model can't get one total right after several tries:
/// the app is saved without it instead of not at all (live check: "Card Inventory" refused six
/// times over its Profit total, so neither the app nor its widget was built).
pub fn without_total(source: &str, label: &str) -> Option<String> {
    let at = source.find("totals")?;
    let rest = &source[at + 6..];
    let open = rest.find('[')?;
    if !rest[..open]
        .chars()
        .all(|c| c.is_whitespace() || matches!(c, '=' | ':' | '{'))
    {
        return None;
    }
    let base = at + 6 + open + 1;
    let mut depth = 0i32;
    let mut start = None;
    for (i, c) in source[base..].char_indices() {
        match c {
            '{' => {
                if depth == 0 {
                    start = Some(base + i);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(st) = start.take() {
                        let end = base + i + 1;
                        if quoted_after(&source[st..end], "label").as_deref() == Some(label) {
                            let after = &source[end..];
                            let gap = after.len() - after.trim_start().len();
                            let (cut_from, cut_to) = if after[gap..].starts_with(',') {
                                let next = &after[gap + 1..];
                                (st, end + gap + 1 + next.len() - next.trim_start().len())
                            } else {
                                // The last total: take the comma before it instead.
                                let before = source[..st].trim_end();
                                match before.strip_suffix(',') {
                                    Some(b) => (b.len(), end),
                                    None => (st, end),
                                }
                            };
                            return Some(format!("{}{}", &source[..cut_from], &source[cut_to..]));
                        }
                    }
                }
            }
            ']' if depth == 0 => break,
            _ => {}
        }
    }
    None
}

/// `where: { status: "Unpaid", paid: false }` as pairs.
fn where_pairs(obj: &str) -> Vec<(String, Value)> {
    let Some(at) = obj.find("where") else {
        return Vec::new();
    };
    let rest = &obj[at + 5..];
    let Some(o) = rest.find('{') else {
        return Vec::new();
    };
    // The matching brace: `where: { date: { inThisMonth: true } }` names a period, not a value.
    let mut depth = 0;
    let mut c = None;
    for (i, ch) in rest[o..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    c = Some(o + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(c) = c else {
        return Vec::new();
    };
    let mut parts = Vec::new();
    let (mut d, mut from) = (0, o + 1);
    for (i, ch) in rest[o + 1..c].char_indices() {
        match ch {
            '{' => d += 1,
            '}' => d -= 1,
            ',' if d == 0 => {
                parts.push(&rest[from..o + 1 + i]);
                from = o + 1 + i + 1;
            }
            _ => {}
        }
    }
    parts.push(&rest[from..c]);
    parts
        .into_iter()
        .filter_map(|pair| {
            let (k, v) = pair.split_once(':')?;
            let k = k.trim().trim_matches(['"', '\'']).to_string();
            let v = v.trim();
            if v.starts_with('{') {
                return None;
            }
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

/// The labels of an app's own totals ("Owed", "To buy").
pub fn total_labels(source: &str) -> Vec<String> {
    objects_after(source, "totals")
        .iter()
        .filter_map(|d| quoted_after(d, "label"))
        .collect()
}

/// An "Owed" or "Taken in" total that adds up the price of every row (review 103: a bread
/// subscription app showed "Owed $168.00" and "Taken in $168.00", both the sum of prices, before
/// and after everyone paid). A price is only owed or taken in for some rows: those totals need a
/// `where` or the app's own balance / paid field. The reason, or None.
pub fn price_counted_as_owed_or_paid(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    // Only where a row can still be unpaid (a paid tick, amount paid, paid date or a Paid /
    // Unpaid choice): in a plain sales log every price is money in.
    let tracks_paying = fields.iter().any(|f| {
        let t = f.to_lowercase();
        t.contains("paid") || t.contains("payment")
    });
    if !tracks_paying {
        return None;
    }
    let worked_out: Vec<String> = calcs(source).into_iter().map(|c| c.key).collect();
    for d in objects_after(source, "totals") {
        if d.contains("where") {
            continue;
        }
        let label = quoted_after(&d, "label").unwrap_or_default();
        let l = label.to_lowercase();
        let owed = ["owed", "balance", "outstanding", "unpaid", "due"]
            .iter()
            .any(|w| l.contains(w));
        let taken = ["taken in", "paid", "received", "collected", "money in"]
            .iter()
            .any(|w| l.contains(w))
            && !l.contains("unpaid");
        if !owed && !taken {
            continue;
        }
        let Some(key) = quoted_after(&d, "sum") else {
            continue;
        };
        if worked_out.contains(&key) {
            continue;
        }
        let Some(f) = fields
            .iter()
            .find(|f| quoted_after(f, "key").as_deref() == Some(key.as_str()))
        else {
            continue;
        };
        let t = format!("{key} {}", quoted_after(f, "label").unwrap_or_default()).to_lowercase();
        let pricey = ["price", "rate", "fee", "charge", "total", "cost", "amount"]
            .iter()
            .any(|w| t.contains(w));
        let money_word = [
            "paid",
            "owed",
            "balance",
            "deposit",
            "received",
            "due",
            "outstanding",
            "collected",
        ]
        .iter()
        .any(|w| t.contains(w));
        if pricey && !money_word {
            return Some(format!(
                "Not saved: the \"{label}\" total adds up \"{key}\" on every row, so it shows the full price whether or not they've paid. Count only the rows it means: add a where (e.g. {{label:\"{label}\", sum:\"{key}\", where:{{ paid: {} }}}}) or sum the app's own amount-paid / balance field."
                ,
                if owed { "false" } else { "true" }
            ));
        }
    }
    None
}

/// A total that narrows on a field the app doesn't have (`where: { status: "Paid" }` in an
/// app that records payment with a "Paid" checkbox) counts nothing, forever: "Paid 0".
/// `Some(reason)` naming the total, the missing key and the real fields.
pub fn total_on_missing_field(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    if fields.is_empty() {
        return None;
    }
    let keys: Vec<String> = fields
        .iter()
        .filter_map(|f| quoted_after(f, "key"))
        .collect();
    for d in objects_after(source, "totals") {
        let label = quoted_after(&d, "label").unwrap_or_default();
        // A total adding up a date (review 157: "Owed" summed "Balance due date" and read $0).
        if let Some(sum) = quoted_after(&d, "sum") {
            if let Some(f) = fields
                .iter()
                .find(|f| quoted_after(f, "key").as_deref() == Some(sum.as_str()))
            {
                if quoted_after(f, "type").as_deref() == Some("date") {
                    return Some(format!(
                        "Not saved: the \"{label}\" total adds up \"{sum}\", which is a date, so it always reads $0. Sum a money field — add {{key:\"owed\", label:\"Owed\", type:\"money\", compute:(r)=>…}} if it needs working out — and keep every other field and total as it was."
                    ));
                }
            }
        }
        // A total works one field out: `compute` on a total is ignored, so "Jo Pay" showed the
        // hours ("8") instead of $160 (review 144).
        if d.contains("compute") {
            return Some(format!(
                "Not saved: the \"{label}\" total has a compute, but totals only add up a field (sum) or count rows, so it would show the plain sum instead. Put the formula on a field — {{key:\"…\", label:\"{label}\", type:\"money\", compute:(r)=>…}} in fields — and have the total sum that field."
            ));
        }
        // "Owed" adding up what was paid on unpaid rows is always $0.00 (review 145:
        // {label:"Owed this week", sum:"amountPaid", where:{paid:false}}).
        let l = label.to_lowercase();
        if [
            "owed",
            "owing",
            "unpaid",
            "outstanding",
            "balance",
            "due",
            "to collect",
        ]
        .iter()
        .any(|w| l.contains(w))
            && !owed_by_owner(&l)
        {
            if let Some(k) = quoted_after(&d, "sum").filter(|k| {
                let kl = k.to_lowercase();
                (kl.contains("paid") || kl.contains("deposit") || kl.contains("received"))
                    && !kl.contains("unpaid")
            }) {
                return Some(format!(
                    "Not saved: the \"{label}\" total adds up \"{k}\" — what was already paid — so on unpaid rows it's always $0.00. Add a field for what's still owed, {{key:\"owed\", label:\"Owed\", type:\"money\", compute:(r)=>r.paid ? 0 : Math.max(0, (r.price || 0) - (r.{k} || 0))}} (use the app's own price field), and have \"{label}\" sum \"owed\"."
                ));
            }
        }
        // Adding up a field the app doesn't have shows $0.00 forever (review 144: "Owed" summed
        // "balance", and no field was called that).
        if let Some(k) = quoted_after(&d, "sum").filter(|k| !keys.contains(k)) {
            return Some(format!(
                "Not saved: the \"{label}\" total adds up \"{k}\", but the app has no such field, so it would always show 0. Its fields are: {}. Sum one of those, or add the field (for what's owed: {{key:\"{k}\", label:\"{label}\", type:\"money\", compute:(r)=>…}} — 0 once paid).",
                keys.join(", ")
            ));
        }
        for (k, v) in where_pairs(&d) {
            if !keys.contains(&k) {
                return Some(format!(
                    "Not saved: the \"{label}\" total narrows on \"{k}\" ({v}), but the app has no such field, so it would always show 0. Its fields are: {}. Narrow on one of those (a checkbox reads true or false, e.g. where: {{ paid: true }}).",
                    keys.join(", ")
                ));
            }
        }
    }
    None
}

/// A Profit total that adds up a field nobody fills in: a plain "profit" field with no
/// `compute` stays empty, so the total reads $0.00 forever (review 138).
pub fn profit_total_never_filled(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    for d in objects_after(source, "totals") {
        let label = quoted_after(&d, "label").unwrap_or_default();
        let Some(sum) = quoted_after(&d, "sum") else {
            continue;
        };
        if !is_profit_key(&sum.to_lowercase()) && !is_profit_key(&label.to_lowercase()) {
            continue;
        }
        let field = fields
            .iter()
            .find(|f| quoted_after(f, "key").as_deref() == Some(sum.as_str()));
        if field.is_some_and(|f| !f.contains("compute")) {
            return Some(format!(
                "Not saved: the \"{label}\" total adds up \"{sum}\", a field nobody fills in, so it would always show $0.00. Give that field a compute that works it out from the row (e.g. compute: (r) => r.price - r.parts), or total the price and costs instead."
            ));
        }
    }
    None
}

/// A total that adds up a tick box ("Pack paid" summing `packPaid`): it shows 1 in one place
/// and $0.00 in another, never the money (review 109: "Pack paid $0.00" with $200 paid).
pub fn sums_a_tick_box(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    for d in objects_after(source, "totals") {
        let Some(key) = quoted_after(&d, "sum") else {
            continue;
        };
        let Some(f) = fields
            .iter()
            .find(|f| quoted_after(f, "key").as_deref() == Some(key.as_str()))
        else {
            continue;
        };
        if !f.contains("checkbox") {
            continue;
        }
        let label = quoted_after(&d, "label").unwrap_or_else(|| key.clone());
        // The money the tick is about: a money field sharing its first word (packPaid → packPrice).
        let stem: String = key
            .chars()
            .take_while(|c| c.is_lowercase())
            .collect::<String>();
        let money = fields
            .iter()
            .filter(|g| g.contains("money"))
            .filter_map(|g| quoted_after(g, "key"))
            .find(|k| stem.len() >= 3 && k.starts_with(&stem) && *k != key)
            .unwrap_or_else(|| "price".into());
        return Some(format!(
            "Not saved: the \"{label}\" total adds up the tick box \"{key}\", so it shows 1 or $0.00, never the money. For the money paid write {{label:\"{label}\", sum:\"{money}\", where:{{ {key}: true }}}}; to count ticked rows write {{label:\"{label}\", count: true, where:{{ {key}: true }}}}. Keep every other field and total as it was."
        ));
    }
    None
}

/// Money in worked out by adding up profit ("Taken in $101.11" beside "$101.11 profit", review
/// 111: `takenIn = rows.reduce((s, r) => s + r.profit)`): the two lines always match and the
/// money taken in is never shown. A Tracker total labelled as money in that sums a profit field
/// is the same mistake.
pub fn money_in_adds_profit(source: &str) -> Option<String> {
    let money_in = |w: &str| {
        let w = w.to_lowercase().replace(['_', ' ', '-'], "");
        [
            "takenin",
            "moneyin",
            "revenue",
            "income",
            "sales",
            "grosssales",
            "totalsales",
            "gross",
            "earned",
            "takings",
        ]
        .iter()
        .any(|m| {
            w == *m || w.starts_with(&format!("{m}this")) || w.starts_with(&format!("total{m}"))
        })
    };
    let why = |what: &str| {
        format!(
            "Not saved: \"{what}\" adds up profit, so it always shows the same number as profit and never the money that came in. Work money in out from the sale price field (what the customer paid), and keep profit as its own line."
        )
    };
    for d in objects_after(source, "totals") {
        let (Some(label), Some(sum)) = (quoted_after(&d, "label"), quoted_after(&d, "sum")) else {
            continue;
        };
        if money_in(&label) && sum.to_lowercase().contains("profit") {
            return Some(why(&label));
        }
    }
    for line in source.lines() {
        let t = line.trim_start();
        let rest = ["const ", "let ", "var "]
            .iter()
            .find_map(|k| t.strip_prefix(k))
            .unwrap_or("");
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() || !money_in(&name) {
            continue;
        }
        let Some((_, value)) = rest.split_once('=') else {
            continue;
        };
        if value.to_lowercase().contains("profit") {
            return Some(why(&name));
        }
    }
    None
}

/// A worked-out field Kestrel can't work out itself (a block body with `const`/`if`/`return`,
/// or a call it doesn't know): the app would show one number while widgets and agents, which
/// read Kestrel's own calculation, show another. `Some(reason)` naming the field.
pub fn uncomputable(source: &str) -> Option<String> {
    let nums = number_fields(source);
    let mut row = serde_json::Map::new();
    for f in objects_after(source, "fields") {
        let Some(k) = quoted_after(&f, "key") else {
            continue;
        };
        let v = if nums.contains_key(&k) {
            Value::from(1)
        } else if f.contains("checkbox") {
            Value::Bool(false)
        } else if f.contains("\"date\"") || f.contains("'date'") {
            Value::from("2026-01-01")
        } else {
            Value::from("x")
        };
        row.insert(k, v);
    }
    for c in calcs(source) {
        if value_of(&c, &row, &nums).is_none() {
            return Some(format!(
                "Not saved: Kestrel can't work out \"{}\" as written, so the app would show one number while widgets and agents show another. Write each worked-out field as one expression, no braces, const or return — e.g. compute: (r) => r.status === \"Cancelled\" ? 0 : Math.max(0, Number(r.price || 0) - Number(r.deposit || 0) - Number(r.paid || 0)) — and keep every other field and total as it was.",
                c.key
            ));
        }
    }
    None
}

/// A balance formula that can't be right: tried on a $1,000 job with a $300 deposit and $500
/// paid, a balance owed comes out above the price or below zero (a rebuild once turned
/// `price - deposit - paid` into `price - deposit + paid`). `Some(reason)` to send back.
/// A profit formula that depends on whether a row is paid or on its status ("paid ? price -
/// ingredients : 0"): every unpaid order read $0 profit (review 75). Profit is price minus
/// costs on every row; Kestrel blanks quotes and works out cancelled rows itself.
/// A list whose rows have nothing to name them: every row shows as "—" (review 84: supply
/// rows "— · Dec 2 · $45.00"). One plain text field besides the notes names each row.
/// Two fields for the same person ("Client" and "Student", review 146): the form asks twice,
/// rows get one or the other, and owed and to-dos split one person in two.
pub fn two_person_fields(source: &str) -> Option<String> {
    const WHO: [&str; 6] = [
        "client", "customer", "student", "patient", "member", "guest",
    ];
    let keys: Vec<String> = objects_after(source, "fields")
        .iter()
        .filter_map(|f| quoted_after(f, "key"))
        .filter(|k| WHO.contains(&k.to_lowercase().as_str()))
        .collect();
    (keys.len() >= 2).then(|| {
        format!(
            "Not saved: \"{}\" and \"{}\" both name who a row is for, so the form asks twice and one person's rows split in two. Keep one of them and remove the other (and any total or filter on it), keeping every other field as it was.",
            keys[0], keys[1]
        )
    })
}

pub fn no_name_field(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    if fields.len() < 2 {
        return None;
    }
    let named = fields.iter().any(|f| {
        let key = quoted_after(f, "key").unwrap_or_default().to_lowercase();
        let ty = quoted_after(f, "type").unwrap_or_default();
        (ty.is_empty() || ty == "text")
            && !["notes", "note", "details", "comments"].contains(&key.as_str())
    });
    (!named).then(|| {
        "Not saved: no field names a row, so every entry would show as \"—\". Add a plain text field first in the fields list (e.g. {key:\"item\", label:\"Item\"} or {key:\"client\", label:\"Client\"}) and keep every other field and total as it was.".to_string()
    })
}

/// A total labelled as money ("Owed", "Taken in") that counts rows: it shows "2" where they
/// read dollars (review 125: Owed 2 in the Jobs and Pay apps).
pub fn count_as_money(source: &str) -> Option<String> {
    for t in objects_after(source, "totals") {
        let label = quoted_after(&t, "label").unwrap_or_default();
        let l = label.to_lowercase();
        // A total with no sum counts rows (review 154: "Balance owed 1").
        let counts = quoted_after(&t, "sum").is_none();
        let money = [
            "owed", "owing", "taken in", "profit", "spent", "earned", "revenue", "income", "paid",
            "cost", "balance", "made",
        ]
        .iter()
        .any(|w| l.contains(w));
        let says_count = [
            "count", "number", "#", "how many", "jobs", "sessions", "visits", "orders", "unpaid",
            "entries", "lessons", "items",
        ]
        .iter()
        .any(|w| l.contains(w));
        if counts && money && !says_count {
            return Some(format!(
                "Not saved: the total \"{label}\" counts entries, so it shows a number like 2 where they'd read dollars. Make it add up the money field (sum: the amount or owed field), or label it as a count (\"Unpaid jobs\"), and keep every other field and total as it was."
            ));
        }
    }
    None
}

/// Bookings with no date: "who's booked tomorrow" and this week's money can't be worked out,
/// and a booked visit reads as owed (review 122: a stylist's Services app had no date at all).
pub fn no_date_field(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    if fields.len() < 2 {
        return None;
    }
    let booked = fields.iter().any(|f| {
        let f = f.to_lowercase();
        [
            "booked",
            "appointment",
            "booking",
            "no-show",
            "no show",
            "noshow",
        ]
        .iter()
        .any(|w| f.contains(w))
    });
    let dated = fields.iter().any(|f| {
        let ty = quoted_after(f, "type").unwrap_or_default();
        let text = format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase();
        // A balance-due or paid-on date isn't the booking's own date (review 173: a Bookings
        // app with only "dueDate" and "depositOn" left Sam's Dec 14 session undated).
        // Nor is the day the booking was made (review 177: "Date booked" was the only date, so
        // Jan 9, Dec 14 and Dec 19 were saved nowhere and every shoot read as today).
        let money_day = ["due", "paid", "deposit", "payment", "_on", "balance"]
            .iter()
            .any(|w| text.contains(w))
            || (text.contains("booked") && !text.contains("booked for"))
            || quoted_after(f, "key").is_some_and(|k| k.ends_with("On"));
        !money_day
            && (ty == "date"
                || text.contains("date")
                || text.contains("day")
                || text.contains("when"))
    });
    (booked && !dated).then(|| {
        "Not saved: this list takes bookings but has no date for the day of the work itself (the day it was booked, paid or due isn't that), so \"who's booked tomorrow\" and this week's money can't be worked out. Add {key:\"date\", label:\"Date\", type:\"date\"} (and a plain {key:\"time\", label:\"Time\"} if they book by the hour) and keep every other field and total as it was.".to_string()
    })
}

/// A list with a price and a deposit but nowhere to see what's still owed: a session with a $25
/// deposit just says "Not paid", so it reads as the whole $60 owed (review 88).
pub fn no_owed_field(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    let text = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    let has = |words: &[&str]| {
        fields
            .iter()
            .any(|f| words.iter().any(|w| text(f).contains(w)))
    };
    // A "Balance due date" is a day, not what's owed (review 157).
    let has_amount = |words: &[&str]| {
        fields.iter().any(|f| {
            quoted_after(f, "type").as_deref() != Some("date")
                && words.iter().any(|w| text(f).contains(w))
        })
    };
    let priced = has(&["price", "rate", "fee", "charge", "cost per"]);
    let deposit = has(&["deposit"]);
    let owed = has_amount(&[
        "owed",
        "owing",
        "balance",
        "outstanding",
        "due amount",
        "amount due",
        "left to pay",
        "remaining",
    ]);
    (priced && deposit && !owed).then(|| {
        "Not saved: it keeps a price and a deposit but no field shows what's still owed, so a row with a deposit reads as the full price unpaid. Add {key:\"owed\", label:\"Owed\", type:\"money\", compute:(r)=>…} worked out as price minus deposit minus any amount paid (0 once marked paid, cancelled, or a quote), and keep every other field and total as it was.".to_string()
    })
}

/// `after` with today's date filled into a payment's own day field when the payment went up and
/// that day was left blank (review 154: deposits and a $1,800 balance were saved with no day, so
/// "taken in this month" read $0). `None` when nothing needed filling.
pub fn payment_days(
    source: &str,
    before: Option<&str>,
    after: &str,
    today: &str,
) -> Option<String> {
    let fields = objects_after(source, "fields");
    let text = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    let worked_out: Vec<String> = calcs(source).into_iter().map(|c| c.key).collect();
    let dates: Vec<(String, String)> = fields
        .iter()
        .filter(|f| quoted_after(f, "type").as_deref() == Some("date"))
        .filter_map(|f| Some((quoted_after(f, "key")?, text(f))))
        .collect();
    let mut pairs: Vec<(String, String)> = Vec::new();
    for f in &fields {
        let ty = quoted_after(f, "type").unwrap_or_default();
        let Some(k) = quoted_after(f, "key") else {
            continue;
        };
        let t = text(f);
        let pays = (t.contains("deposit")
            || t.contains("paid")
            || t.contains("received")
            || t.contains("collected"))
            && !t.contains("unpaid");
        if !(ty == "money" || ty == "number") || !pays || worked_out.contains(&k) {
            continue;
        }
        let stem = k
            .to_lowercase()
            .replace("paid", "")
            .replace("amount", "")
            .replace("received", "")
            .replace('_', "");
        let deposit = t.contains("deposit");
        let day = dates
            .iter()
            .find(|(dk, _)| stem.len() >= 3 && dk.to_lowercase().contains(&stem))
            .or_else(|| {
                dates.iter().find(|(_, dt)| {
                    if deposit {
                        dt.contains("deposit")
                    } else {
                        (dt.contains("paid") || dt.contains("received")) && !dt.contains("deposit")
                    }
                })
            });
        if let Some((dk, _)) = day {
            pairs.push((k, dk.clone()));
        }
    }
    if pairs.is_empty() {
        return None;
    }
    let mut rows: Value = serde_json::from_str(after).ok()?;
    let old: Vec<Value> = before
        .and_then(|b| serde_json::from_str::<Value>(b).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let mut changed = false;
    for row in rows.as_array_mut()? {
        let prev = row
            .get("id")
            .and_then(|id| old.iter().find(|o| o.get("id") == Some(id)))
            .cloned();
        let Some(obj) = row.as_object_mut() else {
            continue;
        };
        for (k, dk) in &pairs {
            let now = number(obj.get(k)).unwrap_or(0.0);
            let was = prev.as_ref().and_then(|p| number(p.get(k))).unwrap_or(0.0);
            let blank = obj
                .get(dk)
                .is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()));
            if now > was && blank {
                obj.insert(dk.clone(), Value::String(today.to_string()));
                changed = true;
            }
        }
    }
    changed.then(|| rows.to_string())
}

/// A total named for money paid that adds up what's still owed, or the other way round
/// (review 154: "Balance paid" summed the Owed field and showed $600 after a couple paid in full).
pub fn paid_total_sums_owed(source: &str) -> Option<String> {
    for t in objects_after(source, "totals") {
        let label = quoted_after(&t, "label").unwrap_or_default();
        let l = label.to_lowercase();
        let Some(sum) = quoted_after(&t, "sum") else {
            continue;
        };
        let k = sum.to_lowercase();
        let paid_label = (l.contains("paid") || l.contains("received") || l.contains("taken in"))
            && !l.contains("unpaid")
            && !l.contains("owed");
        let owed_label = ["owed", "owing", "unpaid", "outstanding"]
            .iter()
            .any(|w| l.contains(w));
        let owed_sum = is_owed_key(&sum);
        let paid_sum = (k.contains("paid") || k.contains("deposit") || k.contains("received"))
            && !k.contains("unpaid");
        if (paid_label && owed_sum) || (owed_label && paid_sum) {
            return Some(format!(
                "Not saved: the \"{label}\" total adds up \"{sum}\", which is {}. Make it sum the field it's named for, and keep every other field and total as it was.",
                if owed_sum { "what's still owed, not what was paid" } else { "what was paid, not what's still owed" }
            ));
        }
    }
    None
}

/// An owed or price field worked out from the booking type alone, with each type's amount typed
/// into the formula: a type it doesn't name is never owed anything and a changed price is never
/// seen (review 158: `r.type==="Wedding half-day"?1800:r.type==="Wedding full-day"?2800:0` left a
/// $350 portrait owing $0, so it was missing from Owed and from the 14-day list).
pub fn fixed_amount_by_choice(source: &str) -> Option<String> {
    let types: std::collections::HashMap<String, String> =
        field_types(source).into_iter().collect();
    for c in calcs(source) {
        let k = c.key.to_lowercase();
        if !(is_owed_key(&c.key) || k.contains("price") || k.contains("total") || k.contains("fee"))
        {
            continue;
        }
        if !c.body.contains('?') {
            continue;
        }
        let prefix = format!("{}.", c.arg);
        let read: Vec<String> = c
            .body
            .match_indices(&prefix)
            .map(|(i, _)| {
                c.body[i + prefix.len()..]
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                    .collect()
            })
            .collect();
        let reads_amount = read.iter().any(|f| {
            matches!(
                types.get(f).map(String::as_str),
                Some("money") | Some("number")
            )
        });
        if reads_amount {
            continue;
        }
        let amounts: Vec<String> = c
            .body
            .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
            .filter(|n| n.parse::<f64>().is_ok_and(|v| v >= 10.0))
            .map(str::to_string)
            .collect();
        if amounts.len() < 2 {
            continue;
        }
        return Some(format!(
            "Not saved: \"{}\" types each choice's amount into the formula ({}), so any other choice is owed $0 and a changed price is never seen. Add a money field for the price (fill it from the type when you add a row), work \"{}\" out from that price minus what was paid, e.g. (r) => Math.max(0, (r.price||0) - (r.deposit||0) - (r.paid||0)), and keep every other field and total as it was.",
            c.key,
            amounts.join(", "),
            c.key
        ));
    }
    None
}

/// An Owed total that adds up a field which never drops when a payment comes in, while another
/// field takes the payments off it (review 158: "Owed $4,600" summed `balance_due`, next to
/// "Balance unpaid" = balance_due − balancePaid, and a paid couple still showed $1,800 owed).
pub fn owed_total_skips_payments(source: &str) -> Option<String> {
    let all = calcs(source);
    for t in objects_after(source, "totals") {
        let label = quoted_after(&t, "label").unwrap_or_default();
        let l = label.to_lowercase();
        if !["owed", "owing", "unpaid", "outstanding", "balance", "due"]
            .iter()
            .any(|w| l.contains(w))
        {
            continue;
        }
        let Some(sum) = quoted_after(&t, "sum") else {
            continue;
        };
        let taken_off = all.iter().find(|c| {
            c.key != sum && c.body.contains(&format!("{}.{}", c.arg, sum)) && c.body.contains('-')
        });
        if let Some(c) = taken_off {
            return Some(format!(
                "Not saved: the \"{label}\" total adds up \"{sum}\", which stays the same after a payment; \"{}\" takes the payments off it. Make what's owed one field: work \"{sum}\" out as the price minus every payment (or remove it and sum \"{}\"), so every row and total shows the same owed. Keep every other field and total as it was.",
                c.key, c.key
            ));
        }
    }
    None
}

/// An owed field worked out from the price and some payments but not all of them (review 161:
/// `balanceDue = price - deposit` beside a `balancePaid` field, so a couple who paid in full
/// still showed $1,800 owed and the app's Owed read $4,950 for $3,150).
pub fn owed_calc_skips_payments(source: &str) -> Option<String> {
    let all = calcs(source);
    let owed = all.iter().find(|c| is_owed_key(&c.key))?;
    let (_, paid) = fee_and_paid_keys(source);
    if paid.len() < 2 {
        return None;
    }
    // What the owed sum reads, through any worked-out field it uses ("price - takenIn").
    let mut seen = vec![owed.key.clone()];
    let mut text = owed.body.clone();
    loop {
        let more: Vec<&Calc> = all
            .iter()
            .filter(|c| !seen.contains(&c.key) && reads_key(&text, &c.key))
            .collect();
        if more.is_empty() {
            break;
        }
        for c in more {
            seen.push(c.key.clone());
            text.push(' ');
            text.push_str(&c.body);
        }
    }
    let taken: Vec<&String> = paid.iter().filter(|k| reads_key(&text, k)).collect();
    if taken.is_empty() {
        return None;
    }
    let missed: Vec<&String> = paid.iter().filter(|k| !reads_key(&text, k)).collect();
    if missed.is_empty() {
        return None;
    }
    let mut all_paid: Vec<String> = paid.iter().map(|k| format!("(r.{k}||0)")).collect();
    all_paid.sort();
    Some(format!(
        "Not saved: \"{}\" takes off {} but not {}, so it stays the same after that money comes in. Work it out as the price minus every payment, e.g. compute:(r)=>Math.max(0, Number(r.price||0) - {}), and keep every other field and total as it was.",
        owed.key,
        taken.iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(" and "),
        missed.iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(" and "),
        all_paid.join(" - ")
    ))
}

/// `r.paid` in `r.paidOn + r.paid`: the key itself, not a longer key that starts with it.
fn reads_key(text: &str, key: &str) -> bool {
    text.match_indices(key).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + key.len()..].chars().next();
        !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
            && !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// A "Taken in" total that adds up the price: what a booking costs, not what came in (review
/// 163: "Taken in" summed `price` on Booked rows, money nobody had paid yet).
pub fn money_in_total_sums_price(source: &str) -> Option<String> {
    let (_, paid) = fee_and_paid_keys(source);
    for t in objects_after(source, "totals") {
        let label = quoted_after(&t, "label").unwrap_or_default();
        let l = label.to_lowercase();
        if !["taken in", "received", "collected", "money in", "came in"]
            .iter()
            .any(|w| l.contains(w))
        {
            continue;
        }
        let Some(sum) = quoted_after(&t, "sum") else {
            continue;
        };
        let k = sum.to_lowercase();
        let pricey = ["price", "total", "charge", "rate", "fee", "quote"]
            .iter()
            .any(|w| k.contains(w))
            && !["paid", "deposit", "received", "collected", "taken", "in"]
                .iter()
                .any(|w| k == *w || k.contains("paid") || k.contains("deposit"));
        if !pricey || paid.contains(&sum) {
            continue;
        }
        let parts: Vec<String> = paid.iter().map(|p| format!("(r.{p}||0)")).collect();
        let how = if parts.is_empty() {
            "add a money field for what they paid and sum that".to_string()
        } else {
            format!(
                "add {{key:\"takenIn\",label:\"Taken in\",type:\"money\",compute:(r)=>{}}} and sum \"takenIn\"",
                parts.join("+")
            )
        };
        return Some(format!(
            "Not saved: the \"{label}\" total adds up \"{sum}\", what the work costs, not money that came in. Taken in is the deposits and payments: {how}. Keep every other field and total as it was."
        ));
    }
    None
}

/// A "Taken in" total that adds up one payment field while another payment field exists (review
/// 158: "Taken in" summed only deposits, so a $1,800 balance paid never showed).
pub fn money_in_total_misses_payments(source: &str) -> Option<String> {
    let types: std::collections::HashMap<String, String> =
        field_types(source).into_iter().collect();
    let paid: Vec<String> = types
        .iter()
        .filter(|(k, ty)| {
            let l = k.to_lowercase();
            matches!(ty.as_str(), "money" | "number")
                && (l.contains("paid") || l.contains("deposit") || l.contains("received"))
                && !l.contains("unpaid")
                && !l.contains("required")
                && !is_owed_key(k)
        })
        .map(|(k, _)| k.clone())
        .collect();
    if paid.len() < 2 {
        return None;
    }
    for t in objects_after(source, "totals") {
        let label = quoted_after(&t, "label").unwrap_or_default();
        let l = label.to_lowercase();
        let money_in = ["taken in", "received", "collected", "money in", "income"]
            .iter()
            .any(|w| l.contains(w));
        if !money_in {
            continue;
        }
        let Some(sum) = quoted_after(&t, "sum") else {
            continue;
        };
        if !paid.contains(&sum) {
            continue;
        }
        let mut others: Vec<String> = paid.iter().filter(|k| **k != sum).cloned().collect();
        others.sort();
        return Some(format!(
            "Not saved: the \"{label}\" total adds up only \"{sum}\", so {} never count. Add a money field worked out as every payment added up, e.g. {{key:\"takenIn\",label:\"Taken in\",type:\"money\",compute:(r)=>(r.{sum}||0)+{}}}, sum that, and keep every other field and total as it was.",
            others.iter().map(|o| format!("\"{o}\"")).collect::<Vec<_>>().join(" and "),
            others.iter().map(|o| format!("(r.{o}||0)")).collect::<Vec<_>>().join("+")
        ));
    }
    None
}

/// Deposits and payments with no day they came in: "taken in this month" can't tell an October
/// deposit from December money, so it shows $0 or the wrong month (review 154: a photographer's
/// widget read "Taken in $0.00" all month with $2,800 received). `Some(reason)` naming the date
/// fields to add.
/// A payment that takes the row's owed below zero: more came in than the price (review 159:
/// "paid their $1,800 balance" saved Paid $2,400 beside a $600 deposit, so Owed read -$600
/// and taken in counted $600 twice).
pub fn owed_below_zero(source: &str, row: &serde_json::Map<String, Value>) -> Option<String> {
    let calcs = calcs(source);
    let owed = calcs.iter().find(|c| is_owed_key(&c.key))?;
    let one = serde_json::to_string(&vec![Value::Object(row.clone())]).ok()?;
    // The app's own sum often floors at zero (`Math.max(0, …)`), which hid a $2,400 "paid" on
    // top of a $600 deposit for a $2,400 job (review 160): work it out without the floor.
    let unfloored = source
        .replace("Math.max(0,", "Math.max(-999999999,")
        .replace("Math.max(0 ,", "Math.max(-999999999,");
    let filled = fill(&unfloored, &one).unwrap_or(one);
    let rows: Vec<Value> = serde_json::from_str(&filled).ok()?;
    let n = number(rows.first()?.get(&owed.key))?;
    let (_, paid) = fee_and_paid_keys(source);
    if n > -0.005 {
        return None;
    }
    let parts: Vec<String> = paid
        .iter()
        .filter_map(|k| {
            number(row.get(k))
                .filter(|v| *v > 0.0)
                .map(|v| format!("{k} {}", money(v)))
        })
        .collect();
    Some(format!(
        "Not saved: that makes {} {} on this entry — {} add up to more than the price {}. Each payment field holds only its own money: write what they said came in this time (a balance paid after the deposit is the balance, not the price). Nothing was changed.",
        owed.key,
        money(n),
        parts.join(" + "),
        price_of(source, row).map(money).unwrap_or_default()
    ))
}

pub fn payment_without_day(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    let text = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    let worked_out: Vec<String> = calcs(source).into_iter().map(|c| c.key).collect();
    let money = |f: &String| {
        let ty = quoted_after(f, "type").unwrap_or_default();
        (ty == "money" || ty == "number")
            && !quoted_after(f, "key").is_some_and(|k| worked_out.contains(&k))
    };
    let dates: Vec<String> = fields
        .iter()
        .filter(|f| quoted_after(f, "type").as_deref() == Some("date"))
        .map(text)
        .collect();
    let deposits: Vec<&String> = fields
        .iter()
        .filter(|f| money(f) && text(f).contains("deposit"))
        .collect();
    if deposits.is_empty() {
        return None;
    }
    let others: Vec<&String> = fields
        .iter()
        .filter(|f| {
            let t = text(f);
            money(f)
                && !t.contains("deposit")
                && (t.contains("paid") || t.contains("received") || t.contains("collected"))
                && !t.contains("unpaid")
        })
        .collect();
    let mut need = Vec::new();
    // Nowhere to say the rest was paid (review 155: "they paid their $1,800 balance" became a
    // status change, and owed kept the $1,800).
    let ticked = fields.iter().any(|f| {
        let t = text(f);
        let ty = quoted_after(f, "type").unwrap_or_default();
        (ty == "checkbox" && t.contains("paid") && !t.contains("deposit"))
            || f.contains("\"Paid\"")
            || f.contains("'Paid'")
            || f.contains("\"Paid in full\"")
    });
    // A Paid tick can't say how much of the rest came in or when (review 157: the $1,800
    // balance never counted as money in).
    let _ = ticked;
    if others.is_empty() {
        need.push(
            "{key:\"balancePaid\", label:\"Balance paid\", type:\"money\"} and {key:\"balancePaidOn\", label:\"Balance paid on\", type:\"date\"} (and take balancePaid off what's owed)".to_string(),
        );
    }
    if !dates.iter().any(|d| d.contains("deposit")) {
        let k = quoted_after(deposits[0], "key").unwrap_or_default();
        need.push(format!(
            "{{key:\"{k}On\", label:\"Deposit paid on\", type:\"date\"}}"
        ));
    }
    for f in others {
        let k = quoted_after(f, "key").unwrap_or_default();
        let stem = k
            .to_lowercase()
            .replace("paid", "")
            .replace("amount", "")
            .replace("received", "")
            .replace('_', "");
        let has = dates.iter().any(|d| {
            !d.contains("deposit")
                && ((stem.len() >= 3 && d.contains(&stem))
                    || d.contains("paid")
                    || d.contains("received"))
        });
        if !has {
            let label = quoted_after(f, "label").unwrap_or_else(|| k.clone());
            need.push(format!(
                "{{key:\"{k}On\", label:\"{label} on\", type:\"date\"}}"
            ));
        }
    }
    (!need.is_empty()).then(|| {
        format!(
            "Not saved: it takes deposits and payments but not the day each came in, so money taken in this month or week can't be worked out (a deposit paid in October would count as December money, or not at all). Add {} and keep every other field and total as it was.",
            need.join(" and ")
        )
    })
}

/// A priced list that keeps how each one was paid ("Venmo" / "Card") but has no way to say it
/// wasn't (review 127: an unpaid session and a late cancel read as paid, and "who owes me?"
/// answered $0 when $160 was owed).
/// A money field's key and label, lowercased together ("paid Paid").
fn money_fields(source: &str) -> Vec<(String, String, bool)> {
    objects_after(source, "fields")
        .into_iter()
        .filter(|f| f.contains("\"money\"") || f.contains("'money'"))
        .filter_map(|f| {
            let key = quoted_after(&f, "key")?;
            let label = quoted_after(&f, "label").unwrap_or_default();
            Some((key, label, f.contains("compute")))
        })
        .collect()
}

/// A tick saved into a money field (review 166: `paid: true` on "Paid", a money field, so the
/// $1,800 balance was nowhere and taken in stayed $1,000).
pub fn tick_in_money_field(source: &str, row: &serde_json::Map<String, Value>) -> Option<String> {
    let (key, label, _) = money_fields(source)
        .into_iter()
        .find(|(k, _, computed)| !computed && row.get(k).is_some_and(Value::is_boolean))?;
    Some(format!(
        "Not saved: \"{}\" ({key}) holds a dollar amount, not yes/no. Save the amount that came in (e.g. {key}: 1800) with its date, then reply.",
        if label.is_empty() { key.clone() } else { label }
    ))
}

/// Owed that leaves out the deposit while the app keeps the deposit apart from "Paid" (review
/// 166: Owed = price − paid, so a $600 deposit never came off and a $2,400 job owed $2,400).
pub fn owed_skips_deposit(source: &str) -> Option<String> {
    let fields = money_fields(source);
    let deposit = fields
        .iter()
        .find(|(k, l, c)| !c && format!("{k} {l}").to_lowercase().contains("deposit"))?;
    let paid = fields.iter().find(|(k, l, c)| {
        let t = format!("{k} {l}").to_lowercase();
        !c && t.contains("paid") && !t.contains("deposit") && !t.contains("unpaid")
    })?;
    let paid_label = format!("{} {}", paid.0, paid.1).to_lowercase();
    if [
        "incl",
        "includ",
        "total paid",
        "with deposit",
        "so far",
        "all paid",
    ]
    .iter()
    .any(|w| paid_label.contains(w))
    {
        return None;
    }
    let owed = calcs(source).into_iter().find(|c| is_owed_key(&c.key))?;
    if reads_key(&owed.body, &deposit.0) || !reads_key(&owed.body, &paid.0) {
        return None;
    }
    Some(format!(
        "Not saved: \"{}\" takes off \"{}\" but not the deposit \"{}\", so a paid deposit never comes off what's owed. Work it out as compute:(r)=>Math.max(0, Number(r.price||0) - Number(r.{}||0) - Number(r.{}||0)), or label \"{}\" \"Paid (incl. deposit)\" if it holds the deposit too. Keep every other field as it was.",
        owed.key, paid.0, deposit.0, deposit.0, paid.0, paid.0
    ))
}

/// A booking, job or order list with a price and a day but no status (review 166: the plan said
/// Inquiry / Booked / Shot / Delivered, the app had no status, so nothing could be an inquiry).
pub fn no_status_field(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    let text = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    let priced = fields.iter().any(|f| {
        let t = text(f);
        (f.contains("money") || f.contains("number"))
            && (t.contains("price") || t.contains("deposit") || t.contains("total"))
            && !f.contains("compute")
    });
    let dated = fields
        .iter()
        .any(|f| f.contains("\"date\"") || f.contains("'date'"));
    if !priced || !dated {
        return None;
    }
    let has_status = fields.iter().any(|f| {
        let t = text(f);
        (f.contains("select") || f.contains("options"))
            && (t.contains("status")
                || t.contains("stage")
                || f.contains("Booked")
                || f.contains("Scheduled"))
    });
    (!has_status).then(|| {
        "Not saved: this list has prices and days but no Status choice, so an inquiry, a booking and finished work look the same. Add a select field status with the stages from the plan (for example Inquiry, Booked, Done, Cancelled), keep every other field, and save it again.".to_string()
    })
}

/// A Spent total narrowed to some categories (review 171: "Spent this month" summed only
/// Subscriptions/Materials/Software, so $472 of gear and travel showed $0.00), or an Owed total
/// that counts one status only (`where:{status:"Booked"}` left a "Shot" job's $1,800 out).
/// A worked-out field whose formula reads its own value (review 172: "Total paid" was
/// `deposit + paid` under the key "paid"). Every save stores the result and the next save adds
/// it again, so taken in grew $2,000 → $12,000 for one couple. `Some(reason)` to send back.
pub fn compute_reads_itself(source: &str) -> Option<String> {
    for c in calcs(source) {
        let a = &c.arg;
        let k = &c.key;
        let dotted = format!("{a}.{k}");
        let reads = c.body.match_indices(&dotted).any(|(at, _)| {
            let before_ok = at == 0
                || !c.body[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|ch| ch.is_alphanumeric() || ch == '_' || ch == '.');
            let after = c.body[at + dotted.len()..].chars().next();
            before_ok && !after.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
        }) || c.body.contains(&format!("{a}[\"{k}\"]"))
            || c.body.contains(&format!("{a}['{k}']"));
        if reads {
            return Some(format!(
                "Not saved: the worked-out field \"{k}\" adds up its own value ({a}.{k}), so every save would add it again and the total would keep growing. Give the worked-out field its own key (e.g. {{key:\"totalPaid\", label:\"Total paid\", type:\"money\", compute:(r)=>Number(r.deposit||0)+Number(r.balancePaid||0)}}) and keep the typed-in amounts in their own fields."
            ));
        }
    }
    None
}

/// A worked-out "taken in" / "total paid" field that adds the price to the payments (review
/// 173: `takenIn = price + deposit + paid` showed "Taken in $4,800" on a booking with $1,000
/// paid, and $350 for a client who hadn't paid). `Some(reason)` to send back.
pub fn paid_calc_adds_price(source: &str) -> Option<String> {
    for c in calcs(source) {
        let k = c.key.to_lowercase();
        let paid_like = ["taken", "received", "collected", "paid", "income"]
            .iter()
            .any(|w| k.contains(w));
        let owed_like = ["owed", "balance", "due", "left", "remaining", "unpaid"]
            .iter()
            .any(|w| k.contains(w));
        if !paid_like || owed_like {
            continue;
        }
        let price = ["price", "fee", "rate", "package", "quote", "cost"]
            .iter()
            .any(|p| {
                let dotted = format!("{}.{p}", c.arg);
                c.body.match_indices(&dotted).any(|(at, _)| {
                    !c.body[at + dotted.len()..]
                        .chars()
                        .next()
                        .is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
                })
            });
        if price && c.body.contains('+') {
            return Some(format!(
                "Not saved: the worked-out field \"{}\" adds the price to the payments, so a booking shows money taken in before anyone pays. Money taken in is only what was paid: add up the payment fields (e.g. compute:(r)=>Number(r.deposit||0)+Number(r.balancePaid||0)) and leave the price out. Keep every other field and total as it was.",
                c.key
            ));
        }
    }
    None
}

/// A balance due date after the event it's for (review 173: the Nguyens' Jan 9 wedding got a
/// balance due Jan 26, so the 14-day list and the routine never showed it). The reason, or None.
pub fn due_after_event(source: &str, row: &serde_json::Map<String, Value>) -> Option<String> {
    let dates: Vec<String> = field_types(source)
        .into_iter()
        .filter(|(_, t)| t == "date")
        .map(|(k, _)| k)
        .collect();
    let day = |k: &str| {
        row.get(k)
            .and_then(Value::as_str)
            .and_then(|v| chrono::NaiveDate::parse_from_str(v.get(..10)?, "%Y-%m-%d").ok())
    };
    let due = dates.iter().find(|k| k.to_lowercase().contains("due"))?;
    let due_day = day(due)?;
    let event = dates.iter().find(|k| {
        let l = k.to_lowercase();
        !l.contains("due")
            && !l.contains("paid")
            && !l.contains("deposit")
            && !l.contains("book")
            && !l.ends_with("on")
            && [
                "shoot", "event", "wedding", "session", "date", "when", "day",
            ]
            .iter()
            .any(|w| l.contains(w))
    })?;
    let event_day = day(event)?;
    (due_day > event_day).then(|| {
        format!(
            "Not saved: {due} {due_day} is after {event} {event_day}, so the balance would come due after the event and never show as due before it. Work the due date back from {event} using their rule (e.g. 14 days before is {}), and save the entry again. Nothing was changed.",
            event_day - chrono::Duration::days(14)
        )
    })
}

/// Two date fields for the same day (review 175: "Balance Due" and "Balance Due Date"): rows
/// put it in one, the widget reads the other, and the Nguyens' $2,800 never showed as due.
pub fn same_date_twice(source: &str) -> Option<String> {
    let norm = |t: &str| {
        let mut l: String = t
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        for end in ["date", "day", "on"] {
            if l.len() > end.len() + 2 && l.ends_with(end) {
                l.truncate(l.len() - end.len());
                break;
            }
        }
        l
    };
    let dates: Vec<(String, String)> = objects_after(source, "fields")
        .iter()
        .filter(|f| quoted_after(f, "type").as_deref() == Some("date"))
        .filter_map(|f| {
            let k = quoted_after(f, "key")?;
            let l = quoted_after(f, "label").unwrap_or_else(|| k.clone());
            Some((k, l))
        })
        .collect();
    for (i, (k1, l1)) in dates.iter().enumerate() {
        for (k2, l2) in &dates[i + 1..] {
            if norm(k1) == norm(k2) || norm(l1) == norm(l2) {
                return Some(format!(
                    "Not saved: \"{l1}\" ({k1}) and \"{l2}\" ({k2}) are the same date twice, so entries fill one and widgets read the other. Keep one of them ({k2}) and drop the other, and keep every other field and total as it was."
                ));
            }
        }
    }
    None
}

/// A number or a word saved into a date field (review 175: `balanceDue: 350` showed as
/// "Dec 31, 1969"). The reason, or None.
pub fn not_a_date(source: &str, row: &serde_json::Map<String, Value>) -> Option<String> {
    for (k, t) in field_types(source) {
        if t != "date" {
            continue;
        }
        let Some(v) = row.get(&k) else { continue };
        let ok = match v {
            Value::Null => true,
            Value::String(s) => {
                s.trim().is_empty()
                    || s.get(..10)
                        .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                        .is_some()
            }
            _ => false,
        };
        if !ok {
            return Some(format!(
                "Not saved: {k} is a date field, and {v} isn't a date. Write it as YYYY-MM-DD (e.g. 2026-12-26), and put amounts in a money field. Nothing was changed."
            ));
        }
    }
    None
}

pub fn total_filtered_wrongly(source: &str) -> Option<String> {
    for t in objects_after(source, "totals") {
        let label = quoted_after(&t, "label").unwrap_or_default().to_lowercase();
        let Some(at) = t.find("where") else { continue };
        let filter = t[at..].to_lowercase();
        let spent = ["spent", "expense", "cost", "outgo"]
            .iter()
            .any(|w| label.contains(w));
        if spent && filter.contains("categor") {
            return Some(format!(
                "Not saved: the \"{}\" total only counts some categories, so their other spending reads $0. A spent total counts every expense: drop the category filter from its where (keep a date filter such as inThisMonth). Keep every other field as it was.",
                quoted_after(&t, "label").unwrap_or_default()
            ));
        }
        if is_owed_key(&label) && filter.contains("status") {
            return Some(format!(
                "Not saved: the \"{}\" total only counts some statuses, so a finished job that still owes money drops out. Remove the status filter from that total and have the owed field's compute return 0 when status is Inquiry, Quote or Cancelled instead. Keep every other field as it was.",
                quoted_after(&t, "label").unwrap_or_default()
            ));
        }
    }
    None
}

/// An Owed that says $0 for a booked job nobody has paid anything on (review 167:
/// `r.amountPaid !== "" ? r.price - r.deposit - r.amountPaid : 0`, so Sam's $350 owed $0).
pub fn owed_zero_when_unpaid(source: &str) -> Option<String> {
    let owed = calcs(source).into_iter().find(|c| is_owed_key(&c.key))?;
    let fields = money_fields(source);
    // `r.amountPaid !== "" ? … : 0`: in the app a blank payment is "", so it owes 0. Kestrel's
    // own sums read a blank as 0 and can't see that, so the test against "" is refused outright.
    let blank_test = [
        "!== \"\"", "!= \"\"", "=== \"\"", "== \"\"", "!== ''", "!= ''", "=== ''", "== ''",
    ]
    .iter()
    .any(|w| owed.body.contains(w));
    let price = fields.iter().find(|(k, l, c)| {
        let t = format!("{k} {l}").to_lowercase();
        !c && (t.contains("price") || t.contains("total") || t.contains("rate"))
            && !t.contains("paid")
            && !t.contains("deposit")
    })?;
    let mut row = serde_json::Map::new();
    for (k, _, c) in &fields {
        if !c {
            row.insert(k.clone(), Value::String(String::new()));
        }
    }
    row.insert(price.0.clone(), Value::from(1000));
    let one = serde_json::to_string(&vec![Value::Object(row)]).ok()?;
    let filled = fill(source, &one)?;
    let rows: Vec<Value> = serde_json::from_str(&filled).ok()?;
    let n = number(rows.first()?.get(&owed.key)).unwrap_or(0.0);
    (blank_test || (n - 1000.0).abs() > 0.005).then(|| {
        format!(
            "Not saved: with a price of $1,000 and nothing paid yet, \"{}\" must be $1,000.00 (Kestrel worked out {}; a test against a blank \"\" makes it 0 in the app). Count a blank payment as 0, e.g. compute:(r)=>Math.max(0, Number(r.{}||0) - {}), and keep every other field as it was.",
            owed.key,
            money(n),
            price.0,
            fields
                .iter()
                .filter(|(k, l, c)| {
                    let t = format!("{k} {l}").to_lowercase();
                    !c && k != &price.0 && (t.contains("paid") || t.contains("deposit")) && !t.contains("unpaid")
                })
                .map(|(k, _, _)| format!("Number(r.{k}||0)"))
                .collect::<Vec<_>>()
                .join(" - ")
        )
    })
}

pub fn no_paid_field(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    let text = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    let is_method = |t: &str| {
        [
            "method",
            "paid by",
            "paidby",
            "paid via",
            "paidvia",
            "pay by",
            "payment type",
        ]
        .iter()
        .any(|w| t.contains(w))
    };
    let priced = fields.iter().any(|f| {
        let t = text(f);
        ["price", "rate", "fee", "charge", "amount"]
            .iter()
            .any(|w| t.contains(w))
    });
    let method = fields.iter().any(|f| is_method(&text(f)));
    // Someone pays them: a list of what they bought themselves can't be "owed".
    let customer = fields.iter().any(|f| {
        let t = text(f);
        [
            "client", "customer", "student", "patient", "buyer", "guest", "owner",
        ]
        .iter()
        .any(|w| t.contains(w))
    });
    let paid_state = fields.iter().any(|f| {
        let t = text(f);
        let lower = f.to_lowercase();
        lower.contains("unpaid")
            || lower.contains("not paid")
            || lower.contains("not yet")
            || (!is_method(&t)
                && [
                    "paid",
                    "status",
                    "owed",
                    "owing",
                    "balance",
                    "outstanding",
                    "due",
                ]
                .iter()
                .any(|w| t.contains(w)))
    });
    (priced && method && customer && !paid_state).then(|| {
        "Not saved: it keeps how each one was paid but nothing says when one isn't paid yet, so an unpaid row reads as paid and \"who owes me?\" comes out $0. Add {key:\"paid\", label:\"Paid\", type:\"checkbox\"} (or an \"Unpaid\" option in the payment field) and an Owed total over the unpaid rows, and keep every other field and total as it was.".to_string()
    })
}

/// What the owner paid for stock ("What you paid", "Bought for", "Purchase price"): a cost, never
/// money a customer paid (live check: a card seller's profit = sale − what you paid was refused).
fn owner_spent(text: &str) -> bool {
    [
        "you paid",
        "i paid",
        "we paid",
        "paid for",
        "purchase",
        "bought",
        "buy price",
        "buyprice",
        "cost",
    ]
    .iter()
    .any(|w| text.contains(w))
}

pub fn profit_formula_problem(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    for c in calcs(source).iter().filter(|c| is_profit_key(&c.key)) {
        for f in &fields {
            let Some(key) = quoted_after(f, "key") else {
                continue;
            };
            let text =
                format!("{key} {}", quoted_after(f, "label").unwrap_or_default()).to_lowercase();
            let gate = (f.contains("checkbox")
                || f.contains("select")
                || ["paid", "status", "deposit", "picked", "done"]
                    .iter()
                    .any(|w| text.contains(w)))
                && !owner_spent(&text);
            if !gate {
                continue;
            }
            let reads = format!("{}.{key}", c.arg);
            let hit = c.body.match_indices(&reads).any(|(at, _)| {
                !c.body[at + reads.len()..]
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
            });
            if hit {
                return Some(format!(
                    "Not saved: the {} formula reads \"{key}\", so unpaid or not-yet-done rows would show the wrong profit. Make it price minus costs only (e.g. (r) => r.price - r.materials), for every row. Kestrel already leaves quotes blank and works out cancelled ones from what was kept.",
                    c.key
                ));
            }
        }
    }
    None
}

/// A new entry (or one change) that puts the same money in both the deposit field and the
/// amount-paid field, in an app whose balance takes off both: the $40 deposit would count
/// twice (review 79: "Owed $120" for a $200 job with only a $40 deposit).
/// A "Paid" tick on a row where only part of the price came in (review 101: a $100 check on a
/// $168 job saved as paid in full, so the $68 left vanished from Owed). The reason, or None.
pub fn part_paid_ticked(source: &str, row: &serde_json::Map<String, Value>) -> Option<String> {
    let fields = objects_after(source, "fields");
    let text = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    let tick = fields.iter().find(|f| {
        let t = text(f);
        f.contains("checkbox")
            && t.contains("paid")
            && !t.contains("unpaid")
            && !t.contains("deposit")
            && !t.contains("part")
    })?;
    let key = quoted_after(tick, "key")?;
    if row.get(&key) != Some(&Value::Bool(true)) {
        return None;
    }
    let (_, paid) = fee_and_paid_keys(source);
    let got: f64 = paid.iter().filter_map(|k| number(row.get(k))).sum();
    if got <= 0.0 {
        return None;
    }
    let one = serde_json::to_string(&vec![Value::Object(row.clone())]).ok()?;
    let filled = fill(source, &one).unwrap_or(one);
    let full: Value = serde_json::from_str::<Value>(&filled).ok()?.get(0)?.clone();
    let price = fields.iter().find_map(|f| {
        let t = text(f);
        let pricey = ["price", "total", "charge", "amount", "fee"]
            .iter()
            .any(|w| t.contains(w));
        let other = [
            "paid", "deposit", "owed", "balance", "cost", "profit", "tip", "taken", "material",
        ]
        .iter()
        .any(|w| t.contains(w));
        (pricey && !other && (f.contains("money") || f.contains("number")))
            .then(|| number(full.get(quoted_after(f, "key")?.as_str())))
            .flatten()
            .filter(|n| *n > 0.0)
    })?;
    (got + 0.005 < price).then(|| {
        format!(
            "Not saved: \"{}\" is ticked, but only {} of the {} came in. For a part payment leave it unticked and save the amount paid; the rest shows as owed. Nothing was changed.",
            quoted_after(tick, "label").unwrap_or(key),
            money(got),
            money(price)
        )
    })
}

/// Work saved as done on a day that hasn't come yet (review 102: "Ana and Luis did Dr. Kim's
/// Thursday clean on Dec 10", said on Tuesday Dec 8, saved the clean as Done, used up a pack
/// session and booked helper pay for work nobody had done). The reason, or None.
pub fn done_before_its_day(
    source: &str,
    row: &serde_json::Map<String, Value>,
    today: &str,
) -> Option<String> {
    let status = row.values().find_map(|v| {
        v.as_str().filter(|t| {
            matches!(
                t.trim().to_lowercase().as_str(),
                "done"
                    | "completed"
                    | "complete"
                    | "finished"
                    | "cleaned"
                    | "walked"
                    | "package"
                    | "used"
                    | "redeemed"
            )
        })
    })?;
    let day = visit_date_key(source).unwrap_or_else(|| "date".into());
    let date = row.get(&day)?.as_str()?;
    (date.len() >= 10 && &date[..10] > today).then(|| {
        format!(
            "Not saved: {} hasn't come yet (today is {today}), so it can't be \"{status}\" (done, or taken off a package). Keep it Booked; it's marked done, and any package session used, once it has happened. Don't count anything for it yet (no package session, no helper pay). If they meant a day that's already passed, ask which. Nothing was changed.",
            &date[..10]
        )
    })
}

/// A change that raises the amount on an entry already marked paid (review 102: "Luis actually
/// worked 3.5 hours" rewrote his paid $54 row to a paid $63, so it claimed $9 went out that
/// never did). The extra is owed, on its own entry. A change that ticks paid again in the same
/// call says they really paid the new amount. The reason, or None.
pub fn paid_entry_raised(
    source: &str,
    before: &serde_json::Map<String, Value>,
    changes: &serde_json::Map<String, Value>,
) -> Option<String> {
    if !marked_paid(before) || changes.values().any(|v| v == &Value::Bool(true)) {
        return None;
    }
    let fields = objects_after(source, "fields");
    fields
        .iter()
        .filter(|f| f.contains("\"money\"") || f.contains("'money'"))
        .filter_map(|f| {
            let key = quoted_after(f, "key")?;
            let text = format!("{key} {}", quoted_after(f, "label").unwrap_or_default())
                .to_lowercase();
            if ["paid", "deposit", "received", "owed", "balance", "profit", "tip"]
                .iter()
                .any(|w| text.contains(w))
            {
                return None;
            }
            let (old, new) = (number(before.get(&key))?, number(changes.get(&key))?);
            (new > old + 0.005).then_some((old, new))
        })
        .next()
        .map(|(old, new)| {
            format!(
                "Not saved: this entry is already paid ({}), so raising it to {} would say {} went out that didn't. Leave it as it is and add a new unpaid entry for the {} still owed (say why in its notes). If they really paid {}, change it again with the paid tick set in the same change. Nothing was changed.",
                money(old),
                money(new),
                money(new - old),
                money(new - old),
                money(new)
            )
        })
}

pub fn same_money_twice(source: &str, row: &serde_json::Map<String, Value>) -> Option<String> {
    let nums = number_fields(source);
    let fields = objects_after(source, "fields");
    let text = |k: &str| {
        fields
            .iter()
            .find(|f| quoted_after(f, "key").as_deref() == Some(k))
            .map(|f| format!("{k} {}", quoted_after(f, "label").unwrap_or_default()).to_lowercase())
            .unwrap_or_else(|| k.to_lowercase())
    };
    let amount = |k: &str| {
        match row.get(k) {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::String(x)) => x.replace(['$', ','], "").trim().parse::<f64>().ok(),
            _ => None,
        }
        .filter(|n| *n > 0.0)
    };
    let deposit = nums.keys().find(|k| {
        let t = text(k);
        t.contains("deposit") || t.contains("retainer")
    })?;
    let paid = nums.keys().find(|k| {
        let t = text(k);
        k != &deposit
            && (t.contains("paid") || t.contains("received") || t.contains("payment"))
            && !t.contains("unpaid")
            && !t.contains("deposit")
    })?;
    let (d, p) = (amount(deposit)?, amount(paid)?);
    if (d - p).abs() > 0.005 {
        return None;
    }
    Some(format!(
                "Not saved: \"{deposit}\" and \"{paid}\" are both ${d:.2}, so the same money would count twice in what's owed and what came in. If only the deposit came in, leave {paid} empty (it's money paid beyond the deposit). If they really paid ${d:.2} on top of the deposit, save the deposit first, then the payment as a change."
            ))
}

/// A new row sent with its deposit in both the Deposit and the Amount paid fields, in an app
/// whose Owed takes off both: the deposit came off twice (review 129: an $1,800 job with a
/// $540 deposit showed "$720 owed", not $1,260). The amount paid is the deposit: it's cleared.
pub fn deposit_paid_twice(source: &str, obj: &mut serde_json::Map<String, Value>) -> bool {
    let nums = number_fields(source);
    let fields = objects_after(source, "fields");
    let text = |k: &str| {
        fields
            .iter()
            .find(|f| quoted_after(f, "key").as_deref() == Some(k))
            .map(|f| format!("{k} {}", quoted_after(f, "label").unwrap_or_default()).to_lowercase())
            .unwrap_or_else(|| k.to_lowercase())
    };
    let num = |k: &str| {
        obj.get(k).and_then(|v| {
            v.as_f64().or_else(|| {
                v.as_str()
                    .and_then(|t| t.replace(['$', ','], "").trim().parse().ok())
            })
        })
    };
    let deps: Vec<&String> = nums
        .keys()
        .filter(|k| {
            let t = text(k);
            t.contains("deposit") || t.contains("retainer")
        })
        .collect();
    let paids: Vec<&String> = nums
        .keys()
        .filter(|k| {
            let t = text(k);
            (t.contains("paid") || t.contains("received") || t.contains("collected"))
                && !t.contains("deposit")
                && !t.contains("retainer")
                && !t.contains("balance")
                && !t.contains("after")
        })
        .collect();
    for c in calcs(source).iter().filter(|c| is_owed_key(&c.key)) {
        let reads = |k: &str| c.body.contains(&format!("{}.{k}", c.arg));
        for d in &deps {
            for p in &paids {
                if !reads(d) || !reads(p) {
                    continue;
                }
                if let (Some(dv), Some(pv)) = (num(d), num(p)) {
                    if dv > 0.0 && (dv - pv).abs() < 0.005 {
                        obj.insert((*p).clone(), Value::from(0));
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn balance_formula_problem(source: &str) -> Option<String> {
    let nums = number_fields(source);
    let fields = objects_after(source, "fields");
    let text = |k: &str| {
        fields
            .iter()
            .find(|f| quoted_after(f, "key").as_deref() == Some(k))
            .map(|f| format!("{k} {}", quoted_after(f, "label").unwrap_or_default()).to_lowercase())
            .unwrap_or_else(|| k.to_lowercase())
    };
    let mut row = serde_json::Map::new();
    let mut price_key = None;
    for k in nums.keys() {
        let t = text(k);
        let v = if t.contains("deposit") || t.contains("retainer") {
            300.0
        } else if t.contains("paid") || t.contains("received") || t.contains("payment") {
            500.0
        } else if is_owed_key(k)
            || t.contains("profit")
            || t.contains("cost")
            || t.contains("hour")
            || t.contains("paint")
            || t.contains("labour")
            || t.contains("labor")
            || t.contains("material")
        {
            0.0
        } else if [
            "price", "total", "quote", "amount", "fee", "contract", "job", "rate", "charge",
        ]
        .iter()
        .any(|w| t.contains(w))
            && price_key.is_none()
        {
            price_key = Some(k.clone());
            1000.0
        } else {
            0.0
        };
        row.insert(k.clone(), Value::from(v));
    }
    let price = price_key?;
    let deposit_keys: Vec<&String> = nums
        .keys()
        .filter(|k| {
            let t = text(k);
            t.contains("deposit") || t.contains("retainer")
        })
        .collect();
    // Only a formula that reads the price and a payment is judged.
    for c in calcs(source).iter().filter(|c| is_owed_key(&c.key)) {
        if !c.body.contains(price.as_str()) {
            continue;
        }
        // A deposit the balance never takes off (review 154: a $3,800 wedding with $1,000 down
        // showed $3,800 owed, and a couple who paid in full still owed their $600 deposit).
        // A plain "Paid" may already include the deposit; a "Balance paid" or "Final payment"
        // never does.
        let paid_read: Vec<String> = nums
            .keys()
            .filter(|k| c.body.contains(k.as_str()) && **k != price && !is_owed_key(k))
            .map(|k| text(k))
            .filter(|t| t.contains("paid") || t.contains("payment") || t.contains("received"))
            .collect();
        let only_the_rest = paid_read.is_empty()
            || paid_read.iter().any(|t| {
                ["balance", "final", "rest", "remain"]
                    .iter()
                    .any(|w| t.contains(w))
            });
        if let Some(dep) = deposit_keys.first().filter(|_| only_the_rest) {
            if !deposit_keys.iter().any(|d| c.body.contains(d.as_str())) {
                return Some(format!(
                    "Not saved: the \"{}\" formula never takes off the deposit, so a $1,000 job with $300 down still shows the deposit as owed. Owed is the price minus the deposit minus anything else paid, never below 0, e.g. Math.max(0, (r.{price} || 0) - (r.{dep} || 0) - (r.paid || 0)) with the app's real keys; keep every other field and total as it was.",
                    c.key
                ));
            }
        }
        let Some(n) = value_of(c, &row, &nums).and_then(|v| v.as_f64()) else {
            continue;
        };
        if !(-0.005..=1000.005).contains(&n) {
            return Some(format!(
                "Not saved: the \"{}\" formula gives {n} for a $1,000 job with a $300 deposit and $500 paid — a balance is never more than the price or below zero. Use price minus everything paid, never below 0, e.g. Math.max(0, r.{price} - (r.deposit || 0) - (r.paid || 0)) with the app's real keys, and keep every other field and total as it was.",
                c.key
            ));
        }
    }
    // A booked job with nothing paid owes its whole price (review 85: Zoe's booked lesson
    // showed no Owed at all, so the Owed total and the Upcoming widget disagreed).
    let mut unpaid = serde_json::Map::new();
    for k in nums.keys() {
        unpaid.insert(k.clone(), Value::from(0.0));
    }
    unpaid.insert(price.clone(), Value::from(1000.0));
    let statuses: Vec<(String, String)> = select_options(source)
        .into_iter()
        .flat_map(|(k, opts)| opts.into_iter().map(move |o| (k.clone(), o)))
        .filter(|(_, o)| {
            let o = o.to_lowercase();
            // Work that's happened still owes what wasn't paid (review 154: "Shot" and
            // "Delivered" zeroed what a couple still owed).
            [
                "book", "confirm", "schedul", "upcoming", "shot", "deliver", "complet", "finish",
            ]
            .iter()
            .any(|w| o.contains(w))
        })
        .collect();
    let mut cases: Vec<serde_json::Map<String, Value>> = vec![unpaid.clone()];
    for (k, o) in statuses {
        let mut r = unpaid.clone();
        r.insert(k, Value::from(o));
        cases.push(r);
    }
    for c in calcs(source).iter().filter(|c| is_owed_key(&c.key)) {
        if !c.body.contains(price.as_str()) {
            continue;
        }
        for r in &cases {
            let v = value_of(c, r, &nums);
            let blank = match &v {
                Some(Value::String(t)) => t.trim().is_empty(),
                Some(Value::Null) => true,
                Some(n) => n.as_f64() == Some(0.0),
                None => false,
            };
            if blank {
                return Some(format!(
                    "Not saved: the \"{}\" formula leaves a booked $1,000 job with nothing paid blank, so it drops out of what's owed. Owed is the price minus everything paid for every row that isn't cancelled, e.g. Math.max(0, r.{price} - (r.deposit || 0) - (r.paid || 0)) with the app's real keys; keep every other field and total as it was.",
                    c.key
                ));
            }
        }
    }
    None
}

/// The totals an app shows at its top (`totals={[{label:"Owed", sum:"balance", where:{…}}]}`),
/// worked out from its rows the way the app does — so a widget or an agent quoting "Owed"
/// shows the app's own number. `(label, shown value)`.
/// A date an order is collected or delivered on, not a visit's day.
fn is_order_date(text: &str) -> bool {
    [
        "pickup",
        "pick up",
        "pick-up",
        "collection",
        "deliver",
        "order",
        "ready",
    ]
    .iter()
    .any(|w| text.contains(w))
}

/// The day a visit billed when it happens (a lesson, a groom, a session) is booked for: None
/// for a list ordered by a due date, an order collected on a day, or work taken with a deposit,
/// whose balance is owed as soon as it's booked.
fn visit_date_key(source: &str) -> Option<String> {
    let fields = objects_after(source, "fields");
    let is_date = |f: &String| f.contains("\"date\"") || f.contains("'date'");
    let text_of = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    if fields.iter().any(|f| {
        let t = text_of(f);
        is_date(f)
            && ["due", "deadline", "ship", "until", "expires"]
                .iter()
                .any(|w| t.contains(w))
    }) {
        return None;
    }
    let booking = [
        "shoot", "event", "wedding", "appoint", "session", "start", "book", "visit", "class",
        "date of",
    ];
    let stamp = [
        "paid",
        "sent",
        "done",
        "completed",
        "delivered",
        "signed",
        "shipped",
        "returned",
    ];
    let f = fields
        .iter()
        .filter(|f| is_date(f))
        .find(|f| booking.iter().any(|w| text_of(f).contains(w)))
        .or_else(|| {
            fields
                .iter()
                .filter(|f| is_date(f))
                .find(|f| !stamp.iter().any(|w| text_of(f).contains(w)))
        })?;
    if is_order_date(&text_of(f)) {
        return None;
    }
    quoted_after(f, "key")
}

/// A "Billed" tick or "Invoiced on" date: work billed at the end of the month owes nothing
/// until it's on an invoice (review 100: December mows read "Owed $315" before any bill went out).
pub fn billed_key(source: &str) -> Option<String> {
    objects_after(source, "fields").iter().find_map(|f| {
        let key = quoted_after(f, "key")?;
        let text = format!("{key} {}", quoted_after(f, "label").unwrap_or_default()).to_lowercase();
        let kind = ["checkbox", "date"]
            .iter()
            .any(|t| f.contains(&format!("\"{t}\"")) || f.contains(&format!("'{t}'")));
        let billed = [
            "billed",
            "invoiced",
            "invoice sent",
            "invoicesent",
            "sent invoice",
            "bill sent",
            "billsent",
        ]
        .iter()
        .any(|w| text.contains(w))
            && !["unbilled", "not billed", "notbilled"]
                .iter()
                .any(|w| text.contains(w));
        (kind && billed && !f.contains("compute")).then_some(key)
    })
}

/// A row not on a bill yet: its billed tick is off or its billed date empty.
fn unbilled(row: &serde_json::Map<String, Value>, key: &str) -> bool {
    match row.get(key) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => true,
        Some(Value::String(t)) => matches!(t.trim().to_lowercase().as_str(), "" | "no" | "false"),
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        _ => false,
    }
}

/// Money paid on the spot (not a deposit): a walk-up customer who paid part in cash isn't
/// waiting for a month-end bill, so the rest is owed now (review 106: Owed read $0.00).
fn part_paid(row: &serde_json::Map<String, Value>, paid: &[String]) -> bool {
    paid.iter()
        .filter(|k| !k.to_lowercase().contains("deposit"))
        .any(|k| number(row.get(k)).is_some_and(|n| n > 0.0))
}

/// Rows booked for a later day that nothing has been paid on yet keep their worked-out owed and
/// profit blank, as the app shows them: a widget summing the stored "balanceOwed" counted Ben's
/// Thursday session as owed while the app said $0 (review 97). `today` is "YYYY-MM-DD".
pub fn blank_future_visits(source: &str, value: &str, today: &str) -> Option<String> {
    let calcs = calcs(source);
    let keys: Vec<&String> = calcs
        .iter()
        .map(|c| &c.key)
        .filter(|k| is_owed_key(k) || is_profit_key(k))
        .collect();
    if keys.is_empty() {
        return None;
    }
    let day = visit_date_key(source);
    let billed = billed_key(source);
    if day.is_none() && billed.is_none() {
        return None;
    }
    let day = day.unwrap_or_default();
    let Ok(Value::Array(mut rows)) = serde_json::from_str::<Value>(value) else {
        return None;
    };
    let (_, paid) = fee_and_paid_keys(source);
    // A deposit doesn't make the balance owed before the work (review 98); a payment does
    // mean the row is settled its own way, so it's left as it is.
    let deposit_app = source.to_lowercase().contains("deposit");
    let paid: Vec<String> = paid
        .into_iter()
        .filter(|k| !k.to_lowercase().contains("deposit"))
        .collect();
    let mut changed = false;
    for row in rows.iter_mut() {
        let Some(obj) = row.as_object_mut() else {
            continue;
        };
        let date = if day.is_empty() {
            ""
        } else {
            obj.get(&day).and_then(Value::as_str).unwrap_or("")
        };
        let later = date.len() >= 10 && &date[..10] > today;
        let finished = obj.values().any(|v| {
            v.as_str().is_some_and(|t| {
                matches!(
                    t.trim().to_lowercase().as_str(),
                    "done" | "completed" | "complete" | "finished" | "paid"
                )
            })
        });
        // Accepted, deposit in, no day set yet (Tom Akers' trim): nothing owed until it's done.
        let undated = deposit_app && !day.is_empty() && date.len() < 10 && !finished;
        let paid_in: f64 = paid.iter().filter_map(|k| number(obj.get(k))).sum();
        // Not billed yet: owed once it's on an invoice; it can still have made a profit.
        let to_bill = !later
            && !undated
            && !marked_paid(obj)
            && billed.as_deref().is_some_and(|k| unbilled(obj, k));
        if to_bill && paid_in <= 0.0 {
            for k in keys.iter().filter(|k| is_owed_key(k)) {
                if obj.get(*k) != Some(&Value::from("")) {
                    obj.insert((*k).clone(), Value::from(""));
                    changed = true;
                }
            }
            continue;
        }
        if !(later || undated) || paid_in > 0.0 || finished {
            continue;
        }
        for k in &keys {
            if obj.get(*k) != Some(&Value::from("")) {
                obj.insert((*k).clone(), Value::from(""));
                changed = true;
            }
        }
    }
    changed.then(|| serde_json::to_string(&rows).ok()).flatten()
}

pub fn totals(source: &str, rows_json: &str, today: chrono::NaiveDate) -> Vec<(String, String)> {
    let defs = objects_after(source, "totals");
    if defs.is_empty() {
        return Vec::new();
    }
    // Worked-out fields filled in first, as the app shows them (review 107: "Sessions left 0"
    // saved while the app showed 2).
    let filled = fill(source, rows_json);
    let Ok(Value::Array(rows)) =
        serde_json::from_str::<Value>(filled.as_deref().unwrap_or(rows_json))
    else {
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
    // The date a row is booked for (lesson, appointment), when the list isn't ordered by a
    // due date: "Owed" counts only visits that already happened, as the app itself does.
    let is_date = |f: &String| f.contains("\"date\"") || f.contains("'date'");
    let text_of = |f: &String| {
        format!(
            "{} {}",
            quoted_after(f, "key").unwrap_or_default(),
            quoted_after(f, "label").unwrap_or_default()
        )
        .to_lowercase()
    };
    let booked_key = if due_key.is_some() {
        None
    } else {
        let booking = [
            "shoot", "event", "wedding", "appoint", "session", "start", "book", "visit", "class",
            "date of",
        ];
        let stamp = [
            "paid",
            "sent",
            "done",
            "completed",
            "delivered",
            "signed",
            "shipped",
            "returned",
        ];
        fields
            .iter()
            .filter(|f| is_date(f))
            .find(|f| booking.iter().any(|w| text_of(f).contains(w)))
            .or_else(|| {
                fields
                    .iter()
                    .filter(|f| is_date(f))
                    .find(|f| !stamp.iter().any(|w| text_of(f).contains(w)))
            })
            .and_then(|f| quoted_after(f, "key"))
    };
    // A balance after a deposit is owed now, whatever the pickup date.
    let deposits = fields.iter().any(|f| text_of(f).contains("deposit"));
    // An order (a cake picked up Saturday) owes its balance once it's booked; only a visit
    // billed when it happens (a groom, a mow, a lesson) waits for its day (review 81).
    let ordered = booked_key.as_ref().is_some_and(|k| {
        fields
            .iter()
            .find(|f| quoted_after(f, "key").as_deref() == Some(k.as_str()))
            .is_some_and(|f| is_order_date(&text_of(f)))
    });
    let money_keys: Vec<String> = fields
        .iter()
        .filter(|f| f.contains("money"))
        .filter_map(|f| quoted_after(f, "key"))
        .collect();
    let today = today.format("%Y-%m-%d").to_string();
    let (fees, paid) = fee_and_paid_keys(source);
    let selects: Vec<String> = select_options(source).into_iter().map(|(k, _)| k).collect();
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
    let billed = billed_key(source);
    let mut out = Vec::new();
    for d in defs {
        let Some(label) = quoted_after(&d, "label") else {
            continue;
        };
        let wh = where_pairs(&d);
        // "To bill": done work not on an invoice yet, less anything already paid on it.
        let to_bill_total = {
            let l = label.to_lowercase();
            [
                "to bill",
                "unbilled",
                "not billed",
                "to invoice",
                "not invoiced",
                "uninvoiced",
            ]
            .iter()
            .any(|w| l.contains(w))
        };
        if let (true, Some(bk)) = (to_bill_total, billed.as_deref()) {
            let s: f64 = rows
                .iter()
                .filter(|r| unbilled(r, bk) && !marked_paid(r) && !called_off(r))
                .filter(|r| {
                    let d = r
                        .get(booked_key.as_deref().unwrap_or(""))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    d.len() < 10 || d[..10] <= *today
                })
                .map(|r| {
                    let price = price_of(source, r).unwrap_or(0.0);
                    let part: f64 = paid.iter().filter_map(|k| number(r.get(k))).sum();
                    (price - part).max(0.0)
                })
                .sum();
            out.push((label, money(s)));
            continue;
        }
        let late_only = {
            let l = label.to_lowercase();
            l.contains("late") || l.contains("overdue") || l.contains("past due")
        };
        if late_only && due_key.is_none() {
            continue;
        }
        // A sum of an owed field ("Balance") waits for the visit too: its rows show "—" until
        // then, so the total agrees with them.
        let owed_only = ({
            let l = label.to_lowercase();
            ["owed", "owing", "unpaid", "outstanding", "to collect"]
                .iter()
                .any(|w| l.contains(w))
        } || quoted_after(&d, "sum").as_deref().is_some_and(is_owed_key))
            && booked_key.is_some();
        // Profit is for work done: a booking next week hasn't earned anything yet (review 79:
        // "Profit $1,075" counted three future jobs with nothing collected).
        let done_only = (label.to_lowercase().contains("profit")
            || quoted_after(&d, "sum")
                .as_deref()
                .is_some_and(is_profit_key))
            && booked_key.is_some();
        // A cancelled booking isn't counted unless this total asks for cancelled ones.
        // Quotes, lost leads and no-shows aren't jobs or money either.
        let wants_cancelled = {
            let l = d.to_lowercase();
            [
                "cancel",
                "quote",
                "estimate",
                "declin",
                "lost",
                "no-show",
                "no show",
                "not booked",
            ]
            .iter()
            .any(|w| l.contains(w))
        };
        let cancelled = |r: &&serde_json::Map<String, Value>| {
            r.values().any(|v| {
                v.as_str().is_some_and(|t| {
                    matches!(
                        t.trim().to_lowercase().as_str(),
                        "cancelled"
                            | "canceled"
                            | "quote"
                            | "quoted"
                            | "quote sent"
                            | "estimate"
                            | "not booked"
                            | "inquiry"
                            | "enquiry"
                            | "declined"
                            | "lost"
                            | "no-show"
                            | "no show"
                    )
                })
            })
        };
        // Nothing left owing is never late.
        let owes_nothing = |r: &&serde_json::Map<String, Value>| {
            r.iter().any(|(k, v)| {
                (is_owed_key(k) && number(Some(v)).is_some_and(|n| n <= 0.0))
                    || v.as_str().is_some_and(|t| {
                        matches!(
                            t.trim().to_lowercase().as_str(),
                            "paid" | "paid in full" | "fully paid"
                        )
                    })
            })
        };
        // "Owed" counts a no-show's fee too, even when the total only asks for done visits.
        let sum_key = quoted_after(&d, "sum");
        let owed_total = {
            let l = label.to_lowercase();
            ["owed", "owing", "unpaid", "outstanding", "to collect"]
                .iter()
                .any(|w| l.contains(w))
                || sum_key.as_deref().is_some_and(is_owed_key)
        };
        let fee_row = |r: &&serde_json::Map<String, Value>| {
            owed_total && !late_only && fee_owed(r, &fees, &paid).is_some_and(|f| f > 0.0)
        };
        // Money that came in ("Received", "Collected"): a row ticked paid brings its price (a
        // called-off one, its fee), any other row what was paid toward it so far — a $100 part
        // payment on a $140 clean is money in, whatever the tick says.
        let money_in = {
            let l = label.to_lowercase();
            // A bare "Paid" total beside a deposit field reads as money in too (review 83:
            // "Paid $145" left $70 of deposits out, so app, chat and widget disagreed).
            let bare_paid = [
                "paid",
                "total paid",
                "amount paid",
                "paid so far",
                "paid to date",
            ]
            .contains(&l.trim());
            ["received", "collected", "taken in", "takings", "cash in"]
                .iter()
                .any(|w| l.contains(w))
                || (bare_paid && paid.len() > 1)
        };
        if let Some(f) = sum_key
            .as_ref()
            // Summing "Amount paid" alone leaves the deposits out: money in is both (review 81:
            // "Taken in $440" beside $90 of deposits).
            .filter(|f| money_in && !paid.is_empty() && (!paid.contains(f) || paid.len() > 1))
        {
            let other_where: Vec<_> = wh
                .iter()
                .filter(|(k, v)| {
                    !k.to_lowercase().contains("paid")
                        && !v.as_str().is_some_and(|t| t.eq_ignore_ascii_case("paid"))
                        && v.as_bool().is_none()
                })
                .collect();
            let s: f64 = rows
                .iter()
                .filter(|r| other_where.iter().all(|(k, v)| same_value(r.get(k), v)))
                .map(|r| {
                    let part: f64 = paid.iter().filter_map(|k| number(r.get(k))).sum();
                    if !marked_paid(r) {
                        part
                    } else if !fees.is_empty() && called_off(r) {
                        fees.iter().filter_map(|k| number(r.get(k))).sum::<f64>()
                    } else {
                        number(r.get(f)).unwrap_or(0.0).max(part)
                    }
                })
                .sum();
            out.push((label, money(s)));
            continue;
        }
        // "Deposits received" sums money that really came in: a cancelled order's kept deposit
        // is in it (review 75), a quote or an inquiry has none.
        let kept_in = money_in && sum_key.as_ref().is_some_and(|f| paid.contains(f));
        let tick_in = (money_in || {
            let l = label.to_lowercase();
            ["revenue", "income", "earned"]
                .iter()
                .any(|w| l.contains(w))
        }) && paid.is_empty()
            && !wh.iter().any(|(k, _)| k.to_lowercase().contains("paid"))
            && rows.iter().any(|r| {
                r.iter().any(|(k, v)| {
                    let k = k.to_lowercase();
                    v.is_boolean() && k.contains("paid") && !k.contains("unpaid")
                })
            });
        let picked: Vec<_> = rows
            .iter()
            .filter(|r| wants_cancelled || fee_row(r) || !cancelled(r) || kept_in && called_off(r))
            // Billed at month end: owed once it's on an invoice (review 100).
            .filter(|r| {
                !owed_total
                    || fee_row(r)
                    || billed
                        .as_deref()
                        .is_none_or(|k| !unbilled(r, k) || marked_paid(r) || part_paid(r, &paid))
            })
            .filter(|r| !late_only || !owes_nothing(r))
            // "Taken in" on an app with only a paid tick: the paid rows (review 151: "Taken in
            // this week $300" added Tom's unpaid $170 to the $145 that came in).
            .filter(|r| !tick_in || marked_paid(r))
            .filter(|r| {
                wh.iter()
                    .all(|(k, v)| same_value(r.get(k), v) || (fee_row(r) && selects.contains(k)))
            })
            .filter(|r| {
                !late_only || {
                    let d = r
                        .get(due_key.as_deref().unwrap_or(""))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    d.len() >= 10 && d[..10] < *today && !finished(r)
                }
            })
            .filter(|r| {
                // A late cancellation or a no-show fee is owed now, whatever the visit's date.
                let fee = r.values().any(|v| {
                    v.as_str().is_some_and(|t| {
                        let t = t.to_lowercase();
                        t.contains("cancel")
                            || t.contains("no-show")
                            || t.contains("no show")
                            || t.split(|c: char| !c.is_alphanumeric()).any(|w| w == "fee")
                    })
                });
                // A booking with a deposit paid owes its balance now (a cake picked up next
                // week); one with none waits for the visit (a groom on Friday, review 78).
                let deposit_paid = deposits
                    && r.iter().any(|(k, v)| {
                        k.to_lowercase().contains("deposit")
                            && number(Some(v)).is_some_and(|n| n > 0.0)
                    });
                let not_yet = done_only && {
                    let d = r
                        .get(booked_key.as_deref().unwrap_or(""))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    d.len() >= 10 && d[..10] > *today
                };
                let d = r
                    .get(booked_key.as_deref().unwrap_or(""))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                // Work done on a day and paid on completion (a painter's job with a 30% deposit):
                // the balance is owed once the job's day has come or it's marked done, never
                // the day the deposit lands (review 98: "Owed $5,005" for $1,680 really owed).
                let visit_app = booked_key.is_some() && !ordered;
                if deposit_paid && visit_app {
                    return !not_yet
                        && (!owed_only
                            || fee
                            || (d.len() >= 10 && d[..10] <= *today)
                            || finished(r));
                }
                !not_yet
                    && (!owed_only
                        || fee
                        || deposit_paid
                        || ordered
                        || d.len() < 10
                        || d[..10] <= *today)
            })
            .collect();
        let shown = match sum_key {
            Some(f) => {
                let s: f64 = picked
                    .iter()
                    .filter_map(|r| match fee_owed(r, &fees, &paid) {
                        Some(owed) if is_owed_key(&f) => Some(owed),
                        _ => number(r.get(&f)),
                    })
                    .sum();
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

/// What each person owes across an app's rows (by its first plain field: the student,
/// client or customer), read from the rows' owed field. Empty when the app has no owed field.
pub fn owed_by_name(source: &str, rows_json: &str) -> std::collections::BTreeMap<String, f64> {
    let mut out = std::collections::BTreeMap::new();
    if owner_pays(source) {
        return out;
    }
    let fields = objects_after(source, "fields");
    let name_key = fields.iter().find_map(|f| {
        let typed = [
            "\"money\"",
            "\"number\"",
            "\"date\"",
            "\"select\"",
            "\"checkbox\"",
            "compute",
        ]
        .iter()
        .any(|w| f.contains(w));
        (!typed).then(|| quoted_after(f, "key")).flatten()
    });
    let owed_key = fields
        .iter()
        .filter_map(|f| {
            quoted_after(f, "key").map(|k| (k, quoted_after(f, "label").unwrap_or_default()))
        })
        .find(|(k, l)| (is_owed_key(k) || is_owed_key(l)) && !owed_by_owner(l))
        .map(|(k, _)| k);
    let (Some(name_key), Some(owed_key)) = (name_key, owed_key) else {
        return out;
    };
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(rows_json) else {
        return out;
    };
    for r in rows.iter().filter_map(Value::as_object) {
        let Some(name) = r.get(&name_key).and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        *out.entry(name.to_string()).or_insert(0.0) += number(r.get(&owed_key)).unwrap_or(0.0);
    }
    out
}

/// A total of what the owner owes someone else ("Owe Tia", "Wages owed to crew"): a
/// "collect" reminder never quotes it.
pub fn owed_by_owner(label: &str) -> bool {
    let l = label.trim().to_lowercase();
    l.starts_with("owe ")
        || l.starts_with("we owe")
        || l.starts_with("i owe")
        || ["owed to", "wage", "payroll", "pay ", "to pay"]
            .iter()
            .any(|w| l.contains(w))
}

/// "$45" or "$1,240.50": how money reads in a task.
pub fn money_short(v: f64) -> String {
    let m = money(v);
    m.strip_suffix(".00").map(str::to_string).unwrap_or(m)
}

/// A worked-out field that means money still owed (balance, owed, outstanding, remaining).
pub fn is_owed_key(key: &str) -> bool {
    let k = key.to_lowercase();
    // "balancePaid" is money that came in, not money owed.
    if k.contains("paid") && !k.contains("unpaid") {
        return false;
    }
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
    // A part payment written down ("paid $40 of $140") outweighs a Paid tick: the amount
    // says what's left.
    let amount_paid = row.iter().any(|(k, v)| {
        let k = k.to_lowercase();
        k.contains("paid")
            && !k.contains("unpaid")
            && !k.contains("date")
            && v.as_f64().is_some_and(|n| n > 0.0)
    });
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
                | "inquiry"
                | "enquiry"
                | "package"
                | "prepaid"
                | "package session"
                | "comp"
                | "free"
        ),
        Value::Bool(true) => {
            let k = k.to_lowercase();
            (!amount_paid && k.contains("paid") && !k.contains("deposit") && !k.contains("part"))
                // Drawn from a prepaid pack: the pack's price is the money (review 107:
                // Coco's pack groom read "Owed $85").
                || ["package", "prepaid", "bundle", "frompack", "from_pack", "packsession"]
                    .iter()
                    .any(|w| k.contains(w))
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
    fn money_in_is_never_profit_added_up() {
        let bad =
            "const takenIn = money(rows.reduce((sum, r) => sum + (Number(r.profit) || 0), 0));";
        assert!(money_in_adds_profit(bad).unwrap().contains("takenIn"));
        let tracker = "<Tracker fields={[{key:'price',label:'Price',type:'money'},{key:'profit',label:'Profit',type:'money'}]} totals={[{label:'Taken in',sum:'profit'}]} />";
        assert!(money_in_adds_profit(tracker).is_some());
        for fine in [
            "const takenIn = money(rows.reduce((s, r) => s + (Number(r.soldPrice) || 0), 0));\nconst profit = rows.reduce((s, r) => s + r.profit, 0);",
            "<Tracker fields={[{key:'profit',label:'Profit',type:'money'}]} totals={[{label:'Profit',sum:'profit'}]} />",
            "const profitThisWeek = sum(rows, 'profit');",
        ] {
            assert!(money_in_adds_profit(fine).is_none(), "{fine}");
        }
    }

    #[test]
    fn a_total_never_adds_up_a_tick_box() {
        let bad = "<Tracker fields={[{key:'name',label:'Name'},{key:'packPrice',label:'Pack price',type:'money'},{key:'packPaid',label:'Pack paid',type:'checkbox'}]} totals={[{label:'Pack price',sum:'packPrice'},{label:'Pack paid',sum:'packPaid'}]} />";
        let why = sums_a_tick_box(bad).unwrap();
        assert!(
            why.contains("sum:\"packPrice\", where:{ packPaid: true }"),
            "{why}"
        );
        let good = bad.replace("sum:'packPaid'", "sum:'packPrice',where:{packPaid:true}");
        assert!(sums_a_tick_box(&good).is_none());
    }

    #[test]
    fn an_invoiced_tick_holds_owed_with_deposits_and_due_dates() {
        // Review 101: a deposit field and a "Balance due" date skipped the check, so Lisa Park's
        // job (not invoiced) and Raj's booking kept their balances in the Owed list.
        let src = r#"<Tracker storageKey="jobs" fields={[{key:"client",label:"Client",type:"text"},{key:"date",label:"Job date",type:"date"},{key:"price",label:"Total price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Amount paid",type:"money"},{key:"balanceDueDate",label:"Balance due",type:"date"},{key:"invoiced",label:"Invoiced",type:"checkbox"},{key:"balanceOwed",label:"Balance owed",type:"money",compute:(r)=>Math.max(0,r.price-(r.deposit||0)-(r.paid||0))},{key:"status",label:"Status",type:"select",options:["Booked","Done"]}]} totals={[{label:"Owed",sum:"balanceOwed"}]} />"#;
        let rows = r#"[{"client":"Lisa Park","date":"2026-12-07","price":186.5,"invoiced":false,"status":"Done","balanceOwed":186.5},{"client":"Raj Patel","date":"2026-12-10","price":195,"invoiced":false,"status":"Booked","balanceOwed":195},{"client":"Mrs. Chen","date":"2026-12-01","price":532,"invoiced":true,"balanceDueDate":"2026-12-16","status":"Done","balanceOwed":532}]"#;
        let out: Value =
            serde_json::from_str(&blank_future_visits(src, rows, "2026-12-08").unwrap()).unwrap();
        assert_eq!(out[0]["balanceOwed"], "");
        assert_eq!(out[1]["balanceOwed"], "");
        assert_eq!(out[2]["balanceOwed"], 532);
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$532.00");
    }

    #[test]
    fn a_price_total_isnt_owed_or_taken_in() {
        let bread = r#"<Tracker storageKey="subs" fields={[{key:"name",label:"Customer",type:"text"},{key:"price",label:"Monthly price",type:"money"},{key:"paid",label:"Paid this month",type:"checkbox"}]} totals={[{label:"Owed",sum:"price"},{label:"Taken in",sum:"price"}]} />"#;
        assert!(price_counted_as_owed_or_paid(bread)
            .unwrap()
            .contains("Owed"));
        let fixed = bread.replace(
            r#"totals={[{label:"Owed",sum:"price"},{label:"Taken in",sum:"price"}]}"#,
            r#"totals={[{label:"Owed",sum:"price",where:{paid:false}},{label:"Taken in",sum:"price",where:{paid:true}},{label:"Monthly total",sum:"price"}]}"#,
        );
        assert!(price_counted_as_owed_or_paid(&fixed).is_none());
        let sales = r#"<Tracker storageKey="sales" fields={[{key:"card",label:"Card"},{key:"price",label:"Sale price",type:"money"},{key:"date",label:"Sold on",type:"date"}]} totals={[{label:"Taken in",sum:"price"}]} />"#;
        assert!(price_counted_as_owed_or_paid(sales).is_none());
    }

    #[test]
    fn last_months_deposit_isnt_this_months_money() {
        let src = r#"<Tracker storageKey="cakes" fields={[{key:"client",label:"Client",type:"text"},{key:"due",label:"Pickup date",type:"date"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Amount paid",type:"money"},{key:"paidOn",label:"Paid on",type:"date"}]} />"#;
        let rows = r#"[{"client":"Nguyen","due":"2026-12-19","price":450,"deposit":150,"paid":0,"paidOn":"2026-11-20"},{"client":"Garcia","due":"2026-12-05","price":85,"deposit":0,"paid":85,"paidOn":"2026-12-05"}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        let s = period_sums(src, rows, today).unwrap();
        let money_in = s.lines().find(|l| l.starts_with("money in")).unwrap();
        assert!(money_in.ends_with("$85.00"), "{s}");
        assert!(!s.contains("Deposit $150.00"), "{s}");
    }

    #[test]
    fn a_clean_on_thursday_isnt_done_on_tuesday() {
        let src = r#"<Tracker storageKey="cleans" fields={[{key:"client",label:"Client",type:"text"},{key:"date",label:"Date",type:"date"},{key:"status",label:"Status",type:"select",options:["Booked","Done","Package"]},{key:"price",label:"Price",type:"money"}]} />"#;
        let row = |date: &str, status: &str| {
            serde_json::from_str::<serde_json::Map<String, Value>>(&format!(
                r#"{{"client":"Dr. Kim","date":"{date}","status":"{status}"}}"#
            ))
            .unwrap()
        };
        assert!(
            done_before_its_day(src, &row("2026-12-10", "Done"), "2026-12-08")
                .unwrap()
                .contains("2026-12-10")
        );
        assert!(done_before_its_day(src, &row("2026-12-10", "Booked"), "2026-12-08").is_none());
        // Taken off a prepaid pack before it happens (review 104: "walked Rocky tomorrow").
        assert!(done_before_its_day(src, &row("2026-12-09", "Package"), "2026-12-08").is_some());
        assert!(done_before_its_day(src, &row("2026-12-03", "Done"), "2026-12-08").is_none());
        assert!(done_before_its_day(src, &row("2026-12-08", "Done"), "2026-12-08").is_none());
    }

    #[test]
    fn more_hours_on_a_paid_week_is_owed_not_paid() {
        let src = r#"<Tracker storageKey="helperPay" fields={[{key:"helper",label:"Helper",type:"text"},{key:"hours",label:"Hours",type:"number"},{key:"amount",label:"Amount",type:"money"},{key:"paid",label:"Paid",type:"checkbox"}]} />"#;
        let m = |j: &str| serde_json::from_str::<serde_json::Map<String, Value>>(j).unwrap();
        let was = m(r#"{"helper":"Luis","hours":3,"amount":54,"paid":true}"#);
        let why = paid_entry_raised(src, &was, &m(r#"{"hours":3.5,"amount":63}"#)).unwrap();
        assert!(why.contains("$9.00") && why.contains("$54.00"));
        assert!(paid_entry_raised(src, &was, &m(r#"{"amount":63,"paid":true}"#)).is_none());
        assert!(paid_entry_raised(src, &was, &m(r#"{"notes":"3 hrs"}"#)).is_none());
        let unpaid = m(r#"{"helper":"Luis","hours":2,"amount":36,"paid":false}"#);
        assert!(paid_entry_raised(src, &unpaid, &m(r#"{"amount":45}"#)).is_none());
    }

    #[test]
    fn a_part_payment_isnt_paid_in_full() {
        let src = r#"<Tracker storageKey="jobs" fields={[{key:"client",label:"Client",type:"text"},{key:"hours",label:"Labor hours",type:"number"},{key:"materials",label:"Materials cost",type:"money"},{key:"price",label:"Total price",type:"money",compute:(r)=>Number(r.hours||0)*65+Number(r.materials||0)},{key:"paid",label:"Amount paid",type:"money"},{key:"paidInFull",label:"Paid",type:"checkbox"}]} />"#;
        let row = |paid: u32, tick: bool| {
            serde_json::from_str::<serde_json::Map<String, Value>>(&format!(
                r#"{{"client":"Tom Baker","hours":2,"materials":38,"paid":{paid},"paidInFull":{tick}}}"#
            ))
            .unwrap()
        };
        assert!(part_paid_ticked(src, &row(100, true))
            .unwrap()
            .contains("$168.00"));
        assert!(part_paid_ticked(src, &row(168, true)).is_none());
        assert!(part_paid_ticked(src, &row(100, false)).is_none());
    }

    #[test]
    fn what_you_paid_for_stock_is_a_cost() {
        let src = r#"<Tracker storageKey="cards" fields={[{key:"name",label:"Card",type:"text"},{key:"salePrice",label:"Sale price",type:"money"},{key:"pricePaid",label:"What you paid",type:"money"},{key:"profit",label:"Profit",type:"money",compute:(r)=>(r.salePrice||0)-(r.pricePaid||0)}]} totals={[{label:"Profit",sum:"profit"}]} />"#;
        assert!(profit_formula_problem(src).is_none());
        let (_, paid) = fee_and_paid_keys(src);
        assert!(paid.is_empty(), "not money a customer paid");
        assert_eq!(cost_keys(src), vec!["pricePaid".to_string()]);
        let gated = src
            .replace("What you paid", "Paid")
            .replace("pricePaid", "paid");
        assert!(
            profit_formula_problem(&gated).is_some(),
            "a paid tick still can't gate profit"
        );
    }

    #[test]
    fn typed_block_formulas_are_worked_out_and_pack_grooms_owe_nothing() {
        // Review 107: "(r: any) => { if …; return … }" was never read, so Owed and
        // "Sessions left" disagreed everywhere.
        let groom = r#"import { Tracker } from "@kestrel/widget-sdk";
export default function GroomingLog() {
  return (
    <Tracker
      storageKey="grooms"
      title="Grooming Log"
      itemName="groom"
      fields={[
        { key: "dog", label: "Dog", required: true, type: "text" },
        { key: "date", label: "Date", required: true, type: "date" },
        { key: "time", label: "Time", type: "text" },
        {
          key: "service",
          label: "Service",
          type: "select",
          options: ["Bath & tidy", "Full groom", "Nail trim"]
        },
        {
          key: "price",
          label: "Price",
          type: "money",
          compute: (r: any) => {
            if (r.service === "Bath & tidy") return 55;
            if (r.service === "Full groom") return 85;
            if (r.service === "Nail trim") return 15;
            return "";
          }
        },
        { key: "packageSession", label: "Package session", type: "checkbox" },
        { key: "deposit", label: "Deposit paid", type: "money" },
        { key: "amountPaid", label: "Amount paid", type: "money" },
        { key: "paid", label: "Paid", type: "checkbox" },
        { key: "datePaid", label: "Date paid", type: "date" },
        { key: "noShowFee", label: "No-show fee", type: "money" },
        {
          key: "status",
          label: "Status",
          type: "select",
          options: ["Booked", "Done", "Cancelled"]
        },
        {
          key: "owed",
          label: "Owed",
          type: "money",
          compute: (r: any) => {
            if (r.status === "Cancelled") return Math.max(0, r.noShowFee || 0);
            return Math.max(0, (r.price || 0) - (r.deposit || 0) - (r.amountPaid || 0));
          }
        }
      ]}
      totals={[
        { label: "Owed", sum: "owed" },
        { label: "Taken in", sum: "amountPaid" }
      ]}
    />
  );
}"#;
        let rows = r#"[{"amountPaid": 0, "createdAt": 1796794224380, "date": "2026-12-11", "deposit": 0, "dog": "Daisy", "id": "e03493ec", "noShowFee": 0, "packageSession": false, "paid": false, "service": "Full groom", "status": "Booked", "time": "2pm"}, {"amountPaid": 0, "createdAt": 1796794220811, "date": "2026-12-10", "deposit": 0, "dog": "Rocky", "id": "8dfae72e", "noShowFee": 0, "packageSession": false, "paid": false, "service": "Bath & tidy", "status": "Booked", "time": "10am"}, {"amountPaid": 85, "createdAt": 1796793762659, "date": "2026-12-07", "datePaid": "2026-12-07", "deposit": 0, "dog": "Biscuit", "id": "66200277", "noShowFee": 0, "packageSession": false, "paid": true, "service": "Full groom", "status": "Done"}, {"amountPaid": 15, "createdAt": 1796793762658, "date": "2026-12-07", "datePaid": "2026-12-07", "deposit": 0, "dog": "Biscuit", "id": "068f5c36", "noShowFee": 0, "packageSession": false, "paid": true, "service": "Nail trim", "status": "Done"}, {"amountPaid": 55, "createdAt": 1796793762657, "date": "2026-12-07", "datePaid": "2026-12-07", "deposit": 0, "dog": "Pepper", "id": "4f97675f", "noShowFee": 0, "packageSession": false, "paid": true, "service": "Bath & tidy", "status": "Done"}, {"amountPaid": 85, "createdAt": 1796793762656, "date": "2026-12-08", "datePaid": "2026-12-09", "deposit": 0, "dog": "Max", "id": "234abd05", "noShowFee": 0, "packageSession": false, "paid": true, "service": "Full groom", "status": "Done"}, {"amountPaid": 0, "createdAt": 1796793762655, "date": "2026-12-08", "deposit": 0, "dog": "Luna", "id": "a2774c0b", "noShowFee": 25, "packageSession": false, "paid": false, "service": "Full groom", "status": "Cancelled"}, {"amountPaid": 0, "createdAt": 1796793762653, "date": "2026-12-09", "deposit": 0, "dog": "Coco", "id": "36ab135e", "noShowFee": 0, "packageSession": true, "paid": false, "service": "Full groom", "status": "Done"}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let t = totals(groom, rows, today);
        assert_eq!(t[0], ("Owed".into(), "$25.00".into()), "{t:?}");
        let filled: Value = serde_json::from_str(&fill(groom, rows).unwrap()).unwrap();
        let coco = filled
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["dog"] == "Coco")
            .unwrap();
        assert_eq!(coco["price"], 85);
        assert_eq!(coco["owed"], 0, "drawn from the pack");
        let packs = r#"import { Tracker } from "@kestrel/widget-sdk";
export default function Packages() {
  return (
    <Tracker
      storageKey="packs"
      title="Packages"
      itemName="pack"
      fields={[
        { key: "owner", label: "Owner", required: true, type: "text" },
        { key: "dog", label: "Dog", type: "text" },
        { key: "sessionsBought", label: "Sessions bought", type: "number" },
        { key: "sessionsUsed", label: "Sessions used", type: "number" },
        {
          key: "sessionsLeft",
          label: "Sessions left",
          type: "number",
          compute: (r: any) => Math.max(0, (r.sessionsBought || 0) - (r.sessionsUsed || 0))
        },
        { key: "price", label: "Pack price", type: "money" },
        { key: "amountPaid", label: "Amount paid", type: "money" },
        { key: "paidOn", label: "Date paid", type: "date" }
      ]}
      totals={[
        { label: "Sessions left", sum: "sessionsLeft" },
        { label: "Taken in", sum: "amountPaid" }
      ]}
    />
  );
}"#;
        let t = totals(
            packs,
            r#"[{"owner":"Kim Bell","sessionsBought":3,"sessionsUsed":1,"price":240,"amountPaid":240}]"#,
            today,
        );
        assert_eq!(t[0], ("Sessions left".into(), "2".into()), "{t:?}");
    }

    #[test]
    fn part_paid_walk_ups_owe_the_rest_now_billed_or_not() {
        let src = r#"<Tracker storageKey="jobs" fields={[
      {key:"customer",label:"Customer",type:"text"},
      {key:"date",label:"Date",type:"date"},
      {key:"totalPrice",label:"Total price",type:"money"},
      {key:"amountPaid",label:"Amount paid",type:"money"},
      {key:"status",label:"Status",type:"select",options:["Booked","Done"]},
      {key:"billed",label:"Billed",type:"checkbox"},
      {key:"owed",label:"Owed",type:"money",compute:(r)=>r.status === "Done" ? Math.max(0, Number(r.totalPrice || 0) - Number(r.amountPaid || 0)) : 0}
    ]} totals={[{label:"Taken in",sum:"amountPaid"},{label:"Owed",sum:"owed"}]} />"#;
        let rows = r#"[
      {"customer":"Ana Ruiz","date":"2026-12-09","totalPrice":98,"amountPaid":50,"status":"Done","billed":false,"owed":48},
      {"customer":"Spoke & Chain","date":"2026-12-07","totalPrice":94.4,"amountPaid":0,"status":"Done","billed":false,"owed":94.4},
      {"customer":"Tom Becker","date":"2026-12-07","totalPrice":124.1,"amountPaid":124.1,"status":"Done","billed":true,"owed":0}
    ]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let t = totals(src, rows, today);
        assert_eq!(
            t[1],
            ("Owed".into(), "$48.00".into()),
            "Ana paid part in cash: the rest is owed now; the shop waits for its bill"
        );
    }

    #[test]
    fn mows_billed_at_month_end_owe_nothing_until_billed() {
        let src = r#"<Tracker storageKey="visits" fields={[
      {key:"client",label:"Client",type:"text"},
      {key:"date",label:"Date",type:"date"},
      {key:"price",label:"Price",type:"money"},
      {key:"amountPaid",label:"Amount paid",type:"money"},
      {key:"paid",label:"Paid",type:"checkbox"},
      {key:"billed",label:"Billed",type:"checkbox"},
      {key:"balanceOwed",label:"Balance owed",type:"money",compute:(r)=>Math.max(0,(r.price||0)-(r.amountPaid||0))}
    ]} totals={[{label:"Taken in",sum:"amountPaid"},{label:"Owed",sum:"balanceOwed"},{label:"To bill",sum:"price"}]} />"#;
        let mut rows = Vec::new();
        for d in ["02", "09", "16", "23"] {
            rows.push(format!(r#"{{"client":"Kowalski","date":"2026-11-{d}","price":45,"amountPaid":0,"paid":false,"billed":true,"balanceOwed":45}}"#));
            rows.push(format!(r#"{{"client":"Henderson","date":"2026-11-{d}","price":45,"amountPaid":45,"paid":true,"billed":true,"balanceOwed":0}}"#));
        }
        for (c, d) in [("Henderson", "01"), ("Kowalski", "03"), ("Henderson", "08")] {
            rows.push(format!(r#"{{"client":"{c}","date":"2026-12-{d}","price":45,"amountPaid":0,"paid":false,"balanceOwed":45}}"#));
        }
        rows.push(r#"{"client":"Brennan","date":"2026-12-05","price":220,"amountPaid":220,"paid":true,"balanceOwed":0}"#.into());
        let rows = format!("[{}]", rows.join(","));
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        let t = totals(src, &rows, today);
        assert_eq!(
            t[1],
            ("Owed".into(), "$180.00".into()),
            "only the November invoice"
        );
        assert_eq!(
            t[2],
            ("To bill".into(), "$135.00".into()),
            "December's mows"
        );
        let out: Value =
            serde_json::from_str(&blank_future_visits(src, &rows, "2026-12-08").unwrap()).unwrap();
        assert_eq!(out[8]["balanceOwed"], "", "not billed yet");
        assert_eq!(out[0]["balanceOwed"], 45, "on the November invoice");
        assert_eq!(billed_key(src).as_deref(), Some("billed"));
        assert!(billed_key(
            &src.replace("Billed", "Unbilled")
                .replace("\"billed\"", "\"unbilled\"")
        )
        .is_none());
    }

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
        // Text works out too, like the app.
        assert_eq!(out[0]["tag"], "MARCUS");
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
    fn taken_in_counts_only_rows_ticked_paid() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"price",type:"money"},{key:"paid",label:"Paid",type:"checkbox"},{key:"date",type:"date"}]} totals={[{label:"Taken in this week",sum:"price",inThisWeek:true},{label:"Booked",sum:"price"}]} />"#;
        let rows = r#"[{"client":"Patel","price":60,"paid":true,"date":"2026-12-07"},{"client":"Okafor","price":85,"paid":true,"date":"2026-12-10"},{"client":"Reyes","price":170,"paid":false,"date":"2026-12-08"}]"#;
        let t = totals(
            src,
            rows,
            chrono::NaiveDate::from_ymd_opt(2026, 12, 11).unwrap(),
        );
        assert_eq!(
            t[0],
            ("Taken in this week".to_string(), "$145.00".to_string()),
            "{t:?}"
        );
        assert_eq!(t[1].1, "$315.00", "{t:?}");
    }

    #[test]
    fn a_formula_kestrel_cant_read_is_caught() {
        let block = r#"fields={[{key:"price",type:"money"},{key:"deposit",type:"money"},{key:"paid",type:"money"},{key:"status",type:"select"},{key:"balanceOwed",type:"money",compute:(r) => { if (r.status === "Cancelled") return 0; const p = Number(r.price || 0); return Math.max(0, p - Number(r.deposit || 0) - Number(r.paid || 0)); }}]}"#;
        assert!(uncomputable(block).unwrap().contains("balanceOwed"));
        let expr = r#"fields={[{key:"price",type:"money"},{key:"deposit",type:"money"},{key:"paid",type:"money"},{key:"status",type:"select"},{key:"balanceOwed",type:"money",compute:(r) => r.status === "Cancelled" ? 0 : Math.max(0, Number(r.price || 0) - Number(r.deposit || 0) - Number(r.paid || 0))}]}"#;
        assert!(uncomputable(expr).is_none(), "{:?}", uncomputable(expr));
    }

    #[test]
    fn quotes_stay_out_of_money_totals() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"status",type:"select",options:["Quote","Booked","Done"]},{key:"profit",label:"Profit",type:"money"}]} totals={[{ label: "Profit", sum: "profit" }, { label: "Quotes", count: true, where: { status: "Quote" } }]} />"#;
        let rows = r#"[{"client":"A","status":"Quote","profit":6000},{"client":"B","status":"Done","profit":700}]"#;
        let t = totals(
            src,
            rows,
            chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap(),
        );
        assert_eq!(t[0], ("Profit".to_string(), "$700.00".to_string()), "{t:?}");
        assert_eq!(t[1].1, "1");
    }

    #[test]
    fn a_flipped_balance_formula_is_caught() {
        let bad = r#"fields={[{key:"client"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Paid",type:"money"},{key:"balance",label:"Balance owed",type:"money",compute:(r)=>r.price - r.deposit + r.paid}]}"#;
        assert!(balance_formula_problem(bad).is_some());
        let good = bad.replace(
            "r.price - r.deposit + r.paid",
            "Math.max(0, r.price - r.deposit - r.paid)",
        );
        assert!(balance_formula_problem(&good).is_none());
        let paid_total = bad.replace(
            "r.price - r.deposit + r.paid",
            "Math.max(0, r.price - r.paid)",
        );
        assert!(balance_formula_problem(&paid_total).is_none());
    }

    #[test]
    fn a_profit_total_of_an_empty_field_is_caught() {
        let bad = r#"<Tracker fields={[{key:"customer"},{key:"price",type:"money"},{key:"profit",label:"Profit",type:"money"}]} totals={[{ label: "Profit", sum: "profit" }]} />"#;
        assert!(profit_total_never_filled(bad).unwrap().contains("$0.00"));
        let good = r#"<Tracker fields={[{key:"customer"},{key:"price",type:"money"},{key:"parts",type:"money"},{key:"profit",label:"Profit",type:"money",compute:(r) => r.price - r.parts}]} totals={[{ label: "Profit", sum: "profit" }]} />"#;
        assert!(profit_total_never_filled(good).is_none());
        let price = r#"<Tracker fields={[{key:"customer"},{key:"price",type:"money"}]} totals={[{ label: "Taken in", sum: "price" }]} />"#;
        assert!(profit_total_never_filled(price).is_none());
    }

    #[test]
    fn a_total_on_a_missing_field_is_caught() {
        let bad = r#"<Tracker fields={[{key:"client"},{key:"price",type:"money"},{key:"paid",label:"Paid",type:"checkbox"}]} totals={[{ label: "Paid", count: true, where: { status: "Paid" } }]} />"#;
        assert!(total_on_missing_field(bad).unwrap().contains("status"));
        let good = r#"<Tracker fields={[{key:"client"},{key:"price",type:"money"},{key:"paid",label:"Paid",type:"checkbox"}]} totals={[{ label: "Paid", count: true, where: { paid: true } }]} />"#;
        assert!(total_on_missing_field(good).is_none());
        let paid_as_owed = r#"export default function W() { return <Tracker storageKey="walks" fields={[{key:"client",label:"Client"},{key:"price",label:"Price",type:"money"},{key:"paid",label:"Paid",type:"checkbox"},{key:"amountPaid",label:"Amount paid",type:"money"}]} totals={[{label:"Owed this week",sum:"amountPaid",where:{paid:false}},{label:"Taken in",sum:"amountPaid"}]} />; }"#;
        assert!(total_on_missing_field(paid_as_owed)
            .unwrap()
            .contains("Owed this week"));
    }

    #[test]
    fn owed_counts_only_lessons_that_happened() {
        let src = r#"<Tracker fields={[{key:"student"},{key:"when",label:"Lesson date",type:"date"},{key:"price",type:"money"},{key:"paid",label:"Paid",type:"checkbox"},{key:"paidOn",label:"Date paid",type:"date"}]} totals={[{ label: "Owed", sum: "price", where: { paid: false } }]} />"#;
        let rows = r#"[{"student":"Ava","when":"2026-12-01","price":80,"paid":false},{"student":"Ava","when":"2026-12-03","price":80,"paid":false},{"student":"Ben","when":"2026-12-10","price":80,"paid":false},{"student":"Ben","when":"2026-12-17","price":80,"paid":false}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let t = totals(src, rows, today);
        assert_eq!(t[0], ("Owed".to_string(), "$160.00".to_string()));
    }

    #[test]
    fn a_late_cancel_fee_is_owed_now() {
        let src = r#"<Tracker fields={[{key:"student"},{key:"date",label:"Date",type:"date"},{key:"status",type:"select"},{key:"price",type:"money"},{key:"paid",type:"money"},{key:"owed",label:"Balance owed",type:"money",compute:(r)=>r.price - r.paid}]} totals={[{ label: "Owed", sum: "owed" }]} />"#;
        let rows = r#"[{"student":"Leo","date":"2026-12-01","status":"Done","price":70,"paid":0,"owed":70},{"student":"Leo","date":"2026-12-07","status":"Cancelled (fee)","price":45,"paid":0,"owed":45},{"student":"Ava","date":"2026-12-11","status":"Booked","price":45,"paid":0,"owed":45}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$115.00");
    }

    #[test]
    fn no_helpers_means_no_labor_cost() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"guests",type:"number"},{key:"perHead",type:"money"},{key:"supplies",label:"Supplies cost",type:"money"},{key:"helpers",label:"Helpers",type:"number"},{key:"hours",label:"Helper hours",type:"number"},{key:"profit",label:"Profit",type:"money",compute:(r)=>r.guests * r.perHead - r.supplies - r.helpers * r.hours * 20}]} />"#;
        let rows = r#"[{"client":"Nguyen","guests":25,"perHead":25,"supplies":250,"helpers":"","hours":""},{"client":"Lee","guests":"","perHead":22,"supplies":0}]"#;
        let out: Value = serde_json::from_str(&fill(src, rows).unwrap()).unwrap();
        assert_eq!(out[0]["profit"], 375);
        // No headcount yet: profit waits for it, not "0 minus supplies".
        assert!(out[1].get("profit").is_none_or(|p| p == "" || p.is_null()));
    }

    #[test]
    fn a_no_show_owes_its_fee_not_the_groom() {
        let src = r#"<Tracker fields={[{key:"dog"},{key:"date",label:"Date",type:"date"},{key:"status",type:"select",options:["Booked","Done","No-show","Late cancel"]},{key:"price",type:"money"},{key:"fee",label:"No-show fee",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"owed",label:"Balance owed",type:"money",compute:(r)=>r.price + r.fee - r.deposit}]} totals={[{ label: "Owed", sum: "owed", where: { status: "Done" } }]} />"#;
        let rows = r#"[{"dog":"Biscuit","date":"2026-12-01","status":"Done","price":65,"fee":0,"deposit":0},{"dog":"Rex","date":"2026-12-02","status":"No-show","price":85,"fee":30,"deposit":0},{"dog":"Moose","date":"2026-12-03","status":"Late cancel","price":85,"fee":0,"deposit":0}]"#;
        let filled: Value = serde_json::from_str(&fill(src, rows).unwrap()).unwrap();
        assert_eq!(filled[1]["owed"], 30);
        assert_eq!(filled[0]["owed"], 65);
        assert_eq!(filled[2]["owed"], 0);
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        // Rows saved before the fix still say $115 for Rex: the total reads the fee anyway.
        let stale = r#"[{"dog":"Biscuit","date":"2026-12-01","status":"Done","price":65,"fee":0,"deposit":0,"owed":65},{"dog":"Rex","date":"2026-12-02","status":"No-show","price":85,"fee":30,"deposit":0,"owed":115},{"dog":"Moose","date":"2026-12-03","status":"Late cancel","price":85,"fee":0,"deposit":0,"owed":85}]"#;
        assert_eq!(totals(src, stale, today)[0].1, "$95.00");
    }

    #[test]
    fn a_blank_custom_amount_keeps_the_price() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"type",type:"select",options:["Standard","Deep"]},{key:"custom",label:"Custom amount",type:"money"},{key:"price",label:"Price",type:"money",compute:(r)=>r.custom || (r.type === "Deep" ? 140 : 90)}]} />"#;
        let rows = r#"[{"client":"Alvarez","type":"Standard"},{"client":"Evans","type":"Deep"},{"client":"Fischer","type":"Standard","custom":30}]"#;
        let filled: Value = serde_json::from_str(&fill(src, rows).unwrap()).unwrap();
        assert_eq!(filled[0]["price"], 90);
        assert_eq!(filled[1]["price"], 140);
        assert_eq!(filled[2]["price"], 30);
    }

    #[test]
    fn a_quote_or_cancelled_job_has_no_profit() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"status",type:"select",options:["Quote","Booked","Done","Cancelled"]},{key:"price",type:"money"},{key:"materials",type:"money"},{key:"profit",label:"Profit",type:"money",compute:(r)=>r.price - r.materials}]} />"#;
        let rows = r#"[{"client":"Lee","status":"Done","price":1200,"materials":340},{"client":"Priya","status":"Quote","price":600,"materials":0},{"client":"Mike","status":"Cancelled","price":350,"materials":45}]"#;
        let filled: Value = serde_json::from_str(&fill(src, rows).unwrap()).unwrap();
        assert_eq!(filled[0]["profit"], 860);
        assert_eq!(filled[1]["profit"], "");
        // Called off after buying materials: those are a loss, not a blank.
        assert_eq!(filled[2]["profit"], -45);
    }

    #[test]
    fn the_same_deposit_is_not_also_saved_as_paid() {
        let src = r#"fields={[{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Amount paid",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>Math.max(0,r.price-(r.deposit||0)-(r.paid||0))}]}"#;
        let row = |v: Value| v.as_object().unwrap().clone();
        use serde_json::json;
        assert!(same_money_twice(src, &row(json!({"price":200,"deposit":40,"paid":40}))).is_some());
        assert!(same_money_twice(src, &row(json!({"price":200,"deposit":40}))).is_none());
        assert!(
            same_money_twice(src, &row(json!({"price":200,"deposit":40,"paid":160}))).is_none()
        );
    }

    #[test]
    fn a_cancelled_order_keeps_its_deposit_less_what_was_spent() {
        let src = r#"<Tracker fields={[{key:"who"},{key:"status",type:"select",options:["Inquiry","Confirmed","Picked up","Cancelled"]},{key:"price",type:"money"},{key:"ingredients",label:"Ingredient cost",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"profit",label:"Profit",type:"money",compute:(r)=>r.price - r.ingredients}]} />"#;
        let rows = r#"[{"who":"Kai","status":"Cancelled","price":180,"ingredients":40,"deposit":90},{"who":"Ana","status":"Inquiry","price":120,"ingredients":0},{"who":"Jo","status":"Cancelled","price":80}]"#;
        let filled: Value = serde_json::from_str(&fill(src, rows).unwrap()).unwrap();
        assert_eq!(filled[0]["profit"], 50);
        assert_eq!(filled[1]["profit"], "");
        assert_eq!(filled[2]["profit"], "");
    }

    #[test]
    fn profit_never_waits_for_payment() {
        let bad = r#"<Tracker fields={[{key:"who"},{key:"price",type:"money"},{key:"ingredients",type:"money"},{key:"paid",label:"Paid",type:"checkbox"},{key:"profit",label:"Profit",type:"money",compute:(r)=>r.paid ? r.price - r.ingredients : 0}]} />"#;
        assert!(profit_formula_problem(bad).is_some());
        let good = r#"<Tracker fields={[{key:"who"},{key:"price",type:"money"},{key:"ingredients",type:"money"},{key:"paid",label:"Paid",type:"checkbox"},{key:"profit",label:"Profit",type:"money",compute:(r)=>r.price - r.ingredients}]} />"#;
        assert!(profit_formula_problem(good).is_none());
    }

    #[test]
    fn deposits_received_keep_a_cancelled_orders_deposit() {
        let src = r#"<Tracker fields={[{key:"who"},{key:"status",type:"select",options:["Inquiry","Confirmed","Cancelled"]},{key:"price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Paid",type:"checkbox"}]} totals={[{ label: "Deposits received", sum: "deposit" }]} />"#;
        let rows = r#"[{"who":"Ana","status":"Confirmed","price":120,"deposit":60},{"who":"Marco","status":"Cancelled","price":200,"deposit":100},{"who":"Sara","status":"Inquiry","price":95,"deposit":0},{"who":"Tom","status":"Confirmed","price":90,"deposit":45,"paid":true}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$205.00");
    }

    #[test]
    fn money_in_counts_part_payments() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"date",type:"date"},{key:"status",type:"select",options:["Done","Late cancel"]},{key:"price",type:"money"},{key:"fee",label:"Cancel fee",type:"money"},{key:"amount_paid",label:"Amount paid",type:"money"},{key:"paid",label:"Paid",type:"checkbox"}]} totals={[{ label: "Received", sum: "price", where: { paid: true } }]} />"#;
        let rows = r#"[{"client":"Alvarez","status":"Done","price":90,"paid":true},{"client":"Brooks","status":"Done","price":140,"amount_paid":100,"paid":false},{"client":"Chen","status":"Done","price":90,"paid":false},{"client":"Evans","status":"Done","price":140,"paid":true},{"client":"Fischer","status":"Late cancel","price":90,"fee":30,"paid":true}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$360.00");
    }

    #[test]
    fn period_sums_go_by_each_date() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"date",label:"Groom date",type:"date"},{key:"status",type:"select"},{key:"price",label:"Price",type:"money"},{key:"amount_paid",label:"Amount paid",type:"money"},{key:"paid_on",label:"Date paid",type:"date"}]} />"#;
        let rows = r#"[{"client":"Jen","date":"2026-12-01","price":55,"amount_paid":55,"paid_on":"2026-12-01"},{"client":"Mo","date":"2026-12-03","price":75,"amount_paid":75,"paid_on":"2026-12-07"},{"client":"Rosa","date":"2026-11-30","price":75,"amount_paid":75,"paid_on":"2026-11-30"},{"client":"Dee","date":"2026-12-08","status":"Inquiry","price":95}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let s = period_sums(src, rows, today).unwrap();
        let paid = s.lines().find(|l| l.starts_with("by Date paid")).unwrap();
        assert!(
            paid.contains("this week up to today (Dec 7–Dec 13): Price $75.00, Amount paid $75.00"),
            "{s}"
        );
        assert!(
            paid.contains("this month up to today (December): Price $130.00, Amount paid $130.00"),
            "{s}"
        );
        // One money-in line, like the app's Paid total (review 85).
        let src3 = r#"<Tracker fields={[{key:"student"},{key:"date",label:"Lesson date",type:"date"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"amount_paid",label:"Amount paid",type:"money"},{key:"paid_on",label:"Date paid",type:"date"}]} />"#;
        let rows3 = r#"[{"student":"Lena","date":"2026-12-01","price":60,"amount_paid":60,"paid_on":"2026-12-01"},{"student":"Max","date":"2026-12-02","price":60,"deposit":20},{"student":"Sam","date":"2026-12-09","price":60,"deposit":20},{"student":"Zoe","date":"2026-12-10","price":60}]"#;
        let s3 = period_sums(src3, rows3, today).unwrap();
        assert!(s3.contains("this month (December) $100.00"), "{s3}");
        // A worked-out "Taken in" isn't counted on top of what it adds up (review 86).
        let src4 = r#"<Tracker fields={[{key:"client"},{key:"date",label:"Date",type:"date"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Amount paid",type:"money"},{key:"taken_in",label:"Taken in",type:"money",compute:(r)=>r.deposit + r.paid}]} />"#;
        let rows4 = r#"[{"client":"Ana","date":"2026-12-01","price":80,"paid":80,"taken_in":80},{"client":"Ben","date":"2026-12-03","price":80,"deposit":30,"taken_in":30},{"client":"Dan","date":"2026-12-09","price":80,"deposit":30,"taken_in":30}]"#;
        let s4 = period_sums(src4, rows4, today).unwrap();
        assert!(s4.contains("this month (December) $140.00"), "{s4}");
        // A deposit counts on its own date: Nov 29 isn't December (review 87).
        let src5 = r#"<Tracker fields={[{key:"client"},{key:"date",label:"Date",type:"date"},{key:"depositDate",label:"Deposit date",type:"date"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Amount paid",type:"money"}]} />"#;
        let rows5 = r#"[{"client":"Eli","date":"2026-12-05","depositDate":"2026-11-29","price":120,"deposit":30,"paid":90}]"#;
        let s5 = period_sums(src5, rows5, today).unwrap();
        assert!(s5.contains("this month (December) $90.00"), "{s5}");
        // A deposit paid on a booking still to come is money in already (review 83).
        let src2 = r#"<Tracker fields={[{key:"client"},{key:"date",label:"Date",type:"date"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"}]} />"#;
        let rows2 = r#"[{"client":"Ava","date":"2026-12-02","price":95,"deposit":0},{"client":"Eli","date":"2026-12-10","price":120,"deposit":30}]"#;
        let s2 = period_sums(src2, rows2, today).unwrap();
        assert!(
            s2.contains("this month up to today (December): Price $95.00, Deposit $30.00"),
            "{s2}"
        );
        // The inquiry (Dec 8) isn't booked work: nothing this week by groom date.
        assert!(
            !s.lines().any(|l| l.starts_with("by Groom date: this week")),
            "{s}"
        );
    }

    #[test]
    fn owed_is_split_into_now_and_not_yet_due() {
        let src = r#"<Tracker fields={[{key:"customer"},{key:"pickup",label:"Pickup date",type:"date"},{key:"price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"owed",label:"Balance owed",type:"money",compute:(r)=>r.price - r.deposit}]} />"#;
        let rows = r#"[{"customer":"Lena Park","pickup":"2026-12-03","price":65,"deposit":32.5},{"customer":"Priya Shah","pickup":"2026-12-12","price":180,"deposit":90},{"customer":"Maria","pickup":"2026-11-25","price":65,"deposit":65}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        let s = owed_split(src, rows, today).unwrap();
        assert!(
            s.contains("owed now (work done) $32.50 — Lena Park $32.50 (Dec 3)"),
            "{s}"
        );
        assert!(
            s.contains("not due yet (work still to come) $90.00 — Priya Shah $90.00 (Dec 12)"),
            "{s}"
        );
        assert!(!s.contains("Maria"), "{s}");
    }

    #[test]
    fn a_future_booking_owes_nothing_yet_deposit_or_not() {
        // Review 78 counted Bea's future groom as owed once her deposit came in; review 98
        // (a painter) showed that reads as money owed for work not done. Owed waits for the day.
        let src = r#"<Tracker fields={[{key:"client"},{key:"date",label:"Groom date",type:"date"},{key:"price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"owed",label:"Balance owed",type:"money",compute:(r)=>r.price - r.deposit}]} totals={[{ label: "Owed", sum: "owed" }]} />"#;
        let rows = r#"[{"client":"Tom","date":"2026-12-02","price":95,"deposit":40,"owed":55},{"client":"Sam","date":"2026-12-11","price":95,"deposit":0,"owed":95},{"client":"Bea","date":"2026-12-12","price":120,"deposit":60,"owed":60}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$55.00");
    }

    #[test]
    fn profit_cant_beat_work_done_or_money_in() {
        let src = r#"<Tracker fields={[{key:"customer"},{key:"pickup",label:"Pickup date",type:"date"},{key:"deposit_on",label:"Deposit paid on",type:"date"},{key:"status",type:"select"},{key:"price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"owed",label:"Balance owed",type:"money",compute:(r)=>r.price - r.deposit}]} />"#;
        let rows = r#"[{"customer":"Chen","pickup":"2026-12-05","status":"Done","price":150,"deposit":0},{"customer":"Okafor","pickup":"2026-12-12","status":"Booked","price":110,"deposit":0},{"customer":"Diaz","pickup":"2026-12-10","deposit_on":"2026-12-03","status":"Cancelled","price":90,"deposit":40},{"customer":"Rossi","pickup":"2025-12-23","status":"Booked","price":140}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let month = chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(profit_ceiling(src, rows, month, today), Some(190.0));
    }

    #[test]
    fn money_taken_in_counts_deposits_too() {
        let src = r#"<Tracker fields={[{key:"customer"},{key:"pickup",label:"Pickup date",type:"date"},{key:"price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Amount paid",type:"money"}]} totals={[{ label: "Taken in", sum: "paid" }]} />"#;
        let rows = r#"[{"customer":"Chen","pickup":"2026-12-05","price":150,"deposit":0,"paid":150},{"customer":"Nguyen","pickup":"2026-12-11","price":200,"deposit":50,"paid":0}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$200.00");
    }

    #[test]
    fn a_paid_tick_and_a_price_is_enough_to_know_who_owes() {
        let src = r#"export default function Jobs() { return <Tracker storageKey="jobs" fields={[{key:"client",label:"Client"},{key:"price",label:"Price",type:"money"},{key:"date",label:"Date",type:"date"},{key:"paid",label:"Paid",type:"checkbox"},{key:"method",label:"Method",type:"select",options:["Zelle","Card","Check"]}]} totals={[{label:"Taken In",sum:"price",where:{paid:true}}]} />; }"#;
        let rows = r#"[{"client":"Dr. Patel","price":260,"date":"2026-12-08","paid":false,"method":"Check"},{"client":"Garcias","price":140,"date":"2026-12-07","paid":true}]"#;
        let owed = owed_rows(src, rows);
        assert_eq!(owed.len(), 1);
        assert_eq!(owed[0].1, 260.0);
        // An owner-paid list (supplies) or one with part payments isn't read this way.
        let part = src.replace(r#"{key:"paid",label:"Paid",type:"checkbox"}"#, r#"{key:"paid",label:"Paid",type:"checkbox"},{key:"amountPaid",label:"Amount paid",type:"money"}"#);
        assert!(owed_rows(&part, rows).is_empty());
    }

    #[test]
    fn one_field_names_who_a_row_is_for() {
        let bad = r#"<Tracker fields={[{key:"client",label:"Client"},{key:"student",label:"Student"},{key:"price",label:"Price",type:"money"}]} />"#;
        assert!(two_person_fields(bad)
            .unwrap()
            .contains("\"client\" and \"student\""));
        let good = r#"<Tracker fields={[{key:"student",label:"Student"},{key:"name",label:"Piece"},{key:"price",label:"Price",type:"money"}]} />"#;
        assert!(two_person_fields(good).is_none());
    }

    #[test]
    fn ticked_prices_are_money_in() {
        let src = r#"export default function Lessons() { return <Tracker storageKey="lessons" fields={[{key:"student",label:"Student"},{key:"date",label:"Date",type:"date"},{key:"price",label:"Price",type:"money"},{key:"paid",label:"Paid",type:"checkbox"}]} />; }"#;
        let rows = r#"[{"student":"Ben","date":"2026-12-08","price":450,"paid":true},{"student":"Hugo","date":"2026-12-09","price":50,"paid":true},{"student":"Chloe","date":"2026-12-07","price":50,"paid":false},{"student":"Isla","date":"2026-12-10","price":50,"paid":true},{"student":"Gil","date":"2026-11-30","price":50,"paid":true}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        let out = period_sums(src, rows, today).unwrap();
        assert!(
            out.contains("money in (the price of each row ticked paid): this week $550.00"),
            "{out}"
        );
    }

    #[test]
    fn a_total_adds_up_a_real_field_and_never_computes() {
        let bad = r#"export default function Jobs() { return <Tracker storageKey="jobs" fields={[{key:"client",label:"Client"},{key:"price",label:"Price",type:"money"},{key:"joHours",label:"Jo Hours",type:"number"},{key:"paid",label:"Paid",type:"checkbox"}]} totals={[{label:"Owed",sum:"balance",tone:"accent"},{label:"Taken In",sum:"price",where:{paid:true}}]} />; }"#;
        let why = total_on_missing_field(bad).unwrap();
        assert!(
            why.contains("\"balance\"") && why.contains("client, price, joHours, paid"),
            "{why}"
        );
        let compute = r#"export default function Jobs() { return <Tracker storageKey="jobs" fields={[{key:"client",label:"Client"},{key:"joHours",label:"Jo Hours",type:"number"}]} totals={[{label:"Jo Pay",sum:"joHours",compute:(r)=>r.joHours*20}]} />; }"#;
        assert!(total_on_missing_field(compute).unwrap().contains("Jo Pay"));
        let good = r#"export default function Jobs() { return <Tracker storageKey="jobs" fields={[{key:"client",label:"Client"},{key:"joHours",label:"Jo Hours",type:"number"},{key:"joPay",label:"Jo Pay",type:"money",compute:(r)=>r.joHours*20}]} totals={[{label:"Jo Pay",sum:"joPay"},{label:"Jobs",count:true}]} />; }"#;
        assert!(total_on_missing_field(good).is_none());
    }

    #[test]
    fn a_price_and_deposit_need_an_owed_field() {
        let bad = r#"<Tracker fields={[{key:"student"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Paid",type:"checkbox"}]} />"#;
        assert!(no_owed_field(bad).is_some());
        let good = r#"<Tracker fields={[{key:"student"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"owed",label:"Owed",type:"money"}]} />"#;
        assert!(no_owed_field(good).is_none());
        let sale =
            r#"<Tracker fields={[{key:"item"},{key:"price",label:"Price",type:"money"}]} />"#;
        assert!(no_owed_field(sale).is_none());
    }

    #[test]
    fn a_money_total_adds_money() {
        let bad = r#"<Tracker fields={[{key:"client"},{key:"price",type:"money"}]} totals={[{ label: "Owed", count: true, where: { paid: false } }]} />"#;
        assert!(count_as_money(bad).is_some());
        let named = r#"<Tracker fields={[{key:"client"},{key:"price",type:"money"}]} totals={[{ label: "Unpaid jobs", count: true, where: { paid: false } }]} />"#;
        assert!(count_as_money(named).is_none());
        let sum = r#"<Tracker fields={[{key:"client"},{key:"price",type:"money"}]} totals={[{ label: "Owed", sum: "price", where: { paid: false } }]} />"#;
        assert!(count_as_money(sum).is_none());
    }

    #[test]
    fn a_paid_list_can_say_unpaid() {
        let bad = r#"<Tracker fields={[{key:"client",label:"Client"},{key:"date",type:"date"},{key:"price",label:"Price ($)",type:"money"},{key:"method",label:"Payment method",type:"select",options:["Venmo","Card"]}]} />"#;
        assert!(no_paid_field(bad).is_some());
        let with_option = bad.replace(r#""Card"]"#, r#""Card","Unpaid"]"#);
        assert!(no_paid_field(&with_option).is_none());
        let with_tick = bad.replace(
            r#"{key:"date""#,
            r#"{key:"paid",label:"Paid",type:"checkbox"},{key:"date""#,
        );
        assert!(no_paid_field(&with_tick).is_none());
        let expenses = r#"<Tracker fields={[{key:"item",label:"Item"},{key:"amount",type:"money"},{key:"method",label:"Paid by",type:"select",options:["Card","Cash"]}]} />"#;
        assert!(no_paid_field(expenses).is_none());
    }

    #[test]
    fn a_deposit_is_taken_off_once() {
        let src = r#"<Tracker fields={[{key:"client",label:"Client"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"amountPaid",label:"Amount paid",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>Math.max(0,(r.price||0)-(r.deposit||0)-(r.amountPaid||0))}]} />"#;
        let mut patel =
            serde_json::json!({"client":"Patel","price":1800,"deposit":540,"amountPaid":540})
                .as_object()
                .unwrap()
                .clone();
        assert!(deposit_paid_twice(src, &mut patel));
        assert_eq!(patel["amountPaid"], serde_json::json!(0));
        let mut both =
            serde_json::json!({"client":"Lee","price":1000,"deposit":300,"amountPaid":700})
                .as_object()
                .unwrap()
                .clone();
        assert!(!deposit_paid_twice(src, &mut both));
        assert_eq!(both["amountPaid"], serde_json::json!(700));
        // An Owed that takes off only what was paid: the deposit is in it, nothing to clear.
        let one = src.replace("-(r.deposit||0)", "");
        let mut p2 =
            serde_json::json!({"client":"Patel","price":1800,"deposit":540,"amountPaid":540})
                .as_object()
                .unwrap()
                .clone();
        assert!(!deposit_paid_twice(&one, &mut p2));
    }

    #[test]
    fn bookings_need_a_date() {
        let bad = r#"<Tracker fields={[{key:"client"},{key:"service",type:"select",options:["Cut","Colour"]},{key:"status",type:"select",options:["Booked","Done","No-show"]},{key:"price",type:"money"}]} />"#;
        assert!(no_date_field(bad).is_some());
        let good = r#"<Tracker fields={[{key:"client"},{key:"date",label:"Date",type:"date"},{key:"status",type:"select",options:["Booked","Done"]},{key:"price",type:"money"}]} />"#;
        assert!(no_date_field(good).is_none());
        let stock = r#"<Tracker fields={[{key:"item"},{key:"qty",type:"number"},{key:"price",type:"money"}]} />"#;
        assert!(no_date_field(stock).is_none());
    }

    #[test]
    fn a_list_needs_a_field_that_names_rows() {
        let bad = r#"<Tracker fields={[{key:"date",type:"date"},{key:"amount",type:"money"},{key:"notes",label:"Notes"}]} />"#;
        assert!(no_name_field(bad).is_some());
        let good = r#"<Tracker fields={[{key:"item",label:"Item"},{key:"date",type:"date"},{key:"amount",type:"money"}]} />"#;
        assert!(no_name_field(good).is_none());
    }

    #[test]
    fn a_blank_owed_on_a_booked_job_is_filled_in() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"status",type:"select",options:["Booked","Done","Cancelled"]},{key:"price",type:"money"},{key:"deposit",type:"money"},{key:"owed",label:"Balance owed",type:"money",compute:(r)=>r.deposit > 0 ? r.price - r.deposit : ""}]} />"#;
        let rows = r#"[{"client":"Eve","status":"Booked","price":80},{"client":"Dan","status":"Booked","price":80,"deposit":30}]"#;
        // A formula giving $0 for it is filled in too (review 87).
        let zero = r#"<Tracker fields={[{key:"client"},{key:"status",type:"select",options:["Booked","Done"]},{key:"price",type:"money"},{key:"deposit",type:"money"},{key:"owed",label:"Balance owed",type:"money",compute:(r)=>r.deposit > 0 ? r.price - r.deposit : 0}]} />"#;
        assert!(
            fill(zero, r#"[{"client":"Eli","status":"Booked","price":60}]"#)
                .unwrap()
                .contains(r#""owed":60"#)
        );
        let filled = fill(src, rows).unwrap();
        assert!(filled.contains(r#""owed":80"#), "{filled}");
        assert!(filled.contains(r#""owed":50"#), "{filled}");
    }

    #[test]
    fn owed_isnt_blank_for_a_booked_unpaid_job() {
        let bad = r#"<Tracker fields={[{key:"student"},{key:"status",type:"select",options:["Booked","Done","Cancelled"]},{key:"price",type:"money"},{key:"deposit",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.status === "Done" || r.deposit > 0 ? r.price - r.deposit : ""}]} />"#;
        assert!(balance_formula_problem(bad).is_some());
        let good = r#"<Tracker fields={[{key:"student"},{key:"status",type:"select",options:["Booked","Done","Cancelled"]},{key:"price",type:"money"},{key:"deposit",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.status === "Cancelled" ? 0 : Math.max(0, r.price - r.deposit)}]} />"#;
        assert!(
            balance_formula_problem(good).is_none(),
            "{:?}",
            balance_formula_problem(good)
        );
    }

    #[test]
    fn a_blank_taken_in_still_owes_the_price() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"date",type:"date"},{key:"price",type:"money"},{key:"taken_in",label:"Taken in",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.price - r.taken_in}]} totals={[{ label: "Owed", sum: "owed" }]} />"#;
        let rows = r#"[{"client":"Ruiz","date":"2026-12-03","price":90,"taken_in":30},{"client":"Park","date":"2026-12-09","price":90}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let filled = fill(src, rows).unwrap();
        // Park's row owes its $90 (it was blank: review 84); the total waits for its day.
        assert!(filled.contains(r#""owed":90"#), "{filled}");
        assert_eq!(totals(src, &filled, today)[0].1, "$60.00");
    }

    #[test]
    fn a_bare_paid_total_counts_deposits_too() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"date",type:"date"},{key:"price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Paid",type:"money"}]} totals={[{ label: "Paid", sum: "paid" }]} />"#;
        let rows = r#"[{"client":"Ava","date":"2026-12-02","price":95,"paid":95},{"client":"Cara","date":"2026-12-05","price":110,"deposit":40},{"client":"Eli","date":"2026-12-10","price":120,"deposit":30}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$165.00");
    }

    #[test]
    fn an_order_owes_its_balance_before_pickup() {
        let src = r#"<Tracker fields={[{key:"customer"},{key:"pickup",label:"Pickup date",type:"date"},{key:"price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"owed",label:"Balance owed",type:"money",compute:(r)=>r.price - r.deposit}]} totals={[{ label: "Owed", sum: "owed" }]} />"#;
        let rows = r#"[{"customer":"Nguyen","pickup":"2026-12-11","price":200,"deposit":50,"owed":150},{"customer":"Okafor","pickup":"2026-12-12","price":110,"deposit":0,"owed":110},{"customer":"Diaz","pickup":"2026-12-10","price":90,"deposit":40,"status":"Cancelled","owed":50}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$260.00");
    }

    #[test]
    fn a_balance_total_waits_for_the_visit() {
        let src = r#"<Tracker fields={[{key:"yard"},{key:"date",label:"Mow date",type:"date"},{key:"price",type:"money"},{key:"amount_paid",type:"money"},{key:"balance",label:"Balance",type:"money",compute:(r)=>r.price - r.amount_paid}]} totals={[{ label: "Balance", sum: "balance" }]} />"#;
        let rows = r#"[{"yard":"Ali","date":"2026-12-03","price":40,"amount_paid":0,"balance":40},{"yard":"Sara","date":"2026-12-10","price":90,"amount_paid":0,"balance":90}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$40.00");
    }

    #[test]
    fn profit_counts_only_work_already_done() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"date",label:"Date",type:"date"},{key:"price",type:"money"},{key:"supplies",type:"money"},{key:"profit",label:"Profit",type:"money",compute:(r)=>r.price - (r.supplies || 0)}]} totals={[{ label: "Profit", sum: "profit" }]} />"#;
        let rows = r#"[{"client":"Chen","date":"2026-12-07","price":120,"supplies":0,"profit":120},{"client":"Ito","date":"2026-12-15","price":175,"supplies":0,"profit":175}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$120.00");
    }

    #[test]
    fn a_worked_out_balance_waits_for_the_visit() {
        let src = r#"<Tracker fields={[{key:"client"},{key:"date",label:"Date",type:"date"},{key:"price",type:"money"},{key:"paid",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.price - r.paid}]} totals={[{ label: "Owed", sum: "owed" }]} />"#;
        let rows = r#"[{"client":"Okafor","date":"2026-12-02","price":120,"paid":0,"owed":120},{"client":"Chen","date":"2026-12-15","price":95,"paid":0,"owed":95}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$120.00");
    }

    #[test]
    fn a_balance_after_a_deposit_is_owed_before_pickup() {
        let src = r#"<Tracker fields={[{key:"who"},{key:"pickup",label:"Pickup date",type:"date"},{key:"price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"owed",label:"Balance",type:"money",compute:(r)=>Math.max(0, r.price - r.deposit)}]} totals={[{ label: "Owed", sum: "owed" }]} />"#;
        let rows = r#"[{"who":"Jas","pickup":"2026-12-08","price":120,"deposit":60,"owed":60},{"who":"Pri","pickup":"2026-12-12","price":250,"deposit":125,"owed":125}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$185.00");
    }

    #[test]
    fn cancelled_and_paid_up_rows_stay_out() {
        let src = r#"<Tracker fields={[{key:"who"},{key:"due",label:"Balance due",type:"date"},{key:"price",type:"money"},{key:"status",type:"select"},{key:"owed",label:"Balance owed",type:"money"}]} totals={[{ label: "Shoots", count: true }, { label: "Late", sum: "owed" }]} />"#;
        let rows = r#"[{"who":"Kim","due":"2026-11-01","price":700,"status":"Cancelled","owed":350},{"who":"Patel","due":"2026-11-20","price":900,"status":"Booked","owed":0},{"who":"Avery","due":"2026-11-28","price":3200,"status":"Booked","owed":2240}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let t = totals(src, rows, today);
        assert_eq!(t[0].1, "2");
        assert_eq!(t[1].1, "$2,240.00");
    }

    #[test]
    fn paid_or_quoted_rows_owe_nothing() {
        let rows = r#"[{"name":"Linda","price":480,"paid":300,"status":"Paid"},{"name":"Dave","price":640,"status":"Quote"},{"name":"Tom","price":320,"status":"Booked"}]"#;
        let out: Value = serde_json::from_str(&fill(SRC, rows).unwrap()).unwrap();
        assert_eq!(out[0]["owed"], 0);
        assert_eq!(out[1]["owed"], 0);
        assert_eq!(out[2]["owed"], 320);
        assert!(!is_owed_key("depositPaid"));
        // Review 69: ticked Paid, but only $40 of $140 came in.
        let part = r#"[{"name":"Hendersons","price":140,"paid":40,"isPaid":true}]"#;
        let out: Value = serde_json::from_str(&fill(SRC, part).unwrap()).unwrap();
        assert_eq!(out[0]["owed"], 100);
        let pkg = r#"[{"name":"Noah","price":70,"status":"Package"}]"#;
        let out: Value = serde_json::from_str(&fill(SRC, pkg).unwrap()).unwrap();
        assert_eq!(out[0]["owed"], 0);
        assert!(is_owed_key("balanceOwed"));
    }

    #[test]
    fn conditions_and_checkboxes_work_out_like_the_app() {
        let src = r#"fields={[{key:"client"},{key:"deposit",label:"Deposit",type:"money"},{key:"final_price",label:"Final price",type:"money"},{key:"final_paid",label:"Final paid",type:"checkbox"},{key:"owed",label:"Balance owed",type:"money",compute:(r)=>r.final_paid ? 0 : Math.max(0, r.final_price - r.deposit)},{key:"note",compute:(r)=>r.final_price > 500 && !r.final_paid ? "Big" : ''}]}"#;
        let rows = r#"[{"client":"Jake","deposit":200,"final_price":950,"final_paid":false},{"client":"Sam","deposit":100,"final_price":""},{"client":"Lee","deposit":50,"final_price":180,"final_paid":true}]"#;
        let out: Value = serde_json::from_str(&fill(src, rows).unwrap()).unwrap();
        assert_eq!(out[0]["owed"], 750);
        assert_eq!(out[0]["note"], "Big");
        // No final price yet: blank, as the app shows it.
        assert_eq!(out[1]["owed"], "");
        assert_eq!(out[2]["owed"], 0);
        // Anything outside the slice it understands is left alone.
        let odd = r#"fields={[{key:"x",compute:(r)=>r.items.map(i=>i.p)}]}"#;
        assert!(fill(odd, r#"[{"items":[]}]"#).is_none());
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

    #[test]
    fn a_session_booked_for_later_stores_nothing_owed_yet() {
        // Review 97: Ben's Thursday session was stored as balanceOwed 70, and a widget summing
        // that field said he owed $70 while the app said $0.
        let src = r#"<Tracker storageKey="sessions" fields={[{ key: "client", label: "Client", type: "text" },{ key: "date", label: "Date", type: "date" },{ key: "type", label: "Type", type: "select", options: ["Single session", "Pack session"] },{ key: "price", label: "Price", type: "money", compute: (r) => (r.type === "Single session" ? 70 : "") },{ key: "amountPaid", label: "Amount paid", type: "money" },{ key: "datePaid", label: "Date paid", type: "date" },{ key: "status", label: "Status", type: "select", options: ["Booked", "Done"] },{ key: "balanceOwed", label: "Balance owed", type: "money", compute: (r) => Math.max(0, Number(r.price || 0) - Number(r.amountPaid || 0)) },{ key: "profit", label: "Profit", type: "money", compute: (r) => Number(r.price || 0) }]} />"#;
        let rows = r#"[{"client":"Ben","date":"2026-12-10","type":"Single session","status":"Booked","price":70,"balanceOwed":70,"profit":70},{"client":"Chloe","date":"2026-12-07","type":"Single session","status":"Done","price":70,"balanceOwed":70,"profit":70}]"#;
        let out: Value =
            serde_json::from_str(&blank_future_visits(src, rows, "2026-12-08").unwrap()).unwrap();
        assert_eq!(out[0]["balanceOwed"], "");
        assert_eq!(out[0]["profit"], "");
        assert_eq!(out[1]["balanceOwed"], 70, "a past session still owes");
        // A cake order picked up later owes its balance now.
        let order = src
            .replace("\"Date\"", "\"Pickup date\"")
            .replace("key: \"date\"", "key: \"pickup\"");
        let orows = rows.replace("\"date\"", "\"pickup\"");
        assert!(blank_future_visits(&order, &orows, "2026-12-08").is_none());
    }

    #[test]
    fn a_painters_balance_is_owed_once_the_job_is_done() {
        // Review 98: "Owed $5,005" when only the Morrisons' finished kitchen ($1,680) was owed;
        // Lena's job is next Monday and Tom Akers' trim has no day yet.
        let src = r#"<Tracker storageKey="jobs" fields={[{key:"customer",label:"Customer"},{key:"jobDate",label:"Job date",type:"date"},{key:"status",type:"select",options:["Quote","Booked","Done"]},{key:"quoteTotal",label:"Quote total",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"datePaid",label:"Date paid",type:"date"},{key:"balanceOwed",label:"Balance owed",type:"money",compute:(r)=>Math.max(0, Number(r.quoteTotal||0) - Number(r.deposit||0))}]} totals={[{label:"Owed",sum:"balanceOwed"}]} />"#;
        let rows = r#"[{"customer":"Tom Akers","status":"Booked","quoteTotal":3800,"deposit":1140,"datePaid":"2026-12-08","balanceOwed":2660},{"customer":"Lena Fox","jobDate":"2026-12-14","status":"Booked","quoteTotal":950,"deposit":285,"datePaid":"2026-12-08","balanceOwed":665},{"customer":"Morrisons","jobDate":"2026-12-07","status":"Done","quoteTotal":2400,"deposit":720,"datePaid":"2026-12-02","balanceOwed":1680}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$1,680.00");
        let out: Value =
            serde_json::from_str(&blank_future_visits(src, rows, "2026-12-08").unwrap()).unwrap();
        assert_eq!(out[0]["balanceOwed"], "", "accepted, no day yet");
        assert_eq!(out[1]["balanceOwed"], "", "next Monday");
        assert_eq!(out[2]["balanceOwed"], 1680, "done");
    }

    #[test]
    fn an_amount_paid_that_holds_the_deposit_is_counted_once() {
        // Review 99: amountPaid already included the deposit (balance = total − amountPaid),
        // and "Taken in" added the deposit again: $1,012 for $597.
        let src = r#"<Tracker storageKey="orders" fields={[{key:"customer"},{key:"pickupDate",label:"Pickup date",type:"date"},{key:"totalPrice",label:"Total price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"amountPaid",label:"Amount paid",type:"money"},{key:"balanceOwed",label:"Balance owed",type:"money",compute:(r)=>Math.max(0, Number(r.totalPrice||0) - Number(r.amountPaid||0))}]} totals={[{label:"Taken in",sum:"amountPaid"}]} />"#;
        let rows = r#"[{"customer":"Ana","pickupDate":"2026-12-07","totalPrice":72,"deposit":0,"amountPaid":72},{"customer":"Grace","pickupDate":"2026-12-12","totalPrice":200,"deposit":90,"amountPaid":200},{"customer":"Okafors","pickupDate":"2026-12-19","totalPrice":650,"deposit":325,"amountPaid":325}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$597.00");
        // A balance that takes both off keeps counting both.
        let both = src.replace(
            "Number(r.totalPrice||0) - Number(r.amountPaid||0)",
            "Number(r.totalPrice||0) - Number(r.deposit||0) - Number(r.amountPaid||0)",
        );
        let rows2 = r#"[{"customer":"Grace","pickupDate":"2026-12-12","totalPrice":200,"deposit":90,"amountPaid":110}]"#;
        assert_eq!(totals(&both, rows2, today)[0].1, "$200.00");
    }

    #[test]
    fn supplies_tick_when_their_cost_is_logged() {
        let src = r#"<Tracker fields={[{key:"customer"},{key:"ingredientsCost",label:"Ingredients cost",type:"money"},{key:"suppliesBought",label:"Supplies bought",type:"checkbox"}]} />"#;
        let before = r#"[{"id":"a","customer":"Grace","suppliesBought":false}]"#;
        let after =
            r#"[{"id":"a","customer":"Grace","ingredientsCost":42,"suppliesBought":false}]"#;
        let out: Value =
            serde_json::from_str(&tick_supplies(src, Some(before), after).unwrap()).unwrap();
        assert_eq!(out[0]["suppliesBought"], true);
        // Unticked by hand later, with the cost already there: left as they set it.
        assert!(tick_supplies(src, Some(after), after).is_none());
    }
}

/// A selling fee worked out from the asking price, or one rule for every platform in an app
/// that sells on several (review 115: Depop's 3.3% + $0.45 of the list price on Poshmark sales,
/// and on items that never sold). The reason, or None.
pub fn fee_rule_problem(source: &str) -> Option<String> {
    let keys: Vec<String> = objects_after(source, "fields")
        .iter()
        .filter_map(|f| quoted_after(f, "key"))
        .collect();
    let is_day = |k: &str| {
        let k = k.to_lowercase();
        k.contains("date") || k.ends_with("on") || k.ends_with("at") || k.contains("day")
    };
    let sold = keys.iter().find(|k| {
        let l = k.to_lowercase();
        (l.contains("sold") || l.contains("sale")) && !is_day(k) && !l.contains("fee")
    });
    let asking = keys.iter().find(|k| {
        let l = k.to_lowercase();
        (l.contains("list") || l.contains("asking")) && !is_day(k)
    });
    let platform = keys.iter().find(|k| {
        let l = k.to_lowercase();
        l.contains("platform") || l.contains("site") || l.contains("marketplace")
    });
    let lower = source.to_lowercase();
    let sites: Vec<&str> = [
        "depop", "poshmark", "ebay", "etsy", "mercari", "stockx", "grailed", "whatnot", "vinted",
    ]
    .into_iter()
    .filter(|s| lower.contains(s))
    .collect();
    let reads = |c: &Calc, k: &str| {
        let r = format!("{}.{k}", c.arg);
        c.body.match_indices(&r).any(|(at, _)| {
            !c.body[at + r.len()..]
                .chars()
                .next()
                .is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
        })
    };
    for c in calcs(source) {
        let k = c.key.to_lowercase();
        if !(k.contains("fee") || k.contains("commission")) {
            continue;
        }
        if let (Some(sold), Some(asking)) = (sold, asking) {
            if reads(&c, asking) && !reads(&c, sold) {
                return Some(format!(
                    "Not saved: {} is worked out from {asking}, but a platform charges its fee on the sale. Work it out from {sold}, and only on rows that sold (e.g. ({a}) => {a}.{sold} ? {a}.{sold} * 0.033 + 0.45 : 0).",
                    c.key,
                    a = c.arg
                ));
            }
        }
        if let Some(platform) = platform {
            if sites.len() >= 2 && !reads(&c, platform) {
                return Some(format!(
                    "Not saved: {} charge different fees, but {} uses one rule for every row. Pick the rule by {}.{platform} (e.g. {}.{platform} === \"Poshmark\" ? … : …), using each platform's rule they gave.",
                    sites.join(" and "),
                    c.key,
                    c.arg,
                    c.arg
                ));
            }
        }
    }
    None
}

#[cfg(test)]
mod fee_rule_tests {
    use super::{
        fee_rule_problem, no_status_field, owed_skips_deposit, owed_zero_when_unpaid,
        tick_in_money_field,
    };

    #[test]
    fn a_fee_follows_the_sale_and_each_platform() {
        let head = r#"<Tracker storageKey="items" fields={[{key:"item",label:"Item"},{key:"platform",label:"Platform",type:"select",options:["Depop","Poshmark"]},{key:"list_price",label:"List price",type:"money"},{key:"sold_price",label:"Sold price",type:"money"},"#;
        let wrong = format!(
            r#"{head}{{key:"fee",label:"Fee",type:"money",compute:(r) => r.list_price * 0.033 + 0.45}}]}} />"#
        );
        let why = fee_rule_problem(&wrong).unwrap();
        assert!(why.contains("sold_price"), "{why}");
        let one_rule = format!(
            r#"{head}{{key:"fee",label:"Fee",type:"money",compute:(r) => r.sold_price ? r.sold_price * 0.033 + 0.45 : 0}}]}} />"#
        );
        let why = fee_rule_problem(&one_rule).unwrap();
        assert!(why.contains("depop and poshmark"), "{why}");
        let right = format!(
            r#"{head}{{key:"fee",label:"Fee",type:"money",compute:(r) => !r.sold_price ? 0 : r.platform === "Poshmark" ? (r.sold_price < 15 ? 2.95 : r.sold_price * 0.2) : r.sold_price * 0.033 + 0.45}}]}} />"#
        );
        assert!(fee_rule_problem(&right).is_none());
    }

    #[test]
    fn a_photographers_owed_reads_the_price_and_every_payment() {
        use super::*;
        // Review 158's Bookings app, as built.
        let built = r#"<Tracker storageKey="bookings" fields={[{key:"type",label:"Type",type:"select",options:["Portrait","Wedding half-day","Wedding full-day"]},{key:"client",label:"Client",required:true,type:"text"},{key:"shoot_date",label:"Shoot date",type:"date"},{key:"deposit_received",label:"Deposit received",type:"money"},{key:"deposit_receivedOn",label:"Deposit paid on",type:"date"},{key:"balance_due",label:"Balance due",type:"money",compute:(r)=>r.type==="Wedding half-day"?1800:r.type==="Wedding full-day"?2800:0},{key:"balance_unpaid",label:"Balance unpaid",type:"money",compute:(r)=>Math.max(0,r.balance_due-(r.balancePaid||0))},{key:"balancePaid",label:"Balance paid",type:"money"},{key:"balancePaidOn",label:"Balance paid on",type:"date"}]} totals={[{label:"Taken in",sum:"deposit_received"},{label:"Owed",sum:"balance_due",tone:"accent"},{label:"Balance unpaid",sum:"balance_unpaid",tone:"accent"}]} />"#;
        assert!(fixed_amount_by_choice(built)
            .unwrap()
            .contains("1800, 2800"));
        assert!(owed_total_skips_payments(built)
            .unwrap()
            .contains("balance_unpaid"));
        assert!(money_in_total_misses_payments(built)
            .unwrap()
            .contains("balancePaid"));
        // Owed from a price field, and money in adding every payment, pass.
        let good = r#"<Tracker storageKey="bookings" fields={[{key:"type",label:"Type",type:"select",options:["Portrait","Wedding"]},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"balancePaid",label:"Balance paid",type:"money"},{key:"takenIn",label:"Taken in",type:"money",compute:(r)=>(r.deposit||0)+(r.balancePaid||0)},{key:"owed",label:"Owed",type:"money",compute:(r)=>Math.max(0,(r.price||0)-(r.deposit||0)-(r.balancePaid||0))}]} totals={[{label:"Taken in",sum:"takenIn"},{label:"Owed",sum:"owed"}]} />"#;
        assert_eq!(fixed_amount_by_choice(good), None);
        assert_eq!(owed_total_skips_payments(good), None);
        assert_eq!(money_in_total_misses_payments(good), None);
    }

    #[test]
    fn a_photographers_bookings_keep_each_payments_day() {
        use super::*;
        // Review 154: the balance ignored the deposit, and no payment had a day.
        let bad = r#"export default function B() { return <Tracker storageKey="bookings" fields={[{key:"client",label:"Client",type:"text"},{key:"shootDate",label:"Shoot date",type:"date"},{key:"price",label:"Price",type:"money"},{key:"depositPaid",label:"Deposit paid",type:"money"},{key:"balancePaid",label:"Balance paid",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.status !== "Delivered" && r.status !== "Shot" ? Math.max(0, (r.price || 0) - (r.balancePaid || 0)) : 0},{key:"status",label:"Status",type:"select",options:["Inquiry","Booked","Shot","Delivered"]}]} totals={[{label:"Balance paid",sum:"owed"},{label:"Balance owed"}]} />; }"#;
        assert!(balance_formula_problem(bad)
            .unwrap()
            .contains("never takes off the deposit"));
        let no_day = payment_without_day(bad).unwrap();
        assert!(
            no_day.contains("depositPaidOn") && no_day.contains("balancePaidOn"),
            "{no_day}"
        );
        assert!(paid_total_sums_owed(bad).is_some());
        assert!(count_as_money(bad).unwrap().contains("Balance owed"));
        let shot_zero = r#"<Tracker fields={[{key:"client"},{key:"price",label:"Price",type:"money"},{key:"depositPaid",label:"Deposit paid",type:"money"},{key:"balancePaid",label:"Balance paid",type:"money"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.status === "Shot" ? 0 : Math.max(0, (r.price || 0) - (r.depositPaid || 0) - (r.balancePaid || 0))},{key:"status",type:"select",options:["Inquiry","Booked","Shot"]}]} />"#;
        assert!(balance_formula_problem(shot_zero).is_some());
        let good = r#"export default function B() { return <Tracker storageKey="bookings" fields={[{key:"client",label:"Client",type:"text"},{key:"shootDate",label:"Shoot date",type:"date"},{key:"price",label:"Price",type:"money"},{key:"depositPaid",label:"Deposit paid",type:"money"},{key:"depositPaidOn",label:"Deposit paid on",type:"date"},{key:"balancePaid",label:"Balance paid",type:"money"},{key:"balancePaidOn",label:"Balance paid on",type:"date"},{key:"owed",label:"Owed",type:"money",compute:(r)=>r.status === "Inquiry" ? 0 : Math.max(0, (r.price || 0) - (r.depositPaid || 0) - (r.balancePaid || 0))},{key:"status",label:"Status",type:"select",options:["Inquiry","Booked","Shot","Delivered"]}]} totals={[{label:"Owed",sum:"owed"},{label:"Balances paid",sum:"balancePaid"}]} />; }"#;
        assert_eq!(balance_formula_problem(good), None);
        assert_eq!(payment_without_day(good), None);
        assert_eq!(paid_total_sums_owed(good), None);
        // Review 155: a deposit and its day, but nowhere to record the balance being paid.
        let no_rest = r#"<Tracker fields={[{key:"client",label:"Client"},{key:"date",label:"Date",type:"date"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"depositOn",label:"Deposit paid on",type:"date"},{key:"balanceDue",label:"Balance due",type:"money"},{key:"status",type:"select",options:["Inquiry","Booked","Shot","Delivered"]}]} />"#;
        assert!(payment_without_day(no_rest)
            .unwrap()
            .contains("balancePaidOn"));
        // Review 156: money taken in this month summed by the shoot's month.
        let by_shoot = r#"<Tracker fields={[{key:"client"},{key:"price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"shootDate",type:"date"}]} totals={[{label:"Taken in this month", sum:"price", where:{shootDate: {inThisMonth:true}}},{label:"Owed",sum:"owed"}]} />"#;
        assert!(period_money_in_total(by_shoot)
            .unwrap()
            .contains("Taken in this month"));
        assert_eq!(period_money_in_total(good), None);
        // Review 157: a "Balance due date", a Paid tick, and Owed summing the date.
        let r157 = r#"<Tracker fields={[{key:"client",label:"Client"},{key:"shootDate",label:"Shoot date",type:"date"},{key:"total",label:"Total price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"depositPaid",label:"Deposit paid on",type:"date"},{key:"paid",label:"Paid",type:"checkbox"},{key:"balanceDue",label:"Balance due date",type:"date"}]} totals={[{label:"Owed",sum:"balanceDue"},{label:"Taken in",sum:"total",where:{paid:true}}]} />"#;
        assert!(total_on_missing_field(r157)
            .unwrap()
            .contains("which is a date"));
        assert!(no_owed_field(r157).is_some());
        assert!(payment_without_day(r157).unwrap().contains("balancePaid"));
        let rows = r#"[{"client":"Nguyens","shootDate":"2027-01-09","price":3800,"depositPaid":1000,"depositPaidOn":"2026-12-11","status":"Booked"},{"client":"Priya & Leo","shootDate":"2026-12-19","price":2400,"depositPaid":600,"depositPaidOn":"2026-10-02","balancePaid":1800,"balancePaidOn":"2026-12-11","status":"Booked"}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        let s = period_sums(good, rows, today).unwrap();
        assert!(s.contains("this month (December) $2,800.00"), "{s}");
        // A payment saved without its day gets today's.
        let before = r#"[{"id":"a","client":"Priya & Leo","price":2400,"depositPaid":600,"depositPaidOn":"2026-10-02"}]"#;
        let after = r#"[{"id":"a","client":"Priya & Leo","price":2400,"depositPaid":600,"depositPaidOn":"2026-10-02","balancePaid":1800}]"#;
        let out = payment_days(good, Some(before), after, "2026-12-11").unwrap();
        assert!(out.contains(r#""balancePaidOn":"2026-12-11""#), "{out}");
        assert!(out.contains(r#""depositPaidOn":"2026-10-02""#), "{out}");
    }

    #[test]
    fn a_where_naming_this_month_is_not_a_value() {
        use super::*;
        let src = r#"<Tracker fields={[{key:"date",type:"date"},{key:"what"},{key:"amount",type:"money"}]} totals={[{label:"Spent this month",sum:"amount",where:{ date: { inThisMonth: true } }}]} />"#;
        let rows = r#"[{"date":"2026-12-08","what":"lens","amount":449},{"date":"2026-12-11","what":"Lightroom","amount":23}]"#;
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        assert_eq!(totals(src, rows, today)[0].1, "$472.00");
    }
    #[test]
    fn owed_takes_off_every_payment() {
        let skips = r#"<Tracker storageKey="bookings" fields={[{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"balancePaid",label:"Balance paid",type:"money"},{key:"balancePaidOn",label:"Balance paid on",type:"date"},{ key: "balanceDue", label: "Balance due", type: "money", compute: (r) => r.price !== "" && r.deposit !== "" ? r.price - r.deposit : "" }]} totals={[{label:"Owed",sum:"balanceDue"}]} />"#;
        let why = crate::appcalc::owed_calc_skips_payments(skips).unwrap();
        assert!(why.contains("\"balancePaid\""), "{why}");
        let good = skips.replace(
            "r.price - r.deposit",
            "r.price - r.deposit - (r.balancePaid||0)",
        );
        assert_eq!(crate::appcalc::owed_calc_skips_payments(&good), None);
        let through = r#"<Tracker fields={[{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Paid",type:"money"},{key:"takenIn",label:"Taken in",type:"money",compute:(r)=>(r.paid||0)+(r.deposit||0)},{key:"owed",label:"Owed",type:"money",compute:(r)=>Math.max(0, Number(r.price||0) - Number(r.takenIn||0))}]} />"#;
        assert_eq!(crate::appcalc::owed_calc_skips_payments(through), None);
    }
    #[test]
    fn taken_in_never_sums_the_price() {
        let bad = r#"<Tracker fields={[{key:"client",label:"Client"},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"balancePaid",label:"Balance paid",type:"money"}]} totals={[{ label: "Taken in", sum: "price", tone: "good", where: { status: "Booked" } }]} />"#;
        let why = crate::appcalc::money_in_total_sums_price(bad).unwrap();
        assert!(why.contains("(r.deposit||0)+(r.balancePaid||0)"), "{why}");
        let ok = bad.replace(r#"sum: "price""#, r#"sum: "deposit""#);
        assert_eq!(crate::appcalc::money_in_total_sums_price(&ok), None);
    }
    #[test]
    fn review_166_booking_app_problems_are_refused() {
        let src = r#"<Tracker storageKey="bookings" fields={[{key:"client",label:"Client",required:true},{key:"type",label:"Type",type:"select",options:["Portrait","Wedding"]},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"shootDate",label:"Shoot date",type:"date"},{key:"depositOn",label:"Deposit paid on",type:"date"},{key:"paid",label:"Paid",type:"money"},{key:"paidOn",label:"Paid on",type:"date"},{key:"owed",label:"Owed",type:"money",compute:(r)=>Math.max(0, r.price - r.paid)}]} />"#;
        assert!(no_status_field(src).is_some());
        assert!(owed_skips_deposit(src).unwrap().contains("deposit"));
        let row = serde_json::json!({"client": "Priya & Leo", "paid": true});
        assert!(tick_in_money_field(src, row.as_object().unwrap()).is_some());
        let row = serde_json::json!({"client": "Priya & Leo", "paid": 1800});
        assert!(tick_in_money_field(src, row.as_object().unwrap()).is_none());
        let fixed = src
            .replace(r#"{key:"price""#, r#"{key:"status",label:"Status",type:"select",options:["Inquiry","Booked","Done","Cancelled"]},{key:"price""#)
            .replace("r.price - r.paid", "r.price - r.deposit - r.paid");
        assert!(no_status_field(&fixed).is_none());
        assert!(owed_skips_deposit(&fixed).is_none());
        let incl = src.replace(r#"label:"Paid","#, r#"label:"Paid (incl. deposit)","#);
        assert!(owed_skips_deposit(&incl).is_none());
        let costs = r#"<Tracker storageKey="costs" fields={[{key:"date",label:"Date",type:"date"},{key:"amount",label:"Amount",type:"money"}]} />"#;
        assert!(no_status_field(costs).is_none());
    }
    #[test]
    fn review_167_blank_payment_still_owes() {
        let src = r#"<Tracker storageKey="bookings" fields={[{key:"client",label:"Client"},{key:"status",label:"Status",type:"select",options:["Inquiry","Booked"]},{key:"price",label:"Price",type:"money"},{key:"deposit",label:"Deposit",type:"money"},{key:"amountPaid",label:"Amount paid",type:"money"},{key:"shootDate",label:"Shoot date",type:"date"},{key:"balanceOwed",label:"Balance owed",type:"money",compute:(r)=> r.price !== "" && r.amountPaid !== "" ? r.price - r.deposit - r.amountPaid : 0}]} />"#;
        assert!(owed_zero_when_unpaid(src).is_some());
        let good = src.replace(
            r#"r.price !== "" && r.amountPaid !== "" ? r.price - r.deposit - r.amountPaid : 0"#,
            "Math.max(0, Number(r.price||0) - Number(r.deposit||0) - Number(r.amountPaid||0))",
        );
        assert!(owed_zero_when_unpaid(&good).is_none());
    }
}

#[cfg(test)]
mod review175_tests {
    const BOOKINGS: &str = r##"import { Tracker } from "@kestrel/widget-sdk";
export default function Bookings() {
  return (
    <Tracker
      storageKey="bookings"
      title="Bookings"
      itemName="booking"
      filterBy="status"
      fields={[
        { key: "client", label: "Client", required: true },
        { key: "type", label: "Type", type: "select", options: ["Portrait", "Wedding"] },
        { key: "price", label: "Price", type: "money" },
        { key: "deposit", label: "Deposit", type: "money" },
        { key: "depositOn", label: "Deposit paid on", type: "date" },
        { key: "balancePaid", label: "Balance paid", type: "money" },
        { key: "balancePaidOn", label: "Balance paid on", type: "date" },
        { key: "balanceDue", label: "Balance Due", type: "date" },
        { key: "balanceDueDate", label: "Balance Due Date", type: "date" },
        { key: "status", label: "Status", type: "select", options: ["Inquiry", "Booked", "Shot", "Delivered"] },
        { key: "notes", label: "Notes", type: "note" },
        {
          key: "balanceOwed",
          label: "Owed",
          type: "money",
          compute: (r) =>
            Number(r.price) - Number(r.deposit || 0) - Number(r.balancePaid || 0)
        }
      ]}
      totals={[{ label: "Owed", sum: "balanceOwed", tone: "accent"}]}
    />
  );
}

"##;

    #[test]
    fn the_review_175_bookings_app_needs_a_date() {
        assert!(super::no_date_field(BOOKINGS).is_some());
        let why = super::same_date_twice(BOOKINGS).unwrap();
        assert!(why.contains("balanceDueDate"), "{why}");
        let one = BOOKINGS.replace(
            r#"        { key: "balanceDueDate", label: "Balance Due Date", type: "date" },
"#,
            "",
        );
        assert_eq!(super::same_date_twice(&one), None);
        // Paid on / due on are different days.
        assert_eq!(
            super::same_date_twice(
                r#"fields:[{key:"depositOn",label:"Deposit paid on",type:"date"},{key:"balancePaidOn",label:"Balance paid on",type:"date"}]"#
            ),
            None
        );
    }

    #[test]
    fn a_number_in_a_date_field_is_refused() {
        let row = serde_json::json!({"client":"Sam","balanceDue":350});
        assert!(super::not_a_date(BOOKINGS, row.as_object().unwrap()).is_some());
        let ok = serde_json::json!({"client":"Sam","balanceDue":"2026-12-14"});
        assert_eq!(super::not_a_date(BOOKINGS, ok.as_object().unwrap()), None);
    }
}

#[cfg(test)]
mod review173_tests {
    #[test]
    fn taken_in_that_adds_the_price_is_refused() {
        let bad = r#"fields:[{key:"price",type:"money"},{key:"deposit",type:"money"},{key:"paid",type:"money"},{key:"takenIn",label:"Taken in",type:"money",compute:(r)=>Number(r.price||0)+(r.deposit||0)+(r.paid||0)}]"#;
        assert!(super::paid_calc_adds_price(bad).is_some());
        let good = r#"fields:[{key:"price",type:"money"},{key:"deposit",type:"money"},{key:"paid",type:"money"},{key:"takenIn",label:"Taken in",type:"money",compute:(r)=>Number(r.deposit||0)+Number(r.paid||0)},{key:"owed",type:"money",compute:(r)=>Math.max(0,Number(r.price||0)-Number(r.deposit||0)-Number(r.paid||0))}]"#;
        assert_eq!(super::paid_calc_adds_price(good), None);
    }

    #[test]
    fn a_booking_list_dated_only_by_its_due_date_needs_a_date() {
        let src = r#"fields:[{key:"client",label:"Client"},{key:"status",label:"Status",type:"select",options:["Inquiry","Booked"]},{key:"dueDate",label:"Balance due",type:"date"},{key:"depositOn",label:"Deposit paid on",type:"date"}]"#;
        assert!(super::no_date_field(src).is_some());
        let ok = src.replace(
            r#"{key:"client",label:"Client"}"#,
            r#"{key:"client",label:"Client"},{key:"shootDate",label:"Shoot date",type:"date"}"#,
        );
        assert_eq!(super::no_date_field(&ok), None);
        // The day it was booked isn't the day of the shoot (review 177).
        let booked = src.replace(
            r#"{key:"client",label:"Client"}"#,
            r#"{key:"client",label:"Client"},{key:"dateBooked",label:"Date booked",type:"date"}"#,
        );
        assert!(super::no_date_field(&booked).is_some());
    }

    #[test]
    fn a_balance_due_after_the_event_is_refused() {
        let src = r#"fields:[{key:"client"},{key:"shootDate",label:"Shoot date",type:"date"},{key:"dueDate",label:"Balance due",type:"date"},{key:"depositOn",type:"date"}]"#;
        let row = serde_json::json!({"client":"The Nguyens","shootDate":"2027-01-09","dueDate":"2027-01-26"});
        let why = super::due_after_event(src, row.as_object().unwrap()).unwrap();
        assert!(why.contains("2026-12-26"), "{why}");
        let ok = serde_json::json!({"client":"The Nguyens","shootDate":"2027-01-09","dueDate":"2026-12-26"});
        assert_eq!(super::due_after_event(src, ok.as_object().unwrap()), None);
    }
}

#[cfg(test)]
mod compute_self_tests {
    #[test]
    fn a_field_that_adds_itself_is_refused() {
        let src = r#"fields:[{key:"deposit",label:"Deposit",type:"money"},{key:"paid",label:"Total paid",type:"money",compute:(r)=>Number(r.deposit||0)+Number(r.paid||0)}]"#;
        let why = super::compute_reads_itself(src).expect("refused");
        assert!(why.contains("\"paid\""));
    }

    #[test]
    fn other_fields_and_longer_names_pass() {
        let src = r#"fields:[{key:"paid",label:"Paid",type:"money"},{key:"paidTotal",label:"Total paid",type:"money",compute:(r)=>Number(r.deposit||0)+Number(r.paid||0)},{key:"owed",label:"Owed",type:"money",compute:(r)=>Math.max(0,Number(r.price||0)-Number(r.paidTotal||0))}]"#;
        assert_eq!(super::compute_reads_itself(src), None);
    }
}

#[cfg(test)]
mod total_filter_tests {
    use super::total_filtered_wrongly;

    #[test]
    fn spent_by_category_and_owed_by_status_are_refused() {
        // Review 171.
        let spent = r#"<Tracker fields={[{key:"amount",label:"Amount",type:"money"}]} totals={[{label:"Spent this month",sum:"amount",where:{category:["Subscriptions","Materials","Software"]}}]} />"#;
        assert!(total_filtered_wrongly(spent).is_some());
        let owed =
            r#"<Tracker totals={[{label:"Owed",sum:"balanceDue",where:{status:"Booked"}}]} />"#;
        assert!(total_filtered_wrongly(owed).is_some());
        let fine = r#"<Tracker totals={[{label:"Spent this month",sum:"amount",where:{date:{inThisMonth:true}}},{label:"Owed",sum:"balanceDue"}]} />"#;
        assert!(total_filtered_wrongly(fine).is_none());
    }

    #[test]
    fn a_total_can_be_taken_out_of_the_list() {
        let src = r#"export default { fields: [{key:"price",label:"Price",type:"money"}], totals: [{label:"Profit", sum:"profit"}, {label:"Sold", count:true}] }"#;
        use super::without_total;
        let out = without_total(src, "Profit").unwrap();
        assert!(!out.contains("Profit"));
        assert!(out.contains(r#"totals: [{label:"Sold", count:true}]"#));
        let last = without_total(src, "Sold").unwrap();
        assert!(last.contains(r#"totals: [{label:"Profit", sum:"profit"}]"#));
        assert!(without_total(src, "Owed").is_none());
    }
}
