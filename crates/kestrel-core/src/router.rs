//! Auto: the right model for each step, from the ones you've connected.
//!
//! Deterministic (no model call to decide): the request's words pick a job — quick chores,
//! writing, coding, research, thinking, or plain chat — and each step can change it (after a
//! web search the next step is research; building an app is coding). Each job has an ordered
//! wish list of models; the first one you have wins. Easy work goes to the free model, quick
//! writing to a fast one (Haiku), coding and planning to the strongest (Opus), research to
//! Gemini when you have it. The more you connect, the better the fit.

use crate::provider::Provider;
use crate::vault::Credential;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Quick,
    Write,
    Code,
    Research,
    Think,
    Chat,
}

impl Job {
    pub fn label(self) -> &'static str {
        match self {
            Job::Quick => "quick task",
            Job::Write => "writing",
            Job::Code => "coding",
            Job::Research => "research",
            Job::Think => "planning",
            Job::Chat => "chat",
        }
    }
}

fn has_any(t: &str, words: &[&str]) -> bool {
    words.iter().any(|w| {
        // Whole-word match for short cues ("pr", "git"), substring for phrases.
        if w.contains(' ') || w.len() > 4 {
            t.contains(w)
        } else {
            t.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w)
        }
    })
}

/// The job a request is, from its words.
pub fn job_for(request: &str) -> Job {
    let t = request.to_lowercase();
    const CODE: &[&str] = &[
        "code",
        "coding",
        "bug",
        "debug",
        "function",
        "script",
        "refactor",
        "compile",
        "stack trace",
        "typescript",
        "javascript",
        "python",
        "rust",
        "sql",
        "regex",
        "api",
        "endpoint",
        "unit test",
        "build an app",
        "build me an app",
        "make an app",
        "fix the build",
        "html",
        "css",
        "react",
    ];
    const RESEARCH: &[&str] = &[
        "research",
        "find out",
        "look up",
        "look into",
        "compare",
        "competitor",
        "market research",
        "market size",
        "sources",
        "studies",
        "reviews of",
        "what's the latest",
        "latest news",
        "trends",
        "best way to",
        "which is better",
        "who sells",
        "suppliers",
        "prices of",
        "how much does",
    ];
    const WRITE: &[&str] = &[
        "email",
        "e-mail",
        "reply to",
        "write a",
        "write an",
        "write me",
        "draft",
        "post",
        "caption",
        "description",
        "letter",
        "message to",
        "newsletter",
        "bio",
        "proofread",
        "rewrite",
        "reword",
        "tweet",
        "listing",
        "pitch",
    ];
    const THINK: &[&str] = &[
        "plan",
        "strategy",
        "analyze",
        "analyse",
        "decide",
        "pros and cons",
        "forecast",
        "budget",
        "should i",
        "think through",
        "figure out",
        "why is",
        "math",
        "calculate",
    ];
    const QUICK: &[&str] = &[
        "remind",
        "add a task",
        "add task",
        "to-do",
        "todo",
        "push",
        "commit",
        "git",
        "rename",
        "move",
        "open",
        "mark",
        "done",
        "timer",
        "turn on",
        "turn off",
        "delete",
        "what time",
        "quick",
        "list my",
        "show my",
    ];
    // Order matters: "write a script" is code, "research and write a post" is research.
    if has_any(&t, CODE) {
        Job::Code
    } else if has_any(&t, RESEARCH) {
        Job::Research
    } else if has_any(&t, WRITE) {
        Job::Write
    } else if has_any(&t, THINK) {
        Job::Think
    } else if has_any(&t, QUICK) || t.split_whitespace().count() <= 6 {
        Job::Quick
    } else {
        Job::Chat
    }
}

/// The job for the next step, given the tools the last step called.
pub fn step_job(request_job: Job, last_calls: &[String]) -> Job {
    let any = |names: &[&str]| last_calls.iter().any(|c| names.contains(&c.as_str()));
    if any(&[
        "web_search",
        "sold_prices",
        "browse",
        "run_ghost_tab",
        "search_email",
    ]) {
        // Reading what came back: research, unless the job is code (docs while coding).
        if request_job == Job::Code {
            Job::Code
        } else {
            Job::Research
        }
    } else if any(&["create_app", "create_widget", "run_command"]) {
        Job::Code
    } else {
        request_job
    }
}

