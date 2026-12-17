//! The Context Engine: what goes into each model call, so a mid-size model sees only what
//! the step needs — fewer tokens, fewer wrong tools, steadier answers.
//!
//! - **Tool routing.** A small core set is always there; heavier groups (building apps,
//!   the look, schedules, rules, the web…) are added when the request is about them, and
//!   the model can load any group itself with `more_tools`. Deterministic: plain word
//!   matching, no extra model call.
//! - **History compaction.** Recent turns go in word for word; older ones are trimmed and
//!   the oldest dropped past a budget.

use crate::gateway::{ChatMessage, Role};

/// Always offered: the everyday tools.
pub const CORE: &[&str] = &[
    "add_task",
    "list_tasks",
    "complete_task",
    "move_task",
    "remember",
    "recall",
    "list_files",
    "read_file",
    "write_file",
];

/// Groups that are offered when a request is about them (or the model asks with `more_tools`).
pub const GROUPS: &[(&str, &str, &[&str])] = &[
    (
        "build",
        "build or change an app or a desktop widget",
        &[
            "create_app",
            "create_widget",
            "list_widgets",
            "remove_widget",
            "undo_app",
            "undo_widget",
        ],
    ),
    (
        "appdata",
        "read and change the data inside their apps, import a CSV into one",
        &[
            "read_app",
            "remove_app",
            "add_to_app",
            "update_app_item",
            "remove_app_item",
            "import_into_app",
        ],
    ),
    (
        "look",
        "change colors, fonts, layout, wallpaper",
        &["set_appearance"],
    ),
    (
        "schedule",
        "recurring work on a schedule (routines)",
        &["schedule_routine"],
    ),
    (
        "rules",
        "standing rules and limits for agents",
        &["propose_rule", "list_rules"],
    ),
    (
        "web",
        "search the web, open websites, read pages, run saved web routines",
        &[
            "web_search",
            "sold_prices",
            "browse",
            "browser_look",
            "browser_act",
            "open_in_browser",
            "run_ghost_tab",
            "list_ghost_tabs",
            "save_ghost_tab",
        ],
    ),
    (
        "folders",
        "make folders, move files to the Trash",
        &["create_folder", "move_to_trash"],
    ),
    (
        "team",
        "specialist agents and new spaces",
        &["create_agent", "list_agents", "create_realm"],
    ),
    (
        "accounts",
        "type a saved login or card into the open browser page",
        &["fill_saved_login", "fill_saved_card"],
    ),
    (
        "connect",
        "connect their services (Notion, Stripe, Zapier for Gmail/Shopify…)",
        &["connect_service"],
    ),
    (
        "email",
        "read and search their email inbox (read-only)",
        &["search_email"],
    ),
    (
        "calendar",
        "read their calendars (read-only)",
        &["calendar_events"],
    ),
    (
        "message",
        "draft a text or email for them to send, or send an email from their address",
        &["draft_message", "send_email"],
    ),
    (
        "payments",
        "make a Stripe payment link so a client can pay them",
        &["create_payment_link"],
    ),
    ("shell", "run a command on the computer", &["run_command"]),
];

