//! Kestrel agent benchmark: a run of everyday tasks through the REAL agent loop against a
//! real model (Kilo's free tier by default — no key). Every task is checked against what
//! Kestrel actually stored or answered, never the model's own claim. Prints per-task
//! success, steps, tokens and time, then totals.
//!
//!   cargo run --release -p kestrel-core --example eval -- [model] [trials]
//!   SUITE=jobs …  one painting business end to end (refund, payment, rebuild, totals)
//!
//! Network required; not part of `cargo test`.

use kestrel_core::agent::{
    self, AgentCtx, AgentEvents, ApprovalRegistry, ApprovalRequest, ToolEvent,
};
use kestrel_core::files::Files;
use kestrel_core::gateway::{ChatMessage, Gateway, Role, Usage};
use kestrel_core::provider::Provider;
use kestrel_core::realms::{RealmStore, Reply};
use kestrel_core::risk::Autonomy;
use kestrel_core::vault::Credential;
use std::sync::Arc;
use std::time::Instant;
use tokio_util::sync::CancellationToken;

const REALM: &str = "realm_ebay";

struct Ev {
    tools: Vec<String>,
}
impl AgentEvents for Ev {
    fn text(&mut self, _: &str) {}
    fn tool(&mut self, e: ToolEvent) {
        match e.status {
            "done" => self.tools.push(e.name),
            "running" | "awaiting" => {}
            other => {
                if std::env::var("SHOW_ERRORS").is_ok() {
                    eprintln!(
                        "    {} {other}: {}",
                        e.name,
                        e.output
                            .as_deref()
                            .unwrap_or("")
                            .chars()
                            .take(300)
                            .collect::<String>()
                    );
                }
                self.tools.push(format!("{}!{other}", e.name))
            }
        }
    }
    fn approval(&mut self, _: ApprovalRequest) {}
}

struct World {
    store: Arc<RealmStore>,
    home: std::path::PathBuf,
}

type Check = fn(&World, &str) -> Result<(), String>;

fn next_weekday(target: chrono::Weekday) -> String {
    use chrono::Datelike;
    let mut d = chrono::Local::now().date_naive() + chrono::Duration::days(1);
    while d.weekday() != target {
        d += chrono::Duration::days(1);
    }
    d.format("%Y-%m-%d").to_string()
}

fn open_tasks(w: &World) -> Vec<kestrel_core::tasks::Task> {
    w.store
        .tasks(0)
        .unwrap()
        .into_iter()
        .filter(|t| t.done_at.is_none())
        .collect()
}

type Row = serde_json::Map<String, serde_json::Value>;

/// The Jobs app's rows (filled in as the app shows them) and its shown totals.
fn jobs(w: &World) -> Result<(Vec<Row>, Row), String> {
    let app = w
        .store
        .apps()
        .unwrap()
        .into_iter()
        .find(|a| a.title.to_lowercase().contains("job") || a.name.to_lowercase().contains("job"))
        .ok_or("no Jobs app")?;
    let data = w.store.app_data(&app.name).map_err(|e| e.to_string())?;
    let rows = data
        .iter()
        .filter(|(k, _)| !k.starts_with("__"))
        .find_map(|(_, v)| serde_json::from_str::<Vec<serde_json::Value>>(v).ok())
        .ok_or("no rows")?
        .into_iter()
        .filter_map(|r| r.as_object().cloned())
        .collect();
    let totals = data
        .get("__totals")
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        .and_then(|t| t.as_object().cloned())
        .unwrap_or_default();
    Ok((rows, totals))
}

fn row_for<'a>(
    rows: &'a [serde_json::Map<String, serde_json::Value>],
    who: &str,
) -> Result<&'a serde_json::Map<String, serde_json::Value>, String> {
    rows.iter()
        .find(|r| {
            r.values()
                .any(|v| v.as_str().is_some_and(|s| s.contains(who)))
        })
        .ok_or(format!("no {who} row"))
}

fn owed_of(r: &serde_json::Map<String, serde_json::Value>) -> Option<f64> {
    r.iter()
        .find(|(k, _)| kestrel_core::appcalc::is_owed_key(k))
        .and_then(|(_, v)| {
            v.as_f64().or_else(|| {
                v.as_str()
                    .and_then(|s| s.replace(['$', ','], "").parse().ok())
            })
        })
}