/// One way to reach models: a provider you have a key for, and the models it offers.
pub struct Option_ {
    pub provider: Provider,
    pub cred: Credential,
    pub models: Vec<String>,
}

/// The models this turn may use, and what each step actually used (for exact costs).
pub struct Auto {
    pub job: Job,
    pub options: Vec<Option_>,
    pub used: Mutex<Vec<(Provider, String, crate::gateway::Usage)>>,
}

/// A wish: on this provider, a model whose id contains every `want` and none of `avoid`.
struct Wish(Provider, &'static [&'static str], &'static [&'static str]);

const NOT_SMALL: &[&str] = &[
    "mini", "nano", "flash", "lite", "haiku", "small", "preview", "audio", "image", "realtime",
    "embed", "tts", "vision",
];
const ODD: &[&str] = &[
    "audio",
    "image",
    "realtime",
    "embed",
    "tts",
    "search-preview",
    "transcribe",
];

fn wishes(job: Job) -> Vec<Wish> {
    use Provider::*;
    let free = Wish(Kilo, &[":free"], &[]);
    match job {
        Job::Quick => vec![
            free,
            Wish(Anthropic, &["claude-haiku-5"], &[]),
            Wish(Openrouter, &["anthropic/claude-haiku-5"], &[]),
            Wish(Openai, &["mini"], ODD),
            Wish(Xai, &["mini"], ODD),
        ],
        Job::Write => vec![
            Wish(Anthropic, &["claude-haiku-5"], &[]),
            Wish(Openrouter, &["anthropic/claude-haiku-5"], &[]),
            Wish(Openai, &["mini"], ODD),
            Wish(Xai, &["mini"], ODD),
            free,
        ],
        Job::Code => vec![
            Wish(Anthropic, &["claude-opus-5"], &[]),
            Wish(Openrouter, &["anthropic/claude-opus-5"], &[]),
            Wish(Openai, &["codex"], ODD),
            Wish(Openai, &["gpt-"], NOT_SMALL),
            Wish(Xai, &["grok"], NOT_SMALL),
            Wish(Anthropic, &["claude-sonnet-5"], &[]),
            free,
        ],
        Job::Research => vec![
            Wish(Openrouter, &["google/gemini", "pro"], ODD),
            Wish(Openrouter, &["google/gemini"], ODD),
            Wish(Anthropic, &["claude-sonnet-5"], &[]),
            Wish(Openrouter, &["anthropic/claude-sonnet-5"], &[]),
            Wish(Openai, &["gpt-"], NOT_SMALL),
            Wish(Xai, &["grok"], NOT_SMALL),
            free,
        ],
        Job::Think => vec![
            Wish(Anthropic, &["claude-opus-5"], &[]),
            Wish(Openrouter, &["anthropic/claude-opus-5"], &[]),
            Wish(Openai, &["gpt-"], NOT_SMALL),
            Wish(Openrouter, &["google/gemini", "pro"], ODD),
            Wish(Anthropic, &["claude-sonnet-5"], &[]),
            free,
        ],
        Job::Chat => vec![
            Wish(Anthropic, &["claude-sonnet-5"], &[]),
            Wish(Openrouter, &["anthropic/claude-sonnet-5"], &[]),
            Wish(Openai, &["gpt-"], NOT_SMALL),
            Wish(Xai, &["grok"], NOT_SMALL),
            free,
        ],
    }
}

/// Newest-looking id first: higher version numbers sort later in plain string order, and
/// "-preview"/"-exp"/dated snapshots lose to the plain id.
fn best(ids: Vec<&String>) -> Option<String> {
    ids.into_iter()
        .max_by_key(|m| {
            let l = m.to_lowercase();
            let unstable = l.contains("preview") || l.contains("exp") || l.contains("beta");
            (!unstable, l.len() <= 40, l.clone())
        })
        .cloned()
}

impl Auto {
    pub fn new(job: Job, options: Vec<Option_>) -> Self {
        Self {
            job,
            options,
            used: Mutex::new(Vec::new()),
        }
    }