/// Words that bring a group in. Lowercase; matched against the request (and the turn before
/// it, so "yes, do it" keeps the tools the last message was about).
const CUES: &[(&str, &[&str])] = &[
    (
        "build",
        &[
            "app",
            "widget",
            "build",
            "tracker",
            "dashboard",
            "calculator",
            "timer",
            "counter",
            "planner",
            "make me a",
            "make me an",
            "log where",
            "a tool",
            "checklist",
            "undo",
            "rebuild",
            "put it back",
            "go back to how",
            "show again",
        ],
    ),
    (
        "appdata",
        &[
            "inventory",
            "profit",
            "csv",
            "import",
            "spreadsheet",
            "sold",
            "how much",
            "how many",
            "total",
            "my app",
            "in the app",
            "log ",
            "to ship",
            "expenses",
            "spent",
            "entries",
            "mark ",
            "add a card",
        ],
    ),
    (
        "look",
        &[
            "color",
            "colour",
            "accent",
            "theme",
            "font",
            "dark mode",
            "light mode",
            "look",
            "wallpaper",
            "bigger text",
            "smaller text",
            "layout",
            "background",
        ],
    ),
    (
        "schedule",
        &[
            "every day",
            "every morning",
            "every night",
            "every week",
            "each day",
            "each morning",
            "daily",
            "weekly",
            "hourly",
            "every hour",
            "every monday",
            "every friday",
            "routine",
            "schedule",
            "recurring",
            "at 9",
            "at 8",
            "at 7",
            "at 10",
            "am every",
            "pm every",
            "every ",
            "when an email",
            "when i get an email",
            "email from",
            "emails from",
            "whenever",
            "comes in",
            "webhook",
            "trigger",
        ],
    ),
    (
        "rules",
        &[
            "rule",
            "never ",
            "always ask",
            "without asking",
            "limit",
            "budget",
            "allowed",
            "permission",
            "approve",
            "approval",
            "don't let",
            "do not let",
        ],
    ),
    (
        "web",
        &[
            "http",
            "www.",
            ".com",
            "website",
            "web page",
            "webpage",
            "browse",
            "look up",
            "search for",
            "google",
            "ebay",
            "tcgplayer",
            "whatnot",
            "etsy",
            "amazon",
            "depop",
            "poshmark",
            "browser",
            "click",
            "fill in",
            "fill out",
            "go to",
            "sign up for",
            "add to cart",
            "price of",
            "sold",
            "comps",
            "online",
            "site",
            "on the web",
            "research",
            "search the web",
            "find out",
        ],
    ),
    ("folders", &["folder", "trash", "delete the file", "move "]),
    (
        "team",
        &[
            "agent",
            "specialist",
            "assistant for",
            "team",
            "new space",
            "realm",
            "workspace",
        ],
    ),
    (
        "accounts",
        &[
            "log in", "login", "sign in", "password", "checkout", "pay with", "my card",
        ],
    ),
    (
        "email",
        &[
            "email",
            "e-mail",
            "inbox",
            "mail",
            "gmail",
            "replied",
            "reply from",
            "wrote me",
            "messages from",
            "invoice",
            "receipt",
        ],
    ),
    (
        "message",
        &[
            "text ",
            "texts",
            "message",
            "email",
            "send a reminder",
            "chase",
            "follow up",
            "draft",
            "write to",
            "let them know",
            "tell ",
            "send ",
        ],
    ),
    (
        "payments",
        &[
            "payment link",
            "pay link",
            "link to pay",
            "get paid",
            "invoice",
            "bill ",
            "deposit",
            "stripe",
            "charge ",
            "pay online",
            "pay by card",
            "card payment",
            "collect payment",
            "take payment",
        ],
    ),
    (
        "calendar",
        &[
            "calendar",
            "meeting",
            "appointment",
            "what's on",
            "whats on",
            "am i free",
            "busy",
            "my day",
            "my week",
            "plan my",
            "schedule",
            "event",
        ],
    ),
    (
        "connect",
        &[
            "connect",
            "notion",
            "stripe",
            "zapier",
            "gmail",
            "calendar",
            "shopify",
            "etsy",
            "ebay",
            "slack",
            "linear",
            "jira",
            "github",
            "paypal",
            "square",
            "dropbox",
            "todoist",
            "hubspot",
            "integration",
            "sign in to",
        ],
    ),
    (
        "shell",
        &[
            "terminal", "command", "npm", "git ", "install", "script", "pip ", "cargo",
        ],
    ),
];

/// The groups a request calls for.
pub fn route(texts: &[&str]) -> Vec<&'static str> {
    let t = texts.join("\n").to_lowercase();
    CUES.iter()
        .filter(|(_, words)| words.iter().any(|w| t.contains(w)))
        .map(|(g, _)| *g)
        .collect()
}

/// Every tool in these groups (plus the core set).
pub fn tools_for(groups: &[&str]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = CORE.to_vec();
    for (g, _, tools) in GROUPS {
        if groups.contains(g) {
            out.extend_from_slice(tools);
        }
    }
    out
}

/// Whether routing governs this tool at all (MCP tools and anything unknown always pass).
pub fn routed(tool: &str) -> bool {
    CORE.contains(&tool) || GROUPS.iter().any(|(_, _, t)| t.contains(&tool))
}

