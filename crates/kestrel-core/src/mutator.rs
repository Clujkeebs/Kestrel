//! Live Mutation Engine (core half). Generated widgets are validated here,
//! stored with a full snapshot of what they replaced, and can be reverted in
//! one step. Rendering happens in a sandboxed iframe in the shell; this module
//! is the first line of defence (static checks), the sandbox is the second.

use crate::realms::{now_ms, RealmError, RealmStore};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

pub const MAX_SOURCE: usize = 64 * 1024;
const ALLOWED_IMPORTS: &[&str] = &["react", "@kestrel/widget-sdk"];

/// Tokens a widget never needs and a hostile one would want.
const FORBIDDEN: &[(&str, &str)] = &[
    ("eval(", "eval"),
    ("Function(", "the Function constructor"),
    ("import(", "dynamic import"),
    ("require(", "require"),
    ("fetch(", "network access (use the widget SDK)"),
    ("XMLHttpRequest", "network access"),
    ("WebSocket", "network access"),
    ("EventSource", "network access"),
    ("sendBeacon", "network access"),
    ("__TAURI", "Tauri internals"),
    ("window.parent", "the parent window"),
    ("window.top", "the top window"),
    ("parent.postMessage", "the parent window"),
    ("top.location", "navigation"),
    ("document.cookie", "cookies"),
    ("localStorage", "storage"),
    ("sessionStorage", "storage"),
    ("indexedDB", "storage"),
    ("importScripts", "script loading"),
    ("<script", "script tags"),
    ("dangerouslySetInnerHTML", "raw HTML"),
    ("innerHTML", "raw HTML"),
    ("javascript:", "javascript: URLs"),
];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    pub name: String,
    pub source: String,
    pub prompt: String,
    pub version: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Mutation {
    pub id: i64,
    pub widget: String,
    /// created | updated | removed
    pub action: String,
    pub prompt: String,
    pub status: String,
    pub created_at: i64,
}

/// One change with both sides of its source, for the history viewer.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MutationDetail {
    pub mutation: Mutation,
    pub before: Option<String>,
    pub after: Option<String>,
}

pub fn validate_name(name: &str) -> Result<(), RealmError> {
    let ok = !name.is_empty()
        && name.len() <= 40
        && name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric());
    if ok {
        Ok(())
    } else {
        Err(RealmError::Invalid(
            "Widget names are PascalCase letters and digits, up to 40 (e.g. ProfitToday).".into(),
        ))
    }
}

/// The name people (and models) write, made into a valid one: "TCG Inventory" -> "TCGInventory",
/// "habit tracker" -> "HabitTracker". `None` when nothing usable is left (no letters first).
pub fn pascal_name(raw: &str) -> Option<String> {
    if validate_name(raw).is_ok() {
        return Some(raw.to_string());
    }
    let mut out = String::new();
    for word in raw.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut cs = word.chars();
        if let Some(first) = cs.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(cs);
        }
    }
    let out: String = out.chars().take(40).collect();
    validate_name(&out).ok().map(|_| out)
}

/// Parse the source as TSX (what the sandbox runs) and check it the way a browser would:
/// syntax errors and names declared twice. Catches the mistakes that would otherwise
/// only show up as a blank window, and says where, so the agent can fix them in the
/// same turn.
pub fn check_syntax(source: &str) -> Result<(), RealmError> {
    use oxc_allocator::Allocator;
    use oxc_parser::Parser;
    use oxc_semantic::SemanticBuilder;
    use oxc_span::SourceType;
    let alloc = Allocator::default();
    let ret = Parser::new(&alloc, source, SourceType::tsx()).parse();
    let errors = if ret.errors.is_empty() {
        SemanticBuilder::new()
            .with_check_syntax_error(true)
            .build(&ret.program)
            .errors
    } else {
        ret.errors
    };
    let Some(e) = errors.first() else {
        return Ok(());
    };
    let at = e
        .labels
        .as_ref()
        .and_then(|l| l.last())
        .map(|l| l.offset())
        .unwrap_or(0)
        .min(source.len());
    let line = source[..at].matches('\n').count() + 1;
    let text = source.lines().nth(line - 1).unwrap_or("").trim();
    let text: String = text.chars().take(80).collect();
    // The line before too: the mistake is often there (live check: three tries at line 17
    // `<ItemRow …` when the open bracket on line 16 was the problem).
    let before = match line {
        1 => String::new(),
        n => {
            let prev = source.lines().nth(n - 2).unwrap_or("").trim();
            if prev.is_empty() {
                String::new()
            } else {
                format!(
                    ", after line {}: `{}`",
                    n - 1,
                    prev.chars().take(80).collect::<String>()
                )
            }
        }
    };
    // Live check: three tries at `<FigureRow … value={count: n} />` with the same reply. A
    // prop holds one value; say so instead of repeating the bracket advice.
    let hint = if e.message.contains("found `:`") && text.contains('<') && text.contains("={") {
        " A prop holds one value: write value={toShip.length} count, never value={count: …} or {label: …} inside a tag."
    } else {
        ""
    };
    Err(RealmError::Invalid(format!(
        "This code won't run: {} (line {line}: `{text}`{before}).{hint} Check that every ( {{ [ opened on those lines is closed, and that a list is {{rows.map((r) => (<ItemRow … />))}}. Fix it and try again.",
        e.message
    )))
}