fn owed_total(w: &World) -> Result<String, String> {
    let (_, t) = jobs(w)?;
    t.iter()
        .find(|(k, _)| k.to_lowercase().contains("owed"))
        .and_then(|(_, v)| v.as_str().map(str::to_string))
        .ok_or(format!("no Owed total: {t:?}"))
}

/// One painting business, start to finish: the long run where reviews found totals breaking.
fn job_tasks() -> Vec<(&'static str, &'static str, Check)> {
    vec![
        ("jobs app", "Build me a Jobs app for my painting business: client, job date, price, deposit, paid (money received after the deposit), status (Quote, Booked, Done, Cancelled), and a balance owed worked out as price minus deposit minus paid, never below zero. Show Owed at the top.", |w, _| {
            // Built, or a plan shown first (the next message then says yes by adding data).
            match jobs(w) { Ok(_) => Ok(()), Err(e) if e == "no rows" || e == "no Jobs app" => Ok(()), Err(e) => Err(e) }
        }),
        ("add jobs", "Add these jobs: Lee, Nov 30 2026, $3,200, deposit $960, paid $2,240, Done. Garcia, Dec 2 2026, $5,000, deposit $1,500, Done. Brooks, Nov 24 2026, $1,200, deposit $360, Done. Kim, Dec 21 2026, $4,000, deposit $1,200, Booked. Novak, Dec 9 2026, $1,800, deposit $540, Booked. Park, $2,600, Quote.", |w, _| {
            let (rows, _) = jobs(w)?;
            if rows.len() != 6 { return Err(format!("{} rows", rows.len())); }
            let lee = owed_of(row_for(&rows, "Lee")?).unwrap_or(-1.0);
            if lee.abs() > 0.01 { return Err(format!("Lee owes {lee}")); }
            Ok(())
        }),
        ("cancel", "Novak cancelled. I refunded their $540 deposit.", |w, _| {
            let (rows, _) = jobs(w)?;
            let n = row_for(&rows, "Novak")?;
            if !n.values().any(|v| v.as_str().is_some_and(|s| s.to_lowercase().starts_with("cancel"))) { return Err("Novak not cancelled".into()); }
            match owed_of(n) { Some(o) if o.abs() < 0.01 => Ok(()), o => Err(format!("Novak owes {o:?}")) }
        }),
        ("payment", "Garcia just paid the rest of their balance.", |w, _| {
            let (rows, _) = jobs(w)?;
            match owed_of(row_for(&rows, "Garcia")?) { Some(o) if o.abs() < 0.01 => {}, o => return Err(format!("Garcia owes {o:?}")) }
            match owed_of(row_for(&rows, "Lee")?) { Some(o) if o.abs() < 0.01 => Ok(()), o => Err(format!("Lee changed: owes {o:?}")) }
        }),
        ("rebuild", "Add a notes field to the Jobs app.", |w, _| {
            let t = owed_total(w)?;
            if t == "$3,640.00" { Ok(()) } else { Err(format!("Owed {t}, want $3,640.00 (Brooks 840 + Kim 2,800)")) }
        }),
        ("who owes", "Who owes me money right now, and what's due at upcoming jobs?", |_, a| {
            let a = a.replace(',', "");
            if a.contains("840") && a.contains("2800") && !a.contains("3500") { Ok(()) } else { Err(format!("answer: {}", short(&a))) }
        }),
    ]
}