/// The `more_tools` description: one line per group not yet loaded.
pub fn more_tools_help(loaded: &[&str]) -> String {
    let lines: Vec<String> = GROUPS
        .iter()
        .filter(|(g, _, _)| !loaded.contains(g))
        .map(|(g, what, _)| format!("{g}: {what}"))
        .collect();
    format!(
        "Load more tools when the request needs something you don't have a tool for. Groups:\n{}",
        lines.join("\n")
    )
}

/// Whether every group of work the request is about (build, look, schedule…) has had at
/// least one call this turn. Groups that only read (none today) don't count.
#[cfg(test)]
mod data_ask_tests {
    use super::request_covered;
    #[test]
    fn data_to_add_or_change_needs_a_write() {
        let built = vec!["create_app".to_string()];
        assert!(!request_covered(
            "Add these jobs: Lee, Nov 30, $3,200",
            &built
        ));
        assert!(!request_covered(
            "Novak cancelled. I refunded their $540 deposit.",
            &["read_app".to_string()]
        ));
        assert!(request_covered(
            "Garcia just paid the rest.",
            &["update_app_item".to_string()]
        ));
    }
}

pub fn request_covered(ask: &str, called: &[String]) -> bool {
    // Only groups that mean "make something" must have had a call; reading data or a web
    // page may or may not be needed.
    const ACTIONS: &[&str] = &["build", "look", "schedule", "rules", "team"];
    // Changing app data counts when the ask says to ("import my export", "mark it sold"):
    // "build a Sales app and import my export" isn't done at the build. Naming an app's
    // subject ("an inventory app") doesn't count.
    const DATA_ACTS: &[&str] = &[
        "import",
        "csv",
        "spreadsheet",
        "mark ",
        "log ",
        "add a card",
        "add to my",
        "add these",
        "add them",
        "i sold",
        "sold the",
        "sold my",
        // Changes to rows they already have: "Novak cancelled", "Garcia just paid".
        "refund",
        " cancelled",
        " canceled",
        "just paid",
        "paid the rest",
        "paid in full",
        "paid me",
        "no-show",
        "no show",
        "moved to",
        "move the",
        "to move",
        "reschedul",
        "correction",
        "was $",
        "not $",
    ];
    // "an app to log my mileage" says what the app is for, not that there's data to add.
    let lower = ask
        .to_lowercase()
        .replace("to log ", "to ")
        .replace("to mark ", "to ");
    // Several amounts and no question: entries to save ("Kim $120 cash, Hendersons $40
    // Venmo, …"), whatever words they're written in.
    // A day's log ("Mon: shot a full session for the Nguyens, they paid the $175 deposit")
    // or one payment is data too: review 135's first two messages were only remembered.
    let day_log = lower.split_once(':').is_some_and(|(head, _)| {
        [
            "mon",
            "monday",
            "tue",
            "tues",
            "tuesday",
            "wed",
            "wednesday",
            "thu",
            "thur",
            "thurs",
            "thursday",
            "fri",
            "friday",
            "sat",
            "saturday",
            "sun",
            "sunday",
            "today",
            "yesterday",
        ]
        .contains(&head.trim())
    });
    let paid_one = !lower.contains('?')
        && ["paid the $", "paid $", "paid me $"]
            .iter()
            .any(|w| lower.contains(w));
    let data_act = DATA_ACTS.iter().any(|w| lower.contains(w))
        || (lower.matches('$').count() >= 2 && !lower.contains('?'))
        || day_log
        || paid_one;
    // "Sold it, ship by Friday": the shipment is a to-do, or it gets missed.
    if (lower.contains("ship by") || lower.contains("ships by"))
        && !called.iter().any(|c| c == "add_task")
    {
        return false;
    }
    if closes_task(&lower) && !called.iter().any(|c| c == "complete_task") {
        return false;
    }
    if asks_new_task(&lower)
        && !called
            .iter()
            .any(|c| c == "add_task" || c == "schedule_routine")
    {
        return false;
    }
    // Data to add or change: done only once something wrote it ("add these jobs: …" after a
    // build that only made the app ran one request behind for the rest of the chat).
    let writes = |c: &String| {
        matches!(
            c.as_str(),
            "add_to_app" | "update_app_item" | "remove_app_item" | "import_into_app"
        )
    };
    if data_act && !called.iter().any(writes) {
        return false;
    }
    route(&[ask])
        .iter()
        .filter(|g| ACTIONS.contains(g) || (**g == "appdata" && data_act))
        .all(|g| {
            // Changing data means a call that writes it: reading the app isn't the change.
            if *g == "appdata" {
                return called.iter().any(|c| {
                    matches!(
                        c.as_str(),
                        "add_to_app" | "update_app_item" | "remove_app_item" | "import_into_app"
                    )
                });
            }
            GROUPS
                .iter()
                .find(|(name, _, _)| name == g)
                .is_none_or(|(_, _, tools)| called.iter().any(|c| tools.contains(&c.as_str())))
        })
}