/// Names every widget and app has in scope without importing them (the widget host's prelude:
/// every SDK export and the common React hooks). `sdkNames.test.ts` keeps this in step.
const SDK_NAMES: &[&str] = &[
    "setState",
    "post",
    "useRealm",
    "useAccent",
    "useClock24",
    "useReducedMotion",
    "useAgentStats",
    "useTokenRoi",
    "useClock",
    "openApp",
    "askKestrel",
    "initStorage",
    "receiveAppData",
    "useAppData",
    "useAppTotals",
    "totalsText",
    "replaceStorage",
    "useAppStorage",
    "WidgetCard",
    "WidgetLabel",
    "money",
    "unescapeText",
    "rowLabel",
    "shortDate",
    "today",
    "daysUntil",
    "inThisWeek",
    "moneyTotal",
    "weekRange",
    "moneyIn",
    "moneyOut",
    "isPeriodWord",
    "periodOfTotal",
    "monthName",
    "paidDay",
    "inThisMonth",
    "timeText",
    "dueWithin",
    "useList",
    "App",
    "Section",
    "Row",
    "Field",
    "Input",
    "TextArea",
    "Select",
    "Button",
    "Tabs",
    "Stat",
    "words",
    "notRealmOwned",
    "noteRepeatsTitle",
    "WidgetTitle",
    "Figure",
    "FigureRow",
    "ItemRow",
    "FigureRows",
    "ItemRows",
    "Stats",
    "Badge",
    "Empty",
    "offLabel",
    "owesNothingShown",
    "settledRow",
    "billedField",
    "unbilled",
    "paidFields",
    "isOwedKey",
    "isCancelled",
    "owesNothing",
    "plainName",
    "minutesOf",
    "countLike",
    "plainHyphens",
    "startChoice",
    "openOption",
    "optionText",
    "sameValue",
    "Tracker",
    "useState",
    "useEffect",
    "useMemo",
    "useRef",
    "useCallback",
];

/// A name the code reads but never defines, imports or gets from the browser: it crashes on
/// first render (review 132: "Fields is not defined", review 131: "ms is not defined").
pub fn undefined_name(source: &str) -> Option<String> {
    use oxc_allocator::Allocator;
    use oxc_parser::Parser;
    use oxc_semantic::SemanticBuilder;
    use oxc_span::SourceType;
    const GLOBALS: &[&str] = &[
        "Math",
        "Date",
        "JSON",
        "Number",
        "String",
        "Array",
        "Object",
        "Boolean",
        "Intl",
        "Promise",
        "Map",
        "Set",
        "Symbol",
        "Error",
        "RegExp",
        "Infinity",
        "NaN",
        "BigInt",
        "URL",
        "URLSearchParams",
        "WeakMap",
        "WeakSet",
        "Reflect",
        "Proxy",
        "TypeError",
        "RangeError",
        "SyntaxError",
        "AbortController",
        "Blob",
        "File",
        "FormData",
        "Response",
        "Request",
        "Headers",
        "TextEncoder",
        "TextDecoder",
        "Uint8Array",
        "Float32Array",
        "Float64Array",
        "Int32Array",
        "ArrayBuffer",
        "DataView",
        "IntersectionObserver",
        "ResizeObserver",
        "MutationObserver",
        "Notification",
        "Image",
        "Audio",
        "Event",
        "CustomEvent",
        "KeyboardEvent",
        "MouseEvent",
        "HTMLElement",
        "HTMLInputElement",
        "Node",
        "Element",
        "DOMParser",
        "React",
        "window",
        "document",
        "console",
        "navigator",
        "location",
        "setTimeout",
        "setInterval",
        "clearTimeout",
        "clearInterval",
        "requestAnimationFrame",
        "cancelAnimationFrame",
        "parseInt",
        "parseFloat",
        "isNaN",
        "isFinite",
        "fetch",
        "localStorage",
        "sessionStorage",
        "alert",
        "confirm",
        "prompt",
        "globalThis",
        "undefined",
        "queueMicrotask",
        "structuredClone",
        "encodeURIComponent",
        "decodeURIComponent",
        "encodeURI",
        "decodeURI",
        "atob",
        "btoa",
        "performance",
        "crypto",
        "self",
        "getComputedStyle",
        "matchMedia",
        "arguments",
        "history",
        "screen",
        "innerWidth",
        "innerHeight",
        "addEventListener",
        "removeEventListener",
        "Function",
        "eval",
    ];
    let alloc = Allocator::default();
    let ret = Parser::new(&alloc, source, SourceType::tsx()).parse();
    if !ret.errors.is_empty() {
        return None;
    }
    let sem = SemanticBuilder::new().build(&ret.program).semantic;
    let scoping = sem.scoping();
    let mut names: Vec<&str> = scoping
        .root_unresolved_references()
        .iter()
        .filter(|(name, ids)| {
            !GLOBALS.contains(name)
                && !SDK_NAMES.contains(name)
                && ids
                    .iter()
                    .any(|id| scoping.get_reference(*id).flags().is_value())
        })
        .map(|(name, _)| *name)
        .collect();
    names.sort_unstable();
    names.first().map(|n| n.to_string())
}

