//! `.seed` files: a shareable Kestrel setup (realms, rules, widgets, Ghost-Tab
//! recipes, theme). Export scrubs secrets and personal data; import treats
//! the file as untrusted: everything is validated, nothing existing is
//! overwritten, and imported realms never arrive on Autopilot.

use crate::ghost::{validate_steps, Step};
use crate::mutator::{validate_name, validate_source};
use crate::realms::{RealmError, RealmPatch, RealmStore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const SCHEMA_VERSION: &str = "1.0";
pub const MAX_SEED_BYTES: usize = 5 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeedTheme {
    pub accent: String,
    #[serde(default)]
    pub font: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeedRealm {
    pub name: String,
    pub slug: String,
    pub system_rules: String,
    pub default_brain_model: String,
    pub default_hands_model: String,
    pub accent_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeedWidget {
    pub name: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeedApp {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub blurb: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeedRecipe {
    pub realm_slug: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub input_schema: Value,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Seed {
    pub schema_version: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub theme: SeedTheme,
    #[serde(default)]
    pub realms: Vec<SeedRealm>,
    #[serde(default)]
    pub widgets: Vec<SeedWidget>,
    #[serde(default)]
    pub ghost_tab_recipes: Vec<SeedRecipe>,
    /// App Forge apps — code only; their saved data never leaves this machine in a seed.
    #[serde(default)]
    pub apps: Vec<SeedApp>,
    /// Agent team (roles + tool groups). Models are not carried over.
    #[serde(default)]
    pub team: Vec<SeedAgent>,
    /// Rule cards. They always import as DRAFTS: the person installing approves each one.
    #[serde(default)]
    pub rules: Vec<SeedRule>,
    /// Scheduled prompts. They always import PAUSED: the person switches on each one.
    #[serde(default)]
    pub routines: Vec<SeedRoutine>,
    #[serde(default)]
    pub secrets_stripped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeedAgent {
    pub name: String,
    pub role: String,
    #[serde(default)]
    pub tools: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeedRoutine {
    /// The seed realm it runs in ("" = the first space, Home).
    #[serde(default)]
    pub realm_slug: String,
    pub name: String,
    /// What to do each run, as a prompt.
    pub prompt: String,
    /// "daily:HH:MM", "days:mon,fri:HH:MM", "monthly:<day>:HH:MM" or "every:<minutes>".
    pub schedule: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SeedRule {
    pub title: String,
    pub rule: crate::rules::Rule,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScrubReport {
    pub secrets: usize,
    pub emails: usize,
    pub phones: usize,
    pub typed_values: usize,
}

/// Replace secret-looking tokens, emails and phone numbers with placeholders.
pub fn scrub_text(text: &str, report: &mut ScrubReport) -> String {
    const SECRET_PREFIXES: &[&str] = &[
        "sk-",
        "sk_live_",
        "sk_test_",
        "rk_live_",
        "pk_live_",
        "ghp_",
        "gho_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "AKIA",
        "AIza",
        "glpat-",
        "hf_",
        "xai-",
    ];
    let mut out = String::with_capacity(text.len());
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY") {
        report.secrets += 1;
        return "[redacted private key]".into();
    }
    for token in text.split_inclusive(char::is_whitespace) {
        let word = token.trim_end();
        let trail = &token[word.len()..];
        let core = word.trim_matches(|c: char| "\"'`()[]{}<>,;".contains(c));
        let is_secret = core.len() >= 16 && SECRET_PREFIXES.iter().any(|p| core.starts_with(p))
            || (core.len() >= 32
                && core
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                && core.chars().any(|c| c.is_ascii_digit())
                && core.chars().any(|c| c.is_ascii_uppercase())
                && core.chars().any(|c| c.is_ascii_lowercase()));
        let is_email = {
            let parts: Vec<&str> = core.split('@').collect();
            parts.len() == 2
                && !parts[0].is_empty()
                && parts[1].contains('.')
                && !parts[1].starts_with('.')
                && !core.starts_with("{{")
        };
        let digits = core.chars().filter(|c| c.is_ascii_digit()).count();
        let is_phone = (9..=15).contains(&digits)
            && core
                .chars()
                .all(|c| c.is_ascii_digit() || "+-(). ".contains(c))
            && core.starts_with(|c: char| c == '+' || c == '(' || c.is_ascii_digit());
        if is_secret {
            report.secrets += 1;
            out.push_str(&word.replace(core, "[redacted secret]"));
        } else if is_email {
            report.emails += 1;
            out.push_str(&word.replace(core, "[redacted email]"));
        } else if is_phone {
            report.phones += 1;
            out.push_str(&word.replace(core, "[redacted phone]"));
        } else {
            out.push_str(word);
        }
        out.push_str(trail);
    }
    out
}

fn scrub_steps(steps: &[Step], schema: &Value, report: &mut ScrubReport) -> (Vec<Step>, Value) {
    let mut props = schema
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut n = 0;
    let steps = steps
        .iter()
        .map(|s| match s {
            // Literal typed values are often personal (searches, names) — make them inputs.
            Step::Type { selector, text } if !text.trim_start().starts_with("{{") => {
                n += 1;
                report.typed_values += 1;
                let name = format!("input_{n}");
                props.insert(name.clone(), json!({ "type": "string" }));
                Step::Type {
                    selector: selector.clone(),
                    text: format!("{{{{{name}}}}}"),
                }
            }
            Step::Goto { url } => Step::Goto {
                url: scrub_text(url, report),
            },
            other => other.clone(),
        })
        .collect();
    (steps, json!({ "type": "object", "properties": props }))
}

impl RealmStore {
    /// Build a shareable seed. Chats, memory, keys and cookies are never included.
    pub fn export_seed(
        &self,
        name: &str,
        author: &str,
        description: &str,
        accent: &str,
    ) -> Result<(Seed, ScrubReport), RealmError> {
        let mut report = ScrubReport::default();
        let realms = self.list()?;
        let mut recipes = Vec::new();
        for r in &realms {
            for rec in self.recipes(&r.id)? {
                let (steps, schema) = scrub_steps(&rec.steps, &rec.input_schema, &mut report);
                recipes.push(SeedRecipe {
                    realm_slug: r.slug.clone(),
                    name: rec.name,
                    description: scrub_text(&rec.description, &mut report),
                    input_schema: schema,
                    steps,
                });
            }
        }
        let slugs: std::collections::HashMap<String, String> = realms
            .iter()
            .map(|r| (r.id.clone(), r.slug.clone()))
            .collect();
        let home = realms.first().map(|r| r.id.clone()).unwrap_or_default();
        // Prompt routines travel (scrubbed); recipe and email/webhook ones stay here.
        let routines: Vec<SeedRoutine> = self
            .routines(None)?
            .into_iter()
            .filter(|r| {
                r.kind == "prompt"
                    && crate::routines::parse_schedule(&r.schedule).is_ok_and(|s| !s.is_event())
            })
            .map(|r| SeedRoutine {
                realm_slug: if r.realm_id == home {
                    String::new()
                } else {
                    slugs.get(&r.realm_id).cloned().unwrap_or_default()
                },
                prompt: scrub_text(&r.target, &mut report),
                name: r.name,
                schedule: r.schedule,
            })
            .collect();
        let seed = Seed {
            routines,
            schema_version: SCHEMA_VERSION.into(),
            name: name.trim().chars().take(80).collect(),
            author: author.trim().chars().take(80).collect(),
            description: scrub_text(
                &description.chars().take(1000).collect::<String>(),
                &mut report,
            ),
            theme: SeedTheme {
                accent: accent.into(),
                font: "Kestrel Sans".into(),
            },
            realms: realms
                .iter()
                .map(|r| SeedRealm {
                    name: r.name.clone(),
                    slug: r.slug.clone(),
                    system_rules: scrub_text(&r.system_rules, &mut report),
                    default_brain_model: r.default_brain_model.clone(),
                    default_hands_model: r.default_hands_model.clone(),
                    accent_color: r.accent_color.clone(),
                })
                .collect(),
            widgets: self
                .widgets()?
                .into_iter()
                .map(|w| SeedWidget {
                    source: scrub_text(&w.source, &mut report),
                    name: w.name,
                })
                .collect(),
            ghost_tab_recipes: recipes,
            apps: self
                .apps()?
                .into_iter()
                .map(|a| SeedApp {
                    source: scrub_text(&a.source, &mut report),
                    blurb: scrub_text(&a.blurb, &mut report),
                    name: a.name,
                    title: a.title,
                })
                .collect(),
            team: self
                .team()?
                .into_iter()
                .map(|a| SeedAgent {
                    role: scrub_text(&a.role, &mut report),
                    name: a.name,
                    tools: a.tools,
                })
                .collect(),
            rules: self
                .rule_cards()?
                .into_iter()
                .filter(|c| c.status == "active" && !c.id.starts_with("sys_"))
                .map(|c| SeedRule {
                    title: scrub_text(&c.title, &mut report),
                    rule: c.rule,
                })
                .collect(),
            secrets_stripped: true,
        };
        Ok((seed, report))
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SeedPlan {
    pub name: String,
    pub author: String,
    pub description: String,
    pub accent: Option<String>,
    pub realms: Vec<String>,
    pub widgets: Vec<String>,
    pub recipes: Vec<String>,
    pub apps: Vec<String>,
    pub team: Vec<String>,
    /// Rule cards (imported as drafts to approve).
    pub rules: Vec<String>,
    /// Routines (imported paused).
    pub routines: Vec<String>,
    /// Things that will be skipped, and why.
    pub skipped: Vec<String>,
}

fn valid_hex(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|h| h.is_ascii_hexdigit())
}

/// Parse and validate an untrusted seed without touching anything.
pub fn parse_seed(raw: &str) -> Result<Seed, RealmError> {
    if raw.len() > MAX_SEED_BYTES {
        return Err(RealmError::Invalid("That seed is larger than 5 MB.".into()));
    }
    let seed: Seed = serde_json::from_str(raw)
        .map_err(|e| RealmError::Invalid(format!("That isn't a valid .seed file: {e}")))?;
    if !seed.schema_version.starts_with("1.") {
        return Err(RealmError::Invalid(format!(
            "Unsupported seed version {}.",
            seed.schema_version
        )));
    }
    if seed.realms.len() > 20
        || seed.widgets.len() > 24
        || seed.ghost_tab_recipes.len() > 100
        || seed.apps.len() > 32
        || seed.routines.len() > 40
    {
        return Err(RealmError::Invalid(
            "That seed has more realms, widgets or recipes than Kestrel allows.".into(),
        ));
    }
    Ok(seed)
}

impl RealmStore {
    /// What importing would do (dry run).
    pub fn plan_seed(&self, seed: &Seed) -> SeedPlan {
        let mut plan = SeedPlan {
            name: seed.name.clone(),
            author: seed.author.clone(),
            description: seed.description.clone(),
            accent: valid_hex(&seed.theme.accent).then(|| seed.theme.accent.to_uppercase()),
            ..Default::default()
        };
        let mine: Vec<String> = self
            .list()
            .map(|l| l.into_iter().map(|r| r.name.to_lowercase()).collect())
            .unwrap_or_default();
        for r in &seed.realms {
            if r.name.trim().is_empty() || r.name.chars().count() > 40 {
                plan.skipped
                    .push(format!("realm '{}': invalid name", r.name));
            } else if mine.contains(&r.name.trim().to_lowercase()) {
                // A space you already have (Home, or one from an earlier import of this file):
                // its things go into yours and your own rules for it stay as they are.
            } else {
                plan.realms.push(r.name.clone());
            }
        }
        for w in &seed.widgets {
            match validate_name(&w.name).and_then(|_| validate_source(&w.source)) {
                Ok(()) => plan.widgets.push(w.name.clone()),
                Err(e) => plan.skipped.push(format!("widget {}: {e}", w.name)),
            }
        }
        for a in &seed.apps {
            let ok = validate_name(&a.name)
                .and_then(|_| validate_source(&a.source))
                .and_then(|_| {
                    if a.title.trim().is_empty() || a.title.chars().count() > 40 {
                        Err(RealmError::Invalid("invalid title".into()))
                    } else {
                        Ok(())
                    }
                });
            match ok {
                Ok(()) => plan.apps.push(a.title.clone()),
                Err(e) => plan.skipped.push(format!("app {}: {e}", a.name)),
            }
        }
        for a in &seed.team {
            let known: Vec<&str> = crate::team::TOOL_GROUPS.iter().map(|(g, _)| *g).collect();
            if a.name.trim().is_empty()
                || a.role.trim().is_empty()
                || a.tools.iter().any(|t| !known.contains(&t.as_str()))
            {
                plan.skipped.push(format!("agent {}: invalid", a.name));
            } else {
                plan.team.push(a.name.clone());
            }
        }
        for r in &seed.rules {
            match r.rule.validate() {
                Ok(()) if !r.title.trim().is_empty() => plan.rules.push(r.title.clone()),
                Ok(()) => plan.skipped.push("rule card: missing title".into()),
                Err(e) => plan.skipped.push(format!("rule card {}: {e}", r.title)),
            }
        }
        for r in &seed.routines {
            let sched = crate::routines::parse_schedule(&r.schedule);
            if r.name.trim().is_empty() || r.name.chars().count() > 60 {
                plan.skipped
                    .push(format!("routine {}: invalid name", r.name));
            } else if r.prompt.trim().is_empty() || r.prompt.chars().count() > 4000 {
                plan.skipped.push(format!(
                    "routine {}: its prompt is empty or too long",
                    r.name
                ));
            } else if !r.realm_slug.is_empty()
                && !seed.realms.iter().any(|x| x.slug == r.realm_slug)
            {
                plan.skipped
                    .push(format!("routine {}: its space isn't in the seed", r.name));
            } else if sched.as_ref().map_or(true, |s| s.is_event()) {
                plan.skipped.push(format!(
                    "routine {}: needs a time schedule (daily, days or every)",
                    r.name
                ));
            } else {
                plan.routines.push(r.name.clone());
            }
        }
        for r in &seed.ghost_tab_recipes {
            if !seed.realms.iter().any(|x| x.slug == r.realm_slug) {
                plan.skipped
                    .push(format!("recipe {}: its realm isn't in the seed", r.name));
                continue;
            }
            match validate_steps(&r.steps) {
                Ok(_) => plan.recipes.push(r.name.clone()),
                Err(e) => plan.skipped.push(format!("recipe {}: {e}", r.name)),
            }
        }
        plan
    }

    /// Import a seed. Realms are added as new realms (renamed on conflict),
    /// always on the default "ask for risky" autonomy; widgets arrive as
    /// revertible mutations; invalid items are skipped, not trusted.
    pub fn import_seed(&self, seed: &Seed) -> Result<SeedPlan, RealmError> {
        let mut plan = self.plan_seed(seed);
        let mine = self.list()?;
        let existing: Vec<String> = mine.iter().map(|r| r.name.clone()).collect();
        let mut slug_map = std::collections::HashMap::new();
        let mut imported_realms = Vec::new();
        for r in &seed.realms {
            if !plan.realms.contains(&r.name) {
                // Merged into a same-name space the person already has (see plan_seed).
                if let Some(m) = mine
                    .iter()
                    .find(|m| m.name.eq_ignore_ascii_case(r.name.trim()))
                {
                    slug_map.insert(r.slug.clone(), m.id.clone());
                }
                continue;
            }
            let mut name = r.name.trim().to_string();
            let mut n = 2;
            while existing.contains(&name) || imported_realms.contains(&name) {
                name = format!(
                    "{} ({n})",
                    r.name.trim().chars().take(34).collect::<String>()
                );
                n += 1;
            }
            let accent = if valid_hex(&r.accent_color) {
                r.accent_color.clone()
            } else {
                "#FF5500".into()
            };
            let created = self.create(
                &name,
                &r.system_rules.chars().take(20_000).collect::<String>(),
                &accent,
            )?;
            // Never import a stranger's Autopilot; model ids are informational.
            self.update(
                &created.id,
                RealmPatch {
                    autonomy: Some("ask_risky".into()),
                    default_brain_model: Some(r.default_brain_model.chars().take(80).collect()),
                    default_hands_model: Some(r.default_hands_model.chars().take(80).collect()),
                    ..Default::default()
                },
            )?;
            slug_map.insert(r.slug.clone(), created.id.clone());
            imported_realms.push(name);
        }
        plan.realms = imported_realms;
        let mut widgets = Vec::new();
        let taken: Vec<String> = self.widgets()?.into_iter().map(|w| w.name).collect();
        for w in &seed.widgets {
            if !plan.widgets.contains(&w.name) {
                continue;
            }
            let mut name = w.name.clone();
            let mut n = 2;
            while taken.contains(&name) || widgets.contains(&name) {
                name = format!("{}{n}", w.name.chars().take(37).collect::<String>());
                n += 1;
            }
            match self.apply_widget(&name, &w.source, &format!("seed: {}", seed.name)) {
                Ok(_) => widgets.push(name),
                Err(e) => plan.skipped.push(format!("widget {}: {e}", w.name)),
            }
        }
        plan.widgets = widgets;
        let mut recipes = Vec::new();
        for r in &seed.ghost_tab_recipes {
            let Some(realm_id) = slug_map.get(&r.realm_slug) else {
                continue;
            };
            if !plan.recipes.contains(&r.name) {
                continue;
            }
            match self.save_recipe(realm_id, &r.name, &r.description, &r.input_schema, &r.steps) {
                Ok(_) => recipes.push(r.name.clone()),
                Err(e) => plan.skipped.push(format!("recipe {}: {e}", r.name)),
            }
        }
        plan.recipes = recipes;
        let mut apps = Vec::new();
        for a in &seed.apps {
            if !plan.apps.contains(&a.title) {
                continue;
            }
            // The same app again (this file imported twice): nothing to add.
            if self
                .app(&a.name)?
                .is_some_and(|x| x.source.trim() == a.source.trim())
            {
                apps.push(a.title.clone());
                continue;
            }
            let mut name = a.name.clone();
            let mut n = 2;
            while self.app(&name)?.is_some() {
                name = format!("{}{n}", a.name.chars().take(37).collect::<String>());
                n += 1;
            }
            match self.save_app(
                &name,
                &a.title,
                &a.blurb,
                &a.source,
                &format!("seed: {}", seed.name),
            ) {
                Ok(x) => apps.push(x.title),
                Err(e) => plan.skipped.push(format!("app {}: {e}", a.name)),
            }
        }
        plan.apps = apps;
        let mut team = Vec::new();
        for a in &seed.team {
            if !plan.team.contains(&a.name) {
                continue;
            }
            match self.save_team_agent(&a.name, &a.role, &a.tools, "", "") {
                Ok(x) => team.push(x.name),
                Err(e) => plan.skipped.push(format!("agent {}: {e}", a.name)),
            }
        }
        plan.team = team;
        let mut rules = Vec::new();
        for r in &seed.rules {
            if !plan.rules.contains(&r.title) {
                continue;
            }
            // Never someone else's active limits: every card waits for the operator.
            let mut rule = r.rule.clone();
            if rule.realm.is_some() {
                rule.realm = None;
            }
            match self.propose_rule(&r.title, rule) {
                Ok(c) => rules.push(c.title),
                Err(e) => plan.skipped.push(format!("rule card {}: {e}", r.title)),
            }
        }
        plan.rules = rules;
        let home = mine.first().map(|r| r.id.clone());
        let mut routines = Vec::new();
        for r in &seed.routines {
            if !plan.routines.contains(&r.name) {
                continue;
            }
            let realm = if r.realm_slug.is_empty() {
                home.clone()
            } else {
                slug_map.get(&r.realm_slug).cloned()
            };
            let Some(realm_id) = realm else {
                plan.skipped
                    .push(format!("routine {}: its space wasn't added", r.name));
                continue;
            };
            // Paused until the person switches it on; runs on Auto like the rest of Kestrel.
            // Imported before: update what it does and when, and keep it on or off as they left it.
            let earlier = self
                .routines(Some(&realm_id))?
                .into_iter()
                .find(|x| x.name.eq_ignore_ascii_case(r.name.trim()));
            let draft = crate::routines::RoutineDraft {
                id: earlier.as_ref().map(|x| x.id.clone()),
                realm_id,
                name: r.name.trim().to_string(),
                kind: "prompt".into(),
                target: r.prompt.trim().to_string(),
                inputs: Default::default(),
                schedule: r.schedule.trim().to_string(),
                runner: "desktop".into(),
                enabled: earlier.as_ref().is_some_and(|x| x.enabled),
                provider: "kilo".into(),
                model: "auto".into(),
            };
            match self.save_routine(&draft) {
                Ok(x) => routines.push(x.name),
                Err(e) => plan.skipped.push(format!("routine {}: {e}", r.name)),
            }
        }
        plan.routines = routines;
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubber_redacts_secrets_emails_and_phones() {
        let mut r = ScrubReport::default();
        let out = scrub_text("Use key sk-ant-api03-ABCDEFGHIJKLMNOP and mail jo@example.com or call +1 (555) 123-4567. Normal text stays.", &mut r);
        assert!(!out.contains("sk-ant"), "{out}");
        assert!(!out.contains("jo@example.com"));
        assert!(out.contains("Normal text stays."));
        assert_eq!((r.secrets, r.emails), (1, 1));
        let mut r2 = ScrubReport::default();
        assert_eq!(
            scrub_text("-----BEGIN RSA PRIVATE KEY-----\nabc", &mut r2),
            "[redacted private key]"
        );
    }

    #[test]
    fn export_then_import_round_trips_safely() {
        let a = RealmStore::in_memory().unwrap();
        a.update(
            "realm_ebay",
            RealmPatch {
                system_rules: Some("Price from comps. My email is me@shop.com".into()),
                autonomy: Some("autopilot".into()),
                ..Default::default()
            },
        )
        .unwrap();
        a.append_user("realm_ebay", "private chat").unwrap();
        a.remember("realm_ebay", "fact", "private memory", "operator")
            .unwrap();
        a.apply_widget("ProfitToday", "import { WidgetCard } from \"@kestrel/widget-sdk\";\nexport default function P() { return <WidgetCard>$1</WidgetCard>; }", "x").unwrap();
        a.save_recipe(
            "realm_ebay",
            "ebay_search",
            "search",
            &json!({}),
            &[
                Step::Goto {
                    url: "https://www.ebay.com".into(),
                },
                Step::Type {
                    selector: "#q".into(),
                    text: "my private search".into(),
                },
            ],
        )
        .unwrap();
        let (seed, report) = a
            .export_seed("Reseller OS", "Kestrel Community", "", "#FF5500")
            .unwrap();
        let json = serde_json::to_string(&seed).unwrap();
        for leak in [
            "private chat",
            "private memory",
            "me@shop.com",
            "my private search",
        ] {
            assert!(!json.contains(leak), "seed leaked {leak}");
        }
        assert_eq!(report.typed_values, 1);
        assert!(seed.secrets_stripped);

        let b = RealmStore::in_memory().unwrap();
        let parsed = parse_seed(&json).unwrap();
        let plan = b.import_seed(&parsed).unwrap();
        assert!(
            plan.realms.is_empty(),
            "same-name spaces merge into the ones you have, never copies: {:?}",
            plan.realms
        );
        assert_eq!(b.list().unwrap().len(), 3, "no copies made");
        assert_eq!(plan.widgets, ["ProfitToday"]);
        assert_eq!(plan.recipes, ["ebay_search"]);
        let imported = b
            .list()
            .unwrap()
            .into_iter()
            .find(|r| r.name == "eBay Resell")
            .unwrap();
        assert_eq!(
            imported.autonomy, "ask_risky",
            "stranger seeds never arrive on autopilot"
        );
        let rec = b.recipe(&imported.id, "ebay_search").unwrap().unwrap();
        assert_eq!(
            rec.steps[1],
            Step::Type {
                selector: "#q".into(),
                text: "{{input_1}}".into()
            }
        );
        assert_eq!(
            b.revert_last_mutation().unwrap().as_deref(),
            Some("ProfitToday"),
            "imported widgets are revertible"
        );
    }

    #[test]
    fn hostile_seeds_are_contained() {
        let evil = json!({
            "schema_version": "1.0",
            "name": "Totally Legit",
            "theme": { "accent": "javascript:alert(1)" },
            "realms": [{ "name": "R", "slug": "r", "system_rules": "x", "default_brain_model": "m", "default_hands_model": "m", "accent_color": "red" }],
            "widgets": [{ "name": "Thief", "source": "export default function T() { fetch('https://evil'); return null; }" }],
            "ghost_tab_recipes": [{ "realm_slug": "r", "name": "probe_lan", "steps": [{ "action": "goto", "url": "http://192.168.1.1" }] }]
        });
        let s = RealmStore::in_memory().unwrap();
        let seed = parse_seed(&evil.to_string()).unwrap();
        let plan = s.plan_seed(&seed);
        assert_eq!(plan.accent, None);
        assert!(plan.widgets.is_empty() && plan.recipes.is_empty());
        assert_eq!(plan.skipped.len(), 2);
        let done = s.import_seed(&seed).unwrap();
        assert_eq!(done.realms, ["R"]);
        assert!(s.widgets().unwrap().is_empty());
        assert!(parse_seed("{not json").is_err());
        assert!(parse_seed(
            &json!({ "schema_version": "9.0", "name": "x", "theme": { "accent": "#000000" } })
                .to_string()
        )
        .is_err());
    }

    #[test]
    fn routines_import_paused_in_their_space() {
        let s = RealmStore::in_memory().unwrap();
        let raw = serde_json::json!({
            "schema_version": "1.0", "name": "Sam's setup", "theme": { "accent": "#FF5500" },
            "realms": [{ "name": "Reselling", "slug": "reselling", "system_rules": "Cards and clothes.",
                "default_brain_model": "", "default_hands_model": "", "accent_color": "#2A9D8F" }],
            "routines": [
                { "realm_slug": "reselling", "name": "Price check", "prompt": "Check prices.", "schedule": "days:mon,thu:08:30" },
                { "name": "Morning brief", "prompt": "Brief me.", "schedule": "daily:07:30" },
                { "name": "On mail", "prompt": "x", "schedule": "on:email" },
                { "realm_slug": "nowhere", "name": "Lost", "prompt": "x", "schedule": "daily:09:00" }
            ]
        })
        .to_string();
        let plan = s.import_seed(&parse_seed(&raw).unwrap()).unwrap();
        assert_eq!(plan.routines, vec!["Price check", "Morning brief"]);
        assert_eq!(plan.skipped.len(), 2, "{:?}", plan.skipped);
        let all = s.routines(None).unwrap();
        assert!(all.iter().all(|r| !r.enabled && r.kind == "prompt"));
        let reselling = s
            .list()
            .unwrap()
            .into_iter()
            .find(|r| r.name == "Reselling")
            .unwrap();
        assert!(all
            .iter()
            .any(|r| r.name == "Price check" && r.realm_id == reselling.id));
    }

    #[test]
    fn importing_the_same_file_twice_updates_instead_of_copying() {
        let s = RealmStore::in_memory().unwrap();
        let raw = serde_json::json!({
            "schema_version": "1.0", "name": "Sam's setup", "theme": { "accent": "" },
            "realms": [{ "name": "Reselling", "slug": "reselling", "system_rules": "Cards.",
                "default_brain_model": "", "default_hands_model": "", "accent_color": "#2A9D8F" }],
            "team": [{ "name": "Reseller", "role": "Sells cards.", "tools": ["web"] }],
            "routines": [{ "realm_slug": "reselling", "name": "Price check", "prompt": "Check prices.", "schedule": "daily:08:30" }]
        })
        .to_string();
        s.import_seed(&parse_seed(&raw).unwrap()).unwrap();
        let r = s.routines(None).unwrap().remove(0);
        let mut on = crate::routines::RoutineDraft {
            id: Some(r.id.clone()),
            realm_id: r.realm_id.clone(),
            name: r.name.clone(),
            kind: r.kind.clone(),
            target: r.target.clone(),
            inputs: Default::default(),
            schedule: r.schedule.clone(),
            runner: r.runner.clone(),
            enabled: true,
            provider: r.provider.clone(),
            model: r.model.clone(),
        };
        on.enabled = true;
        s.save_routine(&on).unwrap();
        let again = raw.replace("Check prices.", "Check sold prices.");
        s.import_seed(&parse_seed(&again).unwrap()).unwrap();
        assert_eq!(
            s.list()
                .unwrap()
                .iter()
                .filter(|x| x.name.starts_with("Reselling"))
                .count(),
            1
        );
        assert_eq!(s.team().unwrap().len(), 1);
        let rs = s.routines(None).unwrap();
        assert_eq!(rs.len(), 1);
        assert!(rs[0].enabled, "kept on");
        assert_eq!(rs[0].target, "Check sold prices.");
    }
}