/// A short yes to a proposal ("Build it.", "yes", "go ahead").
pub fn is_go_ahead(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    let t = t.trim_end_matches(['.', '!']);
    t.split_whitespace().count() <= 6
        && [
            "yes",
            "yep",
            "yeah",
            "sure",
            "ok",
            "okay",
            "go",
            "go ahead",
            "do it",
            "build it",
            "sounds good",
            "set it up",
            "please",
            "let's do it",
            "perfect",
        ]
        .iter()
        .any(|y| t == *y || t.starts_with(&format!("{y} ")) || t.starts_with(&format!("{y},")))
}

/// Kinds of thing the approved plan lists that no call has built yet.
pub fn plan_missing(plan: &str, called: &[String]) -> Vec<&'static str> {
    if plan.is_empty() {
        return Vec::new();
    }
    // Only the plan's own items (list lines) count: "it fits your weekly rhythm" in the
    // intro isn't a routine to build.
    let items: Vec<&str> = plan
        .lines()
        .map(str::trim_start)
        .filter(|l| {
            l.starts_with(['-', '*', '•']) || l.chars().next().is_some_and(|c| c.is_ascii_digit())
        })
        .collect();
    let p = if items.is_empty() {
        plan.to_lowercase()
    } else {
        items.join("\n").to_lowercase()
    };
    let has = |t: &str| called.iter().any(|c| c == t);
    let mut out = Vec::new();
    for (words, tool, what) in [
        (
            &["widget"][..],
            "create_widget",
            "the widget(s) in the plan (create_widget)",
        ),
        (
            &[" app", "tracker"][..],
            "create_app",
            "the app(s) in the plan (create_app)",
        ),
        (
            &[
                "routine",
                "every monday",
                "every day",
                "each morning",
                "weekly",
            ][..],
            "schedule_routine",
            "the routine(s) in the plan (schedule_routine)",
        ),
        (
            &["rule card", "rule:", "spending limit", "never send"][..],
            "propose_rule",
            "the rule(s) in the plan (propose_rule)",
        ),
        (
            &["specialist", "team:", "agent:"][..],
            "create_agent",
            "the specialist(s) in the plan (create_agent)",
        ),
    ] {
        if words.iter().any(|w| p.contains(w)) && !has(tool) {
            out.push(what);
        }
    }
    out
}