/// A Kestrel helper's name declared again and read inside its own declaration
/// (`const weekRange = weekRange()`, review 136): it crashes with "Cannot access 'weekRange'
/// before initialization" the moment the widget opens.
#[allow(clippy::let_and_return)]
pub fn shadows_sdk_name(source: &str) -> Option<String> {
    use oxc_allocator::Allocator;
    use oxc_parser::Parser;
    use oxc_semantic::SemanticBuilder;
    use oxc_span::{GetSpan, SourceType};
    let alloc = Allocator::default();
    let ret = Parser::new(&alloc, source, SourceType::tsx()).parse();
    if !ret.errors.is_empty() {
        return None;
    }
    let sem = SemanticBuilder::new().build(&ret.program).semantic;
    let scoping = sem.scoping();
    let found = scoping.symbol_ids().find_map(|id| {
        let name = scoping.symbol_name(id);
        if !SDK_NAMES.contains(&name) || scoping.symbol_flags(id).is_import() {
            return None;
        }
        let decl = sem.symbol_declaration(id).span();
        scoping
            .get_resolved_reference_ids(id)
            .iter()
            .any(|r| {
                let at = sem
                    .nodes()
                    .get_node(scoping.get_reference(*r).node_id())
                    .span();
                at.start >= decl.start && at.end <= decl.end
            })
            .then(|| name.to_string())
    });
    found
}

/// Every `import … from "x"` / `export … from "x"` in the module: (specifier, is a bare
/// side-effect import). `None` if the code doesn't parse.
fn module_specifiers(source: &str) -> Option<Vec<(String, bool)>> {
    use oxc_allocator::Allocator;
    use oxc_ast::ast::Statement;
    use oxc_parser::Parser;
    use oxc_span::SourceType;
    let alloc = Allocator::default();
    let ret = Parser::new(&alloc, source, SourceType::tsx()).parse();
    if !ret.errors.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for st in &ret.program.body {
        match st {
            Statement::ImportDeclaration(d) => out.push((
                d.source.value.to_string(),
                d.specifiers.as_ref().is_none_or(|s| s.is_empty()),
            )),
            Statement::ExportNamedDeclaration(d) => {
                if let Some(src) = &d.source {
                    out.push((src.value.to_string(), false));
                }
            }
            Statement::ExportAllDeclaration(d) => out.push((d.source.value.to_string(), false)),
            _ => {}
        }
    }
    Some(out)
}