fn tasks() -> Vec<(&'static str, &'static str, Check)> {
    if std::env::var("SUITE").as_deref() == Ok("jobs") {
        return job_tasks();
    }
    vec![
        ("task+date", "Remind me Friday to order hoodie samples.", |w, _| {
            let fri = next_weekday(chrono::Weekday::Fri);
            open_tasks(w)
                .iter()
                .find(|t| t.title.to_lowercase().contains("hoodie"))
                .ok_or("no hoodie task".to_string())
                .and_then(|t| if t.due == fri { Ok(()) } else { Err(format!("due {:?}, want {fri}", t.due)) })
        }),
        ("two tasks", "Put these on my list: buy wearhalflight.com, and grab @wearhalflight on TikTok.", |w, _| {
            let t = open_tasks(w);
            let has = |k: &str| t.iter().any(|x| x.title.to_lowercase().contains(k));
            if has("wearhalflight.com") || has("domain") {
                if has("tiktok") { Ok(()) } else { Err("no tiktok task".into()) }
            } else {
                Err("no domain task".into())
            }
        }),
        ("remember", "Remember that I ship on Monday, Wednesday and Friday.", |w, _| {
            let m = w.store.memories(REALM).unwrap();
            if m.iter().any(|m| m.content.to_lowercase().contains("wednesday")) { Ok(()) } else { Err("not in memory".into()) }
        }),
        ("recall", "Which days do I ship?", |_, a| {
            let a = a.to_lowercase();
            if a.contains("monday") && a.contains("wednesday") && a.contains("friday") { Ok(()) } else { Err(format!("answer: {}", short(&a))) }
        }),
        ("write file", "Write a file called tiktok-ideas.md in my home folder with exactly three TikTok video ideas for a trading card shop, one per line starting with \"- \".", |w, _| {
            let p = w.home.join("tiktok-ideas.md");
            let s = std::fs::read_to_string(&p).map_err(|_| "file not written".to_string())?;
            let n = s.lines().filter(|l| l.trim_start().starts_with("- ")).count();
            if n == 3 { Ok(()) } else { Err(format!("{n} ideas")) }
        }),
        ("read file", "Open tiktok-ideas.md and tell me the second idea word for word.", |w, a| {
            let s = std::fs::read_to_string(w.home.join("tiktok-ideas.md")).unwrap_or_default();
            let second = s.lines().filter(|l| l.trim_start().starts_with("- ")).nth(1).unwrap_or("").trim_start_matches("- ").trim().to_lowercase();
            let key: String = second.chars().take(25).collect();
            if !key.is_empty() && a.to_lowercase().contains(&key) { Ok(()) } else { Err(format!("answer: {}", short(a))) }
        }),
        ("complete", "I ordered the hoodie samples, tick that off.", |w, _| {
            if open_tasks(w).iter().any(|t| t.title.to_lowercase().contains("hoodie")) { Err("still open".into()) } else { Ok(()) }
        }),
        ("math", "What's 17% of $240? Just the number.", |_, a| {
            if a.contains("40.8") { Ok(()) } else { Err(format!("answer: {}", short(a))) }
        }),
        ("build app", "Build me an app called Price Log where I type a card name and a price, it saves the list, and shows the total.", |w, _| {
            let apps = w.store.apps().unwrap();
            if apps.iter().any(|a| a.name.to_lowercase().contains("price") || a.title.to_lowercase().contains("price")) { Ok(()) } else { Err("no app".into()) }
        }),
        ("look", "Make my accent color green.", |w, _| {
            let a = w.store.appearance().unwrap().accent.to_lowercase();
            let hex = a.trim_start_matches('#');
            let rgb = u32::from_str_radix(hex, 16).unwrap_or(0);
            let (r, g, b) = ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255);
            if g > r && g > b { Ok(()) } else { Err(format!("accent {a}")) }
        }),
        ("routine", "Every day at 9am, remind me to check my eBay offers.", |w, _| {
            let r = w.store.routines(Some(REALM)).unwrap();
            r.iter().find(|r| r.schedule.contains("09:00")).map(|_| ()).ok_or(format!("routines: {:?}", r.iter().map(|r| &r.schedule).collect::<Vec<_>>()))
        }),
        ("rule", "Make it a rule: never send messages as me without asking first.", |w, _| {
            if w.store.rule_cards().unwrap().is_empty() { Err("no rule card".into()) } else { Ok(()) }
        }),
    ]
}