/// What a build reply's own summary says it set up but no tool call made: setup listed
/// "Routines: Today's Cleans… Bill Clients… Chase Unpaid" after scheduling only one, and
/// "Look: daylight, green accent" without changing the look.
pub fn claimed_unbuilt(reply: &str, called: &[String]) -> Vec<&'static str> {
    let count = |t: &str| called.iter().filter(|c| c.as_str() == t).count();
    let built = [
        "create_app",
        "schedule_routine",
        "create_widget",
        "set_appearance",
    ]
    .iter()
    .any(|t| count(t) > 0);
    if !built {
        return Vec::new();
    }
    let lower = reply.to_lowercase();
    let lines: Vec<&str> = lower.lines().map(str::trim).collect();
    let is_item = |l: &str| {
        l.starts_with(['-', '*', '•']) || l.chars().next().is_some_and(|c| c.is_ascii_digit())
    };
    let mut routines = 0usize;
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.contains("routine") && !l.contains("already") {
            let head = l
                .trim_start_matches(['-', '*', '•', '#', ' '])
                .trim_end_matches('*');
            let after = head.split_once(':').map(|(_, r)| r.trim()).unwrap_or("");
            if after.trim_matches('*').trim().is_empty() {
                // A heading: count the list under it.
                let mut j = i + 1;
                while j < lines.len() && is_item(lines[j]) {
                    routines += 1;
                    j += 1;
                }
                i = j;
                continue;
            }
            routines += after
                .split(['…', ';', '·', '|'])
                .filter(|p| p.trim().len() > 3)
                .count()
                .max(1);
        }
        i += 1;
    }
    let mut out = Vec::new();
    if routines > count("schedule_routine") {
        out.push("routines your summary lists that aren't scheduled (check what's already set up, then schedule_routine once for each one still missing; or correct the summary)");
    }
    let look_claimed = lines.iter().any(|l| {
        let h = l.trim_start_matches(['-', '*', '•', '#', ' ']);
        (h.starts_with("look") || h.starts_with("theme") || h.starts_with("colors"))
            && [
                "daylight",
                "paper",
                "accent",
                "palette",
                "wallpaper",
                "light",
                "dark",
            ]
            .iter()
            .any(|w| h.contains(w))
    });
    if look_claimed && count("set_appearance") == 0 {
        out.push("the look your summary lists (set_appearance)");
    }
    out
}

/// What `request_covered` found missing, in words the model can act on.
/// "close her task", "tick it off", "mark the task done": a to-do to finish.
/// "Also add a task to call Rita" / "remind me to send it": a new to-do was asked for.
fn asks_new_task(lower: &str) -> bool {
    [
        "add a task",
        "add a to-do",
        "add a todo",
        "add a reminder",
        "make a task",
        "create a task",
        "put a task",
        "remind me to",
    ]
    .iter()
    .any(|w| lower.contains(w))
        // "My essay for History is due next Wednesday": their own deadline is a to-do.
        || (lower.trim_start().starts_with("my ")
            && [" is due", " are due", " due on ", " due next", " due by "]
                .iter()
                .any(|w| lower.contains(w)))
}

fn closes_task(lower: &str) -> bool {
    lower.contains("task")
        && [
            "close",
            "tick",
            "check off",
            "cross off",
            "mark it done",
            "mark the task done",
            "complete",
            "finish",
        ]
        .iter()
        .any(|w| lower.contains(w))
}

pub fn missing_work(ask: &str, called: &[String]) -> Vec<&'static str> {
    let lower = ask.to_lowercase();
    let has = |names: &[&str]| called.iter().any(|c| names.contains(&c.as_str()));
    let mut out = Vec::new();
    if (lower.contains("ship by") || lower.contains("ships by")) && !has(&["add_task"]) {
        out.push("a task \"Ship <item>\" due on the ship-by date (add_task)");
    }
    if closes_task(&lower) && !has(&["complete_task"]) {
        out.push("ticking off their task (complete_task; list_tasks for the id)");
    }
    if asks_new_task(&lower) && !has(&["add_task", "schedule_routine"]) {
        out.push("the task they asked for (add_task)");
    }
    let writes = [
        "add_to_app",
        "update_app_item",
        "remove_app_item",
        "import_into_app",
    ];
    // Still not covered once a task is counted, it's about their app's data, and nothing
    // was written there.
    let mut with_task = called.to_vec();
    with_task.push("add_task".into());
    if route(&[ask]).contains(&"appdata") && !has(&writes) && !request_covered(ask, &with_task) {
        out.push("saving it in their app (add_to_app or update_app_item)");
    }
    out
}

/// Last message verbatim count, and the budget (chars) for everything older.
pub const KEEP_VERBATIM: usize = 8;
pub const OLDER_BUDGET: usize = 6_000;
const OLDER_MSG_MAX: usize = 400;

