//! The connector catalog: services people use with their assistants, and exactly how each
//! one connects today (checked Nov 2026 against the MCP registry and vendor docs — see
//! docs/COMPETITORS.md). Only remote connectors with an open sign-in, an API key or no
//! sign-in are listed as one-step; services whose own connector needs a vendor-approved app
//! (Gmail, Calendar, Slack, Shopify…) say honestly that they come through Zapier for now.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    /// The connector's name in Kestrel (lowercase-with-dashes).
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub blurb: &'static str,
    /// Remote MCP address.
    pub url: &'static str,
    /// "oauth" (sign in) | "bearer" (paste an API key) | "none".
    pub auth: &'static str,
    /// For "bearer": what the key is called and where to get it.
    pub key_help: &'static str,
    /// Read-only by default: its tools only read, so they run without asking.
    pub read_only: bool,
}

/// A service with no open connector of its own yet, and the way to reach it today.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Indirect {
    pub name: &'static str,
    pub category: &'static str,
    pub via: &'static str,
    pub why: &'static str,
}

#[allow(clippy::too_many_arguments)]
const fn e(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    blurb: &'static str,
    url: &'static str,
    auth: &'static str,
    key_help: &'static str,
    read_only: bool,
) -> CatalogEntry {
    CatalogEntry {
        id,
        name,
        category,
        blurb,
        url,
        auth,
        key_help,
        read_only,
    }
}

pub const CATALOG: &[CatalogEntry] = &[
    e("zapier", "Zapier", "Everything else", "One connector for 8,000 apps: Gmail, Google Sheets and Calendar, Shopify, Etsy, eBay, Slack, HubSpot… Pick the actions in Zapier.", "https://mcp.zapier.com/api/v1/connect", "oauth", "", false),
    e("notion", "Notion", "Notes & docs", "Search, read and write your Notion pages and databases.", "https://mcp.notion.com/mcp", "oauth", "", false),
    e("linear", "Linear", "Projects", "Issues, projects and cycles.", "https://mcp.linear.app/mcp", "oauth", "", false),
    e("atlassian", "Jira & Confluence", "Projects", "Jira issues and Confluence pages.", "https://mcp.atlassian.com/v1/mcp", "oauth", "", false),
    e("todoist", "Todoist", "Tasks", "Your Todoist tasks and projects.", "https://ai.todoist.net/mcp", "oauth", "", false),
    e("stripe", "Stripe", "Money", "Payments, customers, invoices and payouts.", "https://mcp.stripe.com", "oauth", "", false),
    e("paypal", "PayPal", "Money", "Orders, invoices and transactions.", "https://mcp.paypal.com/mcp", "oauth", "", false),
    e("github", "GitHub", "Code", "Repositories, issues and pull requests.", "https://api.githubcopilot.com/mcp/", "bearer", "A personal access token from github.com → Settings → Developer settings → Personal access tokens.", false),
    e("supabase", "Supabase", "Code", "Your Supabase projects and databases.", "https://mcp.supabase.com/mcp", "oauth", "", false),
    e("sentry", "Sentry", "Code", "Errors and issues in your apps.", "https://mcp.sentry.dev/mcp", "oauth", "", true),
    e("exa", "Exa search", "Research", "Web search built for agents (free at a rate limit).", "https://mcp.exa.ai/mcp", "none", "", true),
    e("firecrawl", "Firecrawl", "Research", "Read whole websites as clean text.", "https://mcp.firecrawl.dev/v2/mcp", "bearer", "An API key from firecrawl.dev → Dashboard → API keys.", true),
    e("apify", "Apify", "Research", "Thousands of ready-made scrapers (marketplaces, maps, social).", "https://mcp.apify.com", "bearer", "An API token from console.apify.com → Settings → Integrations.", false),
];

pub const INDIRECT: &[Indirect] = &[
    Indirect { name: "Gmail", category: "Email", via: "zapier", why: "A direct Google sign-in needs Kestrel's own Google-verified app, which isn't set up yet. Reading your inbox and email triggers already work with an app password (Routines → Email)." },
    Indirect { name: "Google Calendar", category: "Calendar", via: "zapier", why: "Reading it works now without Zapier: Settings → Connections → Calendars, with its private iCal link. Adding events goes through Zapier until Kestrel's Google app is verified." },
    Indirect { name: "Google Sheets & Drive", category: "Files", via: "zapier", why: "Same as Gmail." },
    Indirect { name: "Shopify", category: "Selling", via: "zapier", why: "Shopify's store connector needs an approved app." },
    Indirect { name: "Etsy", category: "Selling", via: "zapier", why: "Etsy has no connector that can act on a shop yet." },
    Indirect { name: "eBay", category: "Selling", via: "zapier", why: "eBay has no hosted connector; its open-source one runs on the server owner's computer." },
    Indirect { name: "Slack", category: "Messages", via: "zapier", why: "Slack's connector needs an app approved by your workspace admin." },
    Indirect { name: "HubSpot", category: "Customers", via: "zapier", why: "HubSpot's connector needs a registered app." },
    Indirect { name: "Dropbox", category: "Files", via: "zapier", why: "Dropbox's connector only signs in partner apps it has approved, and Kestrel isn't one yet." },
    Indirect { name: "Square", category: "Money", via: "zapier", why: "Square's connector only signs in apps on its approved list, and Kestrel isn't on it yet." },
    Indirect { name: "Instagram & TikTok", category: "Social", via: "zapier", why: "Neither has an official connector for posting yet." },
];

pub fn entry(id: &str) -> Option<&'static CatalogEntry> {
    CATALOG.iter().find(|c| c.id == id)
}

/// The connector config for a catalog entry (API keys go in its first env key).
pub fn config_for(c: &CatalogEntry) -> crate::mcp::McpServerConfig {
    crate::mcp::McpServerConfig {
        name: c.id.to_string(),
        command: String::new(),
        url: c.url.to_string(),
        auth: c.auth.to_string(),
        args: vec![],
        env_keys: if c.auth == "bearer" {
            vec!["API_KEY".into()]
        } else {
            vec![]
        },
        trust: if c.read_only {
            "read".into()
        } else {
            "ask".into()
        },
        enabled: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_is_a_valid_remote_connector() {
        let mut seen = std::collections::HashSet::new();
        for c in CATALOG {
            assert!(seen.insert(c.id), "duplicate {}", c.id);
            assert!(c.url.starts_with("https://"), "{}", c.id);
            assert!(matches!(c.auth, "oauth" | "bearer" | "none"));
            assert_eq!(c.auth == "bearer", !c.key_help.is_empty(), "{}", c.id);
            crate::mcp::validate_config(&config_for(c)).unwrap();
        }
        assert!(INDIRECT.iter().all(|i| entry(i.via).is_some()));
    }
}