    /// The model for a job: the first wish you can reach. `None` when nothing fits.
    pub fn pick(&self, job: Job) -> Option<(Provider, String)> {
        for Wish(p, want, avoid) in wishes(job) {
            let Some(o) = self.options.iter().find(|o| o.provider == p) else {
                continue;
            };
            if p == Provider::Kilo {
                // Kilo here means its free tier: the free model known to call tools.
                return Some((p, Provider::KILO_FREE_TOOL_MODEL.to_string()));
            }
            let ids: Vec<&String> = o
                .models
                .iter()
                .filter(|m| {
                    let l = m.to_lowercase();
                    want.iter().all(|w| l.contains(w)) && !avoid.iter().any(|a| l.contains(a))
                })
                .collect();
            if let Some(m) = best(ids) {
                return Some((p, m));
            }
        }
        None
    }

    pub fn cred(&self, p: Provider) -> Option<&Credential> {
        self.options
            .iter()
            .find(|o| o.provider == p)
            .map(|o| &o.cred)
    }

    pub fn record(&self, p: Provider, model: &str, u: crate::gateway::Usage) {
        self.used
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((p, model.to_string(), u));
    }
}

/// Models each provider offers, per key, for an hour (keyed by a hash of the key, never the key).
type ModelLists = std::collections::HashMap<u64, (std::time::Instant, Vec<String>)>;
static MODELS: std::sync::LazyLock<Mutex<ModelLists>> = std::sync::LazyLock::new(Default::default);

fn key_id(p: Provider, cred: &Credential) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    p.id().hash(&mut h);
    if let Credential::ApiKey(k) = cred {
        k.as_str().hash(&mut h);
    }
    h.finish()
}

/// Auto's choices for a turn: every provider with a key (Kilo's free tier always), with the
/// models it offers. Paid ones drop out once the space's monthly budget is used up.
pub async fn gather(
    vault: &crate::vault::Vault,
    gw: &crate::gateway::Gateway,
    store: &crate::realms::RealmStore,
    realm_id: &str,
    job: Job,
) -> Option<Auto> {
    use Provider as P;
    let mut options = Vec::new();
    for p in [P::Kilo, P::Anthropic, P::Openrouter, P::Openai, P::Xai] {
        let Ok(Some(cred)) = vault.credential(p) else {
            continue;
        };
        if p != P::Kilo {
            if matches!(&cred, Credential::ApiKey(k) if k.is_empty()) {
                continue;
            }
            if store.budget_left(realm_id, p, "paid").is_err() {
                continue;
            }
        }
        let models = if p == P::Kilo {
            Vec::new()
        } else {
            let id = key_id(p, &cred);
            let cached = MODELS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&id)
                .filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(3600))
                .map(|(_, m)| m.clone());
            match cached {
                Some(m) => m,
                None => {
                    let m = tokio::time::timeout(
                        std::time::Duration::from_secs(8),
                        gw.list_models(p, &cred),
                    )
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .unwrap_or_default();
                    if !m.is_empty() {
                        MODELS
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(id, (std::time::Instant::now(), m.clone()));
                    }
                    m
                }
            }
        };
        // The server's trial covers Sonnet and Haiku, not Opus.
        let models = if vault.is_trial(p) {
            models.into_iter().filter(|m| !m.contains("opus")).collect()
        } else {
            models
        };
        if p != P::Kilo && models.is_empty() {
            continue;
        }
        options.push(Option_ {
            provider: p,
            cred,
            models,
        });
    }
    (!options.is_empty()).then(|| Auto::new(job, options))
}