/// Static safety checks. Returns a human-readable reason on rejection.
/// `today().getDay()` and the like: the SDK's today() is text, so a Date method on it throws.
fn date_method_on_today(source: &str) -> Option<String> {
    // `const now = today(); now.getFullYear()` breaks the same way as `today().getFullYear()`.
    let mut names: Vec<String> = Vec::new();
    for kw in ["const ", "let ", "var "] {
        let mut r = source;
        while let Some(at) = r.find(kw) {
            r = &r[at + kw.len()..];
            let name: String = r
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
                .collect();
            let tail = r[name.len()..].trim_start();
            if !name.is_empty()
                && tail
                    .strip_prefix('=')
                    .is_some_and(|t| t.trim_start().starts_with("today()"))
            {
                names.push(name);
            }
        }
    }
    let is_date_method = |name: &str| {
        name.starts_with("get")
            || name.starts_with("set")
            || matches!(
                name,
                "toISOString"
                    | "toDateString"
                    | "toTimeString"
                    | "toLocaleDateString"
                    | "toLocaleTimeString"
                    | "valueOf"
            )
    };
    for n in &names {
        let pat = format!("{n}.");
        let mut r = source;
        while let Some(at) = r.find(&pat) {
            let before = r[..at].chars().next_back();
            r = &r[at + pat.len()..];
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$' || c == '.') {
                continue;
            }
            let m: String = r
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if is_date_method(&m) {
                return Some(format!("{m}()"));
            }
        }
    }
    let mut rest = source;
    while let Some(at) = rest.find("today()") {
        // Only the SDK's own today(), not someone's `isToday()`.
        let before = rest[..at].chars().next_back();
        let after = rest[at + 7..].trim_start();
        rest = &rest[at + 7..];
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$') {
            continue;
        }
        if let Some(m) = after.strip_prefix('.') {
            let name: String = m
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if name.starts_with("get")
                || name.starts_with("set")
                || matches!(
                    name.as_str(),
                    "toISOString"
                        | "toDateString"
                        | "toTimeString"
                        | "toLocaleDateString"
                        | "toLocaleTimeString"
                        | "valueOf"
                )
            {
                return Some(format!("{name}()"));
            }
        }
    }
    None
}

pub fn validate_source(source: &str) -> Result<(), RealmError> {
    if source.trim().is_empty() || source.len() > MAX_SOURCE {
        return Err(RealmError::Invalid(format!(
            "Widget source must be 1 byte to {} KB.",
            MAX_SOURCE / 1024
        )));
    }
    for (tok, what) in FORBIDDEN {
        if source.contains(tok) {
            return Err(RealmError::Invalid(format!(
                "Widgets can't use {what} (found `{tok}`). Use the widget SDK instead."
            )));
        }
    }
    // Every import must come from an allowed module (read from the parsed code, so it
    // doesn't matter how the source is laid out across lines).
    // (Code that doesn't parse is reported by check_syntax with the line.)
    if let Some(mods) = module_specifiers(source) {
        {
            for (module, side_effect) in mods {
                if side_effect {
                    return Err(RealmError::Invalid(
                        "Side-effect imports aren't allowed in widgets.".into(),
                    ));
                }
                if !ALLOWED_IMPORTS.contains(&module.as_str()) {
                    return Err(RealmError::Invalid(format!(
                        "Widgets may only import from {}; found `{module}`.",
                        ALLOWED_IMPORTS.join(" and ")
                    )));
                }
            }
        }
    }
    if let Some(m) = date_method_on_today(source) {
        return Err(RealmError::Invalid(format!(
            "today() is a \"YYYY-MM-DD\" text, not a Date, so `today().{m}` breaks the widget. Use new Date() for the weekday or time, and daysUntil(d) / dueWithin(d, days) to compare dates."
        )));
    }
    // `new Date().toISOString().slice(0, 10)` is the date in UTC: in the evening it's already
    // tomorrow, and a "today" box goes empty.
    let squashed: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    if [
        "toISOString().slice(0,10)",
        "toISOString().substring(0,10)",
        "toISOString().split(\"T\")",
        "toISOString().split('T')",
        "toISOString().substr(0,10)",
    ]
    .iter()
    .any(|p| squashed.contains(p))
    {
        return Err(RealmError::Invalid(
            "toISOString() gives the date in UTC, which is already tomorrow in the evening. Use today() for today's date (\"YYYY-MM-DD\", the device's own day).".into(),
        ));
    }
    if let Some(name) = shadows_sdk_name(source) {
        return Err(RealmError::Invalid(format!(
            "`{name}` is a Kestrel helper, so declaring a variable with that name and calling `{name}()` in it crashes (\"Cannot access '{name}' before initialization\"). Call `{name}()` directly, or name the variable something else (e.g. `const range = {name}()`)."
        )));
    }
    if let Some(name) = undefined_name(source) {
        return Err(RealmError::Invalid(format!(
            "`{name}` isn't defined anywhere: it would crash with \"{name} is not defined\" the moment it opens. Use only what the SDK lists (import it from @kestrel/widget-sdk) or define it in the code."
        )));
    }
    if !source.contains("export default") {
        return Err(RealmError::Invalid(
            "A widget must `export default` its React component.".into(),
        ));
    }
    Ok(())
}

impl RealmStore {
    /// What a widget shows right now, reported by the device that rendered it. Words only,
    /// capped; nothing is stored for a widget that doesn't exist.
    pub fn set_widget_text(&self, name: &str, text: &str) -> Result<(), RealmError> {
        let text: String = text.chars().take(2000).collect();
        self.db().execute(
            "INSERT INTO widget_text (name, text, at) SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM widgets WHERE name=?1)
             ON CONFLICT(name) DO UPDATE SET text=excluded.text, at=excluded.at",
            rusqlite::params![name, text, crate::realms::now_ms()],
        )?;
        Ok(())
    }