/// Keep the last [`KEEP_VERBATIM`] messages as they are. Everything older is folded into
/// one short digest, marked as already handled so the model doesn't redo it, with each
/// message trimmed and the oldest dropped past [`OLDER_BUDGET`].
pub fn compact_history(history: Vec<ChatMessage>) -> Vec<ChatMessage> {
    if history.len() <= KEEP_VERBATIM {
        return history;
    }
    let mut split = history.len() - KEEP_VERBATIM;
    // The verbatim part must start with the operator's message.
    while split < history.len() && history[split].role != Role::User {
        split += 1;
    }
    let (older, recent) = history.split_at(split);
    let mut lines: Vec<String> = Vec::new();
    let mut used = 0usize;
    for m in older.iter().rev() {
        let who = if m.role == Role::User {
            "Operator"
        } else {
            "Kestrel"
        };
        let line = format!(
            "{who}: {}",
            trim_to(&m.content.replace('\n', " "), OLDER_MSG_MAX)
        );
        if used + line.len() > OLDER_BUDGET {
            break;
        }
        used += line.len();
        lines.push(line);
    }
    if lines.is_empty() {
        return recent.to_vec();
    }
    lines.reverse();
    let mut out = vec![
        ChatMessage {
            role: Role::User,
            content: format!(
                "[Earlier in this conversation — already handled, for context only. Don't act on it again.]\n{}",
                lines.join("\n")
            ),
        },
        ChatMessage {
            role: Role::Assistant,
            content: "Noted.".into(),
        },
    ];
    out.extend(recent.iter().cloned());
    out
}

fn trim_to(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.len() <= max {
        return s.to_string();
    }
    let mut cut = max;
    while !s.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{} …[trimmed]", s[..cut].trim_end())
}

#[cfg(test)]
mod tests {
    #[test]
    fn summary_claims_match_calls() {
        let one = vec!["create_app".to_string(), "schedule_routine".to_string()];
        let said = "Set up:\n- Apps: Clients, Bills\n- Routines: Today's Cleans… Bill Clients every other Friday… Chase Unpaid every morning\n- Look: daylight with a fresh green accent";
        let left = super::claimed_unbuilt(said, &one);
        assert_eq!(left.len(), 2, "{left:?}");
        let all = vec![
            "create_app".to_string(),
            "schedule_routine".to_string(),
            "schedule_routine".to_string(),
            "schedule_routine".to_string(),
            "set_appearance".to_string(),
        ];
        assert!(super::claimed_unbuilt(said, &all).is_empty());
        let listed =
            "**Routines**\n- Today's Cleans at 7:00 AM\n- Bill Clients every other Fri\n\nDone.";
        assert_eq!(super::claimed_unbuilt(listed, &one).len(), 1);
        assert!(
            super::claimed_unbuilt(said, &[]).is_empty(),
            "a plain answer isn't checked"
        );
    }

    use super::*;