/// A plain name for a model, for the "Using … for research" line.
pub fn model_name(p: Provider, model: &str) -> String {
    let m = model.rsplit('/').next().unwrap_or(model);
    if p == Provider::Kilo && Provider::is_kilo_free(model) {
        return "the free model".into();
    }
    // "claude-haiku-5-5" → "Claude Haiku 5.5"; dated snapshots ("20261001") dropped.
    let mut words: Vec<String> = Vec::new();
    for w in m.split(['-', '_']).filter(|w| !w.is_empty()) {
        let numeric = w.chars().all(|c| c.is_ascii_digit());
        if numeric && w.len() >= 6 {
            continue;
        }
        let prev_numeric = words
            .last()
            .is_some_and(|p| p.chars().all(|c| c.is_ascii_digit() || c == '.'));
        if numeric && prev_numeric {
            let last = words.last_mut().unwrap();
            last.push('.');
            last.push_str(w);
            continue;
        }
        let mut c = w.chars();
        words.push(match c.next() {
            Some(f) if f.is_alphabetic() => f.to_uppercase().collect::<String>() + c.as_str(),
            _ => w.to_string(),
        });
    }
    let pretty = words.join(" ");
    let pretty = pretty.replace("Gpt", "GPT");
    match p {
        Provider::Openrouter => format!("{pretty} (via OpenRouter)"),
        _ => pretty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeroize::Zeroizing;

    fn opt(p: Provider, models: &[&str]) -> Option_ {
        Option_ {
            provider: p,
            cred: Credential::ApiKey(Zeroizing::new("k".into())),
            models: models.iter().map(|m| m.to_string()).collect(),
        }
    }

    #[test]
    fn requests_map_to_jobs() {
        assert_eq!(job_for("fix the bug in my python script"), Job::Code);
        assert_eq!(
            job_for("research candle suppliers in Portland and compare prices"),
            Job::Research
        );
        assert_eq!(
            job_for("write an email to Jane about the late order"),
            Job::Write
        );
        assert_eq!(
            job_for("help me plan the holiday market strategy for next month please"),
            Job::Think
        );
        assert_eq!(job_for("push it to github"), Job::Quick);
        assert_eq!(job_for("remind me to call the bank"), Job::Quick);
        assert_eq!(
            job_for("tell me something interesting about how kestrels hunt in winter"),
            Job::Chat
        );
    }

    #[test]
    fn steps_change_the_job() {
        assert_eq!(step_job(Job::Write, &["web_search".into()]), Job::Research);
        assert_eq!(step_job(Job::Code, &["browse".into()]), Job::Code);
        assert_eq!(step_job(Job::Quick, &["create_app".into()]), Job::Code);
        assert_eq!(step_job(Job::Write, &["add_task".into()]), Job::Write);
    }

    #[test]
    fn picks_the_best_model_you_have() {
        // Only the free model: everything runs on it.
        let free = Auto::new(Job::Code, vec![opt(Provider::Kilo, &[])]);
        assert_eq!(free.pick(Job::Code).unwrap().0, Provider::Kilo);

        let all = Auto::new(
            Job::Chat,
            vec![
                opt(Provider::Kilo, &[]),
                opt(
                    Provider::Anthropic,
                    &["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"],
                ),
                opt(
                    Provider::Openrouter,
                    &[
                        "google/gemini-3-pro-preview",
                        "google/gemini-3-pro",
                        "google/gemini-3-flash",
                        "anthropic/claude-opus-5-5",
                    ],
                ),
            ],
        );
        assert_eq!(
            all.pick(Job::Quick),
            Some((Provider::Kilo, Provider::KILO_FREE_TOOL_MODEL.into()))
        );
        assert_eq!(
            all.pick(Job::Write),
            Some((Provider::Anthropic, "claude-haiku-5-5".into()))
        );
        assert_eq!(
            all.pick(Job::Code),
            Some((Provider::Anthropic, "claude-opus-5-5".into()))
        );
        assert_eq!(
            all.pick(Job::Research),
            Some((Provider::Openrouter, "google/gemini-3-pro".into()))
        );

        // OpenAI only: big model for code, mini for writing, never an audio/realtime one.
        let oa = Auto::new(
            Job::Chat,
            vec![opt(
                Provider::Openai,
                &["gpt-6", "gpt-6-mini", "gpt-6-realtime", "gpt-6-mini-audio"],
            )],
        );
        assert_eq!(oa.pick(Job::Code), Some((Provider::Openai, "gpt-6".into())));
        assert_eq!(
            oa.pick(Job::Write),
            Some((Provider::Openai, "gpt-6-mini".into()))
        );
    }

    #[test]
    fn plain_model_names() {
        assert_eq!(
            model_name(Provider::Anthropic, "claude-haiku-5-5"),
            "Claude Haiku 5.5"
        );
        assert_eq!(
            model_name(Provider::Openrouter, "google/gemini-3-pro"),
            "Gemini 3 Pro (via OpenRouter)"
        );
        assert_eq!(
            model_name(Provider::Kilo, Provider::KILO_FREE_TOOL_MODEL),
            "the free model"
        );
    }
}