    /// The last text a device reported for a widget, and when (ms).
    pub fn widget_text(&self, name: &str) -> Option<(String, i64)> {
        self.db()
            .query_row(
                "SELECT text, at FROM widget_text WHERE name=?1",
                [name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
    }

    pub fn widgets(&self) -> Result<Vec<Widget>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT name, source, prompt, version, updated_at FROM widgets ORDER BY updated_at",
        )?;
        let v = st
            .query_map([], |r| {
                Ok(Widget {
                    name: r.get(0)?,
                    source: r.get(1)?,
                    prompt: r.get(2)?,
                    version: r.get(3)?,
                    updated_at: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Create or replace a widget. The previous source is snapshotted first.
    pub fn apply_widget(
        &self,
        name: &str,
        source: &str,
        prompt: &str,
    ) -> Result<Widget, RealmError> {
        validate_name(name)?;
        validate_source(source)?;
        check_syntax(source)?;
        let prompt: String = prompt.chars().take(2000).collect();
        let mut db = self.db();
        let tx = db.transaction()?;
        let before: Option<String> = tx
            .query_row("SELECT source FROM widgets WHERE name=?1", [name], |r| {
                r.get(0)
            })
            .optional()?;
        let count: i64 = tx.query_row("SELECT COUNT(*) FROM widgets", [], |r| r.get(0))?;
        if before.is_none() && count >= 24 {
            return Err(RealmError::Invalid(
                "The desktop holds up to 24 generated widgets — remove one first.".into(),
            ));
        }
        tx.execute(
            "INSERT INTO mutation_snapshots (widget, before_source, after_source, prompt, created_at) VALUES (?1,?2,?3,?4,?5)",
            params![name, before, source, prompt, now_ms()],
        )?;
        tx.execute(
            "INSERT INTO widgets (name, source, prompt, version, updated_at) VALUES (?1,?2,?3,1,?4)
             ON CONFLICT(name) DO UPDATE SET source=excluded.source, prompt=excluded.prompt, version=version+1, updated_at=excluded.updated_at",
            params![name, source, prompt, now_ms()],
        )?;
        let w = tx.query_row(
            "SELECT name, source, prompt, version, updated_at FROM widgets WHERE name=?1",
            [name],
            |r| {
                Ok(Widget {
                    name: r.get(0)?,
                    source: r.get(1)?,
                    prompt: r.get(2)?,
                    version: r.get(3)?,
                    updated_at: r.get(4)?,
                })
            },
        )?;
        tx.commit()?;
        Ok(w)
    }

    /// Remove a widget (itself a revertible mutation).
    pub fn remove_widget(&self, name: &str) -> Result<(), RealmError> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let before: Option<String> = tx
            .query_row("SELECT source FROM widgets WHERE name=?1", [name], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(before) = before else {
            return Err(RealmError::NotFound(name.into()));
        };
        tx.execute(
            "INSERT INTO mutation_snapshots (widget, before_source, after_source, prompt, created_at) VALUES (?1,?2,NULL,'removed',?3)",
            params![name, before, now_ms()],
        )?;
        tx.execute("DELETE FROM widgets WHERE name=?1", [name])?;
        tx.commit()?;
        Ok(())
    }

    /// Undo the most recent applied mutation. Returns the affected widget name.
    pub fn revert_last_mutation(&self) -> Result<Option<String>, RealmError> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let last: Option<(i64, String, Option<String>)> = tx
            .query_row(
                "SELECT id, widget, before_source FROM mutation_snapshots WHERE status='applied' ORDER BY id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((id, name, before)) = last else {
            return Ok(None);
        };
        match before {
            Some(src) => {
                tx.execute(
                    "INSERT INTO widgets (name, source, prompt, version, updated_at) VALUES (?1,?2,'restored',1,?3)
                     ON CONFLICT(name) DO UPDATE SET source=excluded.source, version=version+1, updated_at=excluded.updated_at",
                    params![name, src, now_ms()],
                )?;
            }
            None => {
                tx.execute("DELETE FROM widgets WHERE name=?1", [&name])?;
            }
        }
        tx.execute(
            "UPDATE mutation_snapshots SET status='reverted' WHERE id=?1",
            [id],
        )?;
        tx.commit()?;
        Ok(Some(name))
    }

    pub fn mutation_detail(&self, id: i64) -> Result<MutationDetail, RealmError> {
        let (before, after): (Option<String>, Option<String>) = self
            .db()
            .query_row(
                "SELECT before_source, after_source FROM mutation_snapshots WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| RealmError::NotFound(format!("change #{id}")))?;
        let mutation = self
            .mutations(500)?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| RealmError::NotFound(format!("change #{id}")))?;
        Ok(MutationDetail {
            mutation,
            before,
            after,
        })
    }

    /// Put a widget back the way it was before change `id`. Recorded as a new
    /// change, so this undo is itself revertible.
    pub fn undo_mutation(&self, id: i64) -> Result<String, RealmError> {
        let d = self.mutation_detail(id)?;
        let name = d.mutation.widget.clone();
        let current: Option<String> = self
            .db()
            .query_row("SELECT source FROM widgets WHERE name=?1", [&name], |r| {
                r.get(0)
            })
            .optional()?;
        let prompt = format!("undo change #{id}");
        match (d.before, current) {
            (Some(src), Some(cur)) if src == cur => {
                return Err(RealmError::Invalid(format!(
                    "{name} already looks like it did before change #{id}."
                )))
            }
            (Some(src), _) => {
                self.apply_widget(&name, &src, &prompt)?;
            }
            (None, Some(_)) => {
                self.remove_widget(&name)?;
                let db = self.db();
                db.execute(
                    "UPDATE mutation_snapshots SET prompt=?1 WHERE id=(SELECT MAX(id) FROM mutation_snapshots)",
                    [&prompt],
                )?;
            }
            (None, None) => return Err(RealmError::Invalid(format!("{name} is already gone."))),
        }
        Ok(name)
    }

    /// Mark changes as undone, so a later undo goes further back instead of redoing them.
    pub fn mark_reverted(&self, ids: &[i64]) -> Result<(), RealmError> {
        let db = self.db();
        for id in ids {
            db.execute(
                "UPDATE mutation_snapshots SET status='reverted' WHERE id=?1",
                [id],
            )?;
        }
        Ok(())
    }

    pub fn mutations(&self, limit: u32) -> Result<Vec<Mutation>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, widget, before_source IS NULL, after_source IS NULL, prompt, status, created_at
             FROM mutation_snapshots ORDER BY id DESC LIMIT ?1",
        )?;
        let v = st
            .query_map([limit.min(500)], |r| {
                let created: bool = r.get(2)?;
                let removed: bool = r.get(3)?;
                Ok(Mutation {
                    id: r.get(0)?,
                    widget: r.get(1)?,
                    action: if removed {
                        "removed"
                    } else if created {
                        "created"
                    } else {
                        "updated"
                    }
                    .into(),
                    prompt: r.get(4)?,
                    status: r.get(5)?,
                    created_at: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_name_nothing_defines_is_caught() {
        // Review 132: the Costs app used <Fields>, which the SDK doesn't have.
        let bad =
            r#"export default function Costs() { return <App title="Costs"><Fields /></App>; }"#;
        assert_eq!(super::undefined_name(bad).as_deref(), Some("Fields"));
        // Review 131: `ms` read but never declared.
        let ms = r#"export default function P() { const t = useAppTotals("Jobs"); return <Stat label="Profit" value={ms(t.Profit)} />; }"#;
        assert_eq!(super::undefined_name(ms).as_deref(), Some("ms"));
        // SDK names and hooks come without importing; browser globals are fine; types too.
        let ok = r#"type Row = Record<string, unknown>; export default function W() { const [n] = useState(0); const rows: Row[] = useAppData("Jobs", "jobs", []); return <WidgetCard><Stat label="Jobs" value={String(rows.length + n + Math.round(Date.now() / 1e12))} /></WidgetCard>; }"#;
        assert_eq!(super::undefined_name(ok), None);
        assert!(super::validate_source(bad).is_err());
    }

    #[test]
    fn a_helper_name_declared_over_itself_is_caught() {
        let bad = r#"export default function W() { const weekRange = weekRange(); return <WidgetTitle note={weekRange}>This week</WidgetTitle>; }"#;
        assert_eq!(super::shadows_sdk_name(bad).as_deref(), Some("weekRange"));
        let ok = r#"export default function W() { const range = weekRange(); const money = (n) => "$" + n; return <WidgetTitle note={range}>{money(2)}</WidgetTitle>; }"#;
        assert_eq!(super::shadows_sdk_name(ok), None);
        let imported = r#"import { weekRange } from "@kestrel/widget-sdk"; export default function W() { return <b>{weekRange()}</b>; }"#;
        assert_eq!(super::shadows_sdk_name(imported), None);
    }

    #[test]
    fn imports_are_checked_however_the_code_is_laid_out() {
        let one_line = r#"import { Tracker } from "@kestrel/widget-sdk"; export default function A() { return <Tracker storageKey="x" title="X" fields={[]} />; }"#;
        validate_source(one_line).unwrap();
        let two = r#"import React from "react"; import { useClock } from "@kestrel/widget-sdk"; export default function A() { return null; }"#;
        validate_source(two).unwrap();
        let bad = r#"import { Tracker } from "@kestrel/widget-sdk"; import x from "fs"; export default function A() { return null; }"#;
        assert!(validate_source(bad)
            .unwrap_err()
            .to_string()
            .contains("`fs`"));
        assert!(validate_source(
            "import \"./evil\";\nexport default function A() { return null; }"
        )
        .is_err());
    }

    #[test]
    fn check_syntax_catches_what_would_crash_the_window() {
        let dup = "import { useState } from \"react\";\nexport default function A() {\n  const [name, setName] = useState(\"\");\n  const setName = 1;\n  return <p>{name}</p>;\n}\n";
        let e = check_syntax(dup).unwrap_err().to_string();
        assert!(e.contains("setName") && e.contains("line 4"), "{e}");
        assert!(e.contains("after line 3: `const [name, setName]"), "{e}");
        let broken = "export default function A() {\n  return <div>;\n}\n";
        assert!(check_syntax(broken)
            .unwrap_err()
            .to_string()
            .contains("won't run"));
        let ts = "import { useState } from \"react\";\ntype Row = { id: string };\nexport default function A() {\n  const [rows] = useState<Row[]>([]);\n  return <ul>{rows.map((r) => <li key={r.id}>{r.id}</li>)}</ul>;\n}\n";
        check_syntax(ts).unwrap();
        // A prop written as an object (live check: same error three times).
        let obj = "export default function A() {\n  const n = 0;\n  return <FigureRow label=\"To ship\" value={count: n} />;\n}\n";
        let e = check_syntax(obj).unwrap_err().to_string();
        assert!(e.contains("A prop holds one value"), "{e}");
        assert!(!check_syntax(broken)
            .unwrap_err()
            .to_string()
            .contains("A prop holds"));
    }

    #[test]
    fn every_built_in_widget_and_starter_app_passes_check_syntax() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/shell/src");
        let mut n = 0;
        for dir in ["widgets", "starters"] {
            for f in std::fs::read_dir(root.join(dir)).unwrap() {
                let p = f.unwrap().path();
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                if name.ends_with(".tsx") || name.ends_with(".tsx.txt") {
                    let src = std::fs::read_to_string(&p).unwrap();
                    check_syntax(&src).unwrap_or_else(|e| panic!("{name}: {e}"));
                    n += 1;
                }
            }
        }
        assert!(n >= 3, "found {n}");
    }

    use super::*;

    const GOOD: &str = r#"import { useState } from "react";
import { WidgetCard, useAccent } from "@kestrel/widget-sdk";

export default function ProfitToday() {
  const accent = useAccent();
  const [n] = useState(42);
  return <WidgetCard><div style={{ color: accent }}>${n}</div></WidgetCard>;
}
"#;

    #[test]
    fn history_detail_and_undo_any_change() {
        let s = RealmStore::in_memory().unwrap();
        let v2 = GOOD.replace("42", "7");
        s.apply_widget("ProfitToday", GOOD, "make it").unwrap();
        s.apply_widget("ProfitToday", &v2, "change number").unwrap();
        s.apply_widget("Other", GOOD, "another").unwrap();
        let hist = s.mutations(10).unwrap();
        let change = hist.iter().find(|m| m.prompt == "change number").unwrap();
        let d = s.mutation_detail(change.id).unwrap();
        assert_eq!(d.before.as_deref(), Some(GOOD));
        assert_eq!(d.after.as_deref(), Some(v2.as_str()));
        // Undo an older change without touching the newer one to another widget.
        s.undo_mutation(change.id).unwrap();
        let w = s.widgets().unwrap();
        assert_eq!(
            w.iter().find(|x| x.name == "ProfitToday").unwrap().source,
            GOOD
        );
        assert!(w.iter().any(|x| x.name == "Other"));
        assert!(
            s.undo_mutation(change.id).is_err(),
            "second undo is a no-op error"
        );
        // Undo a creation removes it; and the undo itself is revertible.
        let created = s
            .mutations(10)
            .unwrap()
            .into_iter()
            .find(|m| m.prompt == "another")
            .unwrap();
        s.undo_mutation(created.id).unwrap();
        assert!(!s.widgets().unwrap().iter().any(|x| x.name == "Other"));
        assert_eq!(
            s.mutations(1).unwrap()[0].prompt,
            format!("undo change #{}", created.id)
        );
        assert_eq!(s.revert_last_mutation().unwrap().as_deref(), Some("Other"));
        assert!(s.widgets().unwrap().iter().any(|x| x.name == "Other"));
    }

    #[test]
    fn accepts_a_well_behaved_widget() {
        validate_source(GOOD).unwrap();
        validate_name("ProfitToday").unwrap();
        assert_eq!(
            pascal_name("TCG Inventory").as_deref(),
            Some("TCGInventory")
        );
        assert_eq!(
            pascal_name("habit tracker").as_deref(),
            Some("HabitTracker")
        );
        assert_eq!(
            pascal_name("Card-Inventory 2").as_deref(),
            Some("CardInventory2")
        );
        assert_eq!(
            pascal_name("CardInventory").as_deref(),
            Some("CardInventory")
        );
        assert_eq!(pascal_name("9 lives"), None);
        assert_eq!(pascal_name("  "), None);
    }

    #[test]
    fn rejects_escapes_network_and_foreign_imports() {
        for bad in [
            "import x from 'lodash';\nexport default () => null",
            "import 'evil-polyfill';\nexport default () => null",
            "export default () => { fetch('https://x.y'); return null }",
            "export default () => { window.parent.postMessage(1,'*'); return null }",
            "export default () => { window.__TAURI_INTERNALS__.invoke('vault_status'); return null }",
            "export default () => { eval('1'); return null }",
            "export default () => { new Function('return 1')(); return null }",
            "export default () => { localStorage.x = 1; return null }",
            "export default () => <div dangerouslySetInnerHTML={{__html: x}} />",
            "const C = () => null;",
        ] {
            assert!(validate_source(bad).is_err(), "should reject: {bad}");
        }
        for name in ["", "lowercase", "Has Space", "Bad-Dash", "../Evil"] {
            assert!(validate_name(name).is_err(), "{name}");
        }
    }

    #[test]
    fn apply_update_remove_and_revert_round_trip() {
        let s = RealmStore::in_memory().unwrap();
        let v1 = s
            .apply_widget("ProfitToday", GOOD, "profit widget")
            .unwrap();
        assert_eq!(v1.version, 1);
        let v2_src = GOOD.replace("42", "43");
        assert_eq!(
            s.apply_widget("ProfitToday", &v2_src, "bump")
                .unwrap()
                .version,
            2
        );
        s.remove_widget("ProfitToday").unwrap();
        assert!(s.widgets().unwrap().is_empty());

        // Undo the removal → v2 is back.
        assert_eq!(
            s.revert_last_mutation().unwrap().as_deref(),
            Some("ProfitToday")
        );
        assert!(s.widgets().unwrap()[0].source.contains("43"));
        // Undo the update → v1 is back.
        s.revert_last_mutation().unwrap();
        assert!(s.widgets().unwrap()[0].source.contains("42"));
        // Undo the creation → gone.
        s.revert_last_mutation().unwrap();
        assert!(s.widgets().unwrap().is_empty());
        assert_eq!(
            s.revert_last_mutation().unwrap(),
            None,
            "nothing left to revert"
        );

        let history = s.mutations(10).unwrap();
        assert_eq!(history.len(), 3);
        assert!(history.iter().all(|m| m.status == "reverted"));
        assert_eq!(history[2].action, "created");
    }

    #[test]
    fn invalid_widgets_never_touch_the_db() {
        let s = RealmStore::in_memory().unwrap();
        assert!(s
            .apply_widget("Evil", "export default () => fetch('x')", "")
            .is_err());
        assert!(s.widgets().unwrap().is_empty());
        assert!(s.mutations(10).unwrap().is_empty());
    }

    #[test]
    fn utc_dates_are_caught() {
        let src = "export default function W(){ const d = new Date().toISOString().slice(0, 10); return d; }";
        assert!(super::validate_source(src)
            .unwrap_err()
            .to_string()
            .contains("today()"));
    }

    #[test]
    fn date_methods_on_today_text_are_caught() {
        assert_eq!(
            super::date_method_on_today("const d = today().getDay();").as_deref(),
            Some("getDay()")
        );
        assert!(
            super::date_method_on_today("const d = isToday().getDay(); today().slice(0, 4)")
                .is_none()
        );
        assert!(super::date_method_on_today("new Date(today()).getDay()").is_none());
        assert_eq!(
            super::date_method_on_today("const now = today();\nconst y = now.getFullYear();")
                .as_deref(),
            Some("getFullYear()")
        );
        assert!(super::date_method_on_today("const now = new Date(); now.getFullYear()").is_none());
    }
}