    #[test]
    fn routes_by_what_the_request_is_about() {
        assert!(route(&["Remind me Friday to order samples"]).is_empty());
        assert_eq!(route(&["Build me an app called Price Log"]), vec!["build"]);
        assert_eq!(route(&["Make my accent color green"]), vec!["look"]);
        assert!(route(&["Every day at 9am, remind me to check offers"]).contains(&"schedule"));
        assert!(route(&["Make it a rule: never send messages as me"]).contains(&"rules"));
        // "yes do it" keeps the groups the previous message was about.
        assert_eq!(route(&["Build me a habit tracker?", "yes"]), vec!["build"]);
        let t = tools_for(&["look"]);
        assert!(
            t.contains(&"set_appearance") && t.contains(&"add_task") && !t.contains(&"create_app")
        );
        assert!(routed("create_app") && !routed("mcp__github__issue"));
        // Getting paid: a link, and emailing it, both come in.
        let g = route(&["Send Ana a payment link for the $250 deposit"]);
        assert!(g.contains(&"payments") && g.contains(&"message"), "{g:?}");
        let t = tools_for(&g);
        assert!(t.contains(&"create_payment_link") && t.contains(&"send_email"));
        assert!(route(&["Email Jane her invoice"]).contains(&"payments"));
        let called = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let ask = "I sell cards, remember that, and build me an inventory app";
        assert!(
            !request_covered(ask, &called(&["remember"])),
            "the app is still to do"
        );
        assert!(request_covered(ask, &called(&["remember", "create_app"])));
        // Review 135: a day's log or one payment isn't done by remembering it.
        let log = "Mon: shot a full session for the Nguyens, they paid the $175 deposit last week.";
        assert!(!request_covered(log, &called(&["remember"])));
        assert!(request_covered(log, &called(&["add_to_app"])));
        assert!(!request_covered(
            "Tue: booked a mini for Carla on Sat Dec 19",
            &called(&["remember"])
        ));
        assert!(request_covered(
            "I take a 50% deposit when they book",
            &called(&["remember"])
        ));
        let import = "Import my eBay export into a Sales app";
        assert!(!request_covered(import, &called(&["create_app"])));
        assert!(request_covered(
            import,
            &called(&["create_app", "import_into_app"])
        ));
        assert!(request_covered(
            "Remember I ship Fridays",
            &called(&["remember"])
        ));
        // Items in the ask: building an empty app isn't the job.
        assert!(!request_covered(
            "Add to my inventory: Charizard ex 199/165, paid $240; Pikachu VMAX, paid $95.",
            &called(&["create_app"])
        ));
        assert!(!request_covered(
            "I sold the Umbreon on eBay for $780, ship by Thursday.",
            &called(&["read_app"])
        ));
        assert!(!request_covered(
            "I sold the Umbreon on eBay for $780, ship by Thursday.",
            &called(&["update_app_item"])
        ));
        assert!(request_covered(
            "I sold the Umbreon on eBay for $780, ship by Thursday.",
            &called(&["update_app_item", "add_task"])
        ));
        assert!(
            is_go_ahead("Build it.")
                && is_go_ahead("yes, go ahead")
                && !is_go_ahead("Build me an app for my mileage and a widget for today's total")
        );
        let plan = "1. Card Inventory app\n2. Ship Days widget\n3. A routine every Monday at 9:00\n4. Rule card: never send a listing without asking\n5. A Lister specialist";
        assert_eq!(plan_missing(plan, &called(&["create_app"])).len(), 4);
        assert!(plan_missing(
            plan,
            &called(&[
                "create_app",
                "create_widget",
                "schedule_routine",
                "propose_rule",
                "create_agent"
            ])
        )
        .is_empty());
        assert!(plan_missing("", &called(&[])).is_empty());
        let sold = "I sold the Umbreon on eBay for $780, ship by Thursday.";
        assert_eq!(missing_work(sold, &called(&["update_app_item"])).len(), 1);
        assert_eq!(missing_work(sold, &called(&["read_app"])).len(), 2);
        assert!(missing_work(sold, &called(&["update_app_item", "add_task"])).is_empty());
        let paid = "Priya paid. Mark her paid and close her task";
        assert!(!request_covered(paid, &called(&["update_app_item"])));
        assert_eq!(missing_work(paid, &called(&["update_app_item"])).len(), 1);
        assert!(request_covered(
            paid,
            &called(&["update_app_item", "complete_task"])
        ));
        // What the app is for, not data to add: done once it's built.
        assert!(request_covered(
            "Build me a small app to log my car mileage: date, miles, purpose.",
            &called(&["create_app"])
        ));
        assert!(!request_covered(
            "Log 40 miles to the post office in my Mileage app",
            &called(&["read_app"])
        ));
    }

    #[test]
    fn compaction_keeps_recent_turns_and_trims_old_ones() {
        let msg = |i: usize| ChatMessage {
            role: if i.is_multiple_of(2) {
                Role::User
            } else {
                Role::Assistant
            },
            content: format!("{i} {}", "word ".repeat(300)),
        };
        let h: Vec<_> = (0..40).map(msg).collect();
        let c = compact_history(h.clone());
        assert_eq!(c.first().unwrap().role, Role::User);
        assert!(c[0]
            .content
            .starts_with("[Earlier in this conversation — already handled"));
        assert_eq!(c[1].role, Role::Assistant);
        assert_eq!(
            c[2].role,
            Role::User,
            "verbatim part starts with the operator"
        );
        let tail: Vec<_> = c.iter().rev().take(KEEP_VERBATIM).collect();
        assert!(
            tail.iter().all(|m| m.content.len() > 1000),
            "recent kept whole"
        );
        assert!(c[0].content.len() <= OLDER_BUDGET + 200);
        let full: usize = h.iter().map(|m| m.content.len()).sum();
        let now: usize = c.iter().map(|m| m.content.len()).sum();
        assert!(now * 3 < full, "{now} vs {full}");
        assert_eq!(compact_history(h[..5].to_vec()).len(), 5);
    }
}