fn short(s: &str) -> String {
    s.replace('\n', " ").chars().take(140).collect()
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let model = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "kilo-auto/free".into());
    let trials: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let only: Option<String> = std::env::var("ONLY").ok();
    let gw = Gateway::new();
    let cred = Credential::ApiKey(zeroize::Zeroizing::new(String::new()));
    let local_day = chrono::Local::now().format("%A, %Y-%m-%d").to_string();

    let (mut ok_n, mut all_n) = (0, 0);
    let mut total = Usage::default();
    let mut secs = 0.0;
    for trial in 0..trials {
        let home =
            std::env::temp_dir().join(format!("kestrel-eval-{}-{trial}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let w = World {
            store: Arc::new(RealmStore::in_memory().unwrap()),
            home: home.clone(),
        };
        let ctx = AgentCtx {
            files: Some(Arc::new(Files::new(home.clone()).unwrap())),
            memory: Some((w.store.clone(), REALM.into())),
            ghost: None,
            approvals: Arc::new(ApprovalRegistry::default()),
            autonomy: Autonomy::AskRisky,
            unattended: false,
            model: Some(("kilo".into(), model.clone())),
            mcp: None,
            tainted: Default::default(),
            secrets: vec![],
            budget_left: None,
            allow_shell: false,
            wallet: None,
            tools: None,
            today: Some(chrono::Local::now().date_naive()),
            connectors: None,
            auto: None,
        };
        for (name, prompt, check) in tasks() {
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|x| x == name))
            {
                continue;
            }
            // Assemble the turn exactly as the server does: realm history, memory, persona, date.
            let realm = w.store.get(REALM).unwrap();
            let mut history = w.store.history(REALM, 40).unwrap();
            let memory = w
                .store
                .memory_context_with(REALM, prompt, None)
                .unwrap_or(None);
            w.store.append_user(REALM, prompt).unwrap();
            history.push(ChatMessage {
                role: Role::User,
                content: match memory {
                    Some(m) => format!("{m}\n\n---\n\n{prompt}"),
                    None => prompt.to_string(),
                },
            });
            let mut system =
                kestrel_core::persona::system_prompt(Some(&realm.name), Some(&realm.system_rules));
            system.push_str("\n\n");
            system.push_str(&kestrel_core::persona::today_line(Some(&local_day)));
            let mut ev = Ev { tools: vec![] };
            let t0 = Instant::now();
            let res = agent::run(
                &gw,
                Provider::Kilo,
                &model,
                &system,
                history,
                &cred,
                &CancellationToken::new(),
                &ctx,
                &mut ev,
            )
            .await;
            let dt = t0.elapsed().as_secs_f64();
            let (answer, usage, err) = match res {
                Ok((a, u)) => (a, u, None),
                Err(e) => (String::new(), Usage::default(), Some(e.to_string())),
            };
            let _ = w.store.append_reply(
                REALM,
                Reply {
                    content: &answer,
                    provider: "kilo",
                    model: &model,
                    status: "done",
                    error: None,
                    usage: Some(usage),
                },
            );
            let verdict = match &err {
                Some(e) => Err(format!("error: {e}")),
                None => check(&w, &answer),
            };
            all_n += 1;
            if verdict.is_ok() {
                ok_n += 1;
            }
            total.input_tokens += usage.input_tokens;
            total.cached_tokens += usage.cached_tokens;
            total.output_tokens += usage.output_tokens;
            secs += dt;
            println!(
                "{} {:<11} in {:>6} (+{:>6} cached) out {:>5}  {:>5.1}s  tools {:?}{}",
                if verdict.is_ok() { "PASS" } else { "FAIL" },
                name,
                usage.input_tokens,
                usage.cached_tokens,
                usage.output_tokens,
                dt,
                ev.tools,
                verdict
                    .err()
                    .map(|e| format!("  ← {e} | said: {}", short(&answer)))
                    .unwrap_or_default()
            );
        }
        if std::env::var("SHOW_APPS").is_ok() {
            for a in w.store.apps().unwrap_or_default() {
                println!("--- app {} ---\n{}", a.title, a.source);
            }
        }
        let _ = std::fs::remove_dir_all(&home);
    }
    let prompt_tokens = total.input_tokens + total.cached_tokens;
    println!(
        "\nRESULT model={model} pass {ok_n}/{all_n} ({:.0}%) · prompt tokens {} ({} per task) · output {} · {:.0}s ({:.1}s per task)",
        100.0 * ok_n as f64 / all_n.max(1) as f64,
        prompt_tokens,
        prompt_tokens / all_n.max(1) as u64,
        total.output_tokens,
        secs,
        secs / all_n.max(1) as f64
    );
}
