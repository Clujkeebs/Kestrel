//! Model providers Kestrel can talk to.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Anthropic,
    Openai,
    Google,
    Xai,
    /// Kilo Gateway: OpenAI-compatible access to hundreds of models, including free ones.
    Kilo,
    /// OpenRouter: one account (sign in with OpenRouter) for Claude, GPT, Gemini, Grok and more.
    Openrouter,
    Ollama,
}

impl Provider {
    pub const ALL: [Provider; 7] = [
        Provider::Anthropic,
        Provider::Openai,
        Provider::Google,
        Provider::Xai,
        Provider::Kilo,
        Provider::Openrouter,
        Provider::Ollama,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::Openai => "openai",
            Provider::Google => "google",
            Provider::Xai => "xai",
            Provider::Kilo => "kilo",
            Provider::Openrouter => "openrouter",
            Provider::Ollama => "ollama",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Anthropic => "Anthropic",
            Provider::Openai => "OpenAI",
            Provider::Google => "Google",
            Provider::Xai => "xAI",
            Provider::Kilo => "Kilo Gateway",
            Provider::Openrouter => "OpenRouter",
            Provider::Ollama => "Ollama",
        }
    }

    /// Ollama is local and keyless: the vault stores its endpoint instead.
    pub fn uses_endpoint(self) -> bool {
        matches!(self, Provider::Ollama)
    }

    /// Kilo Gateway serves its free models without a key (rate-limited per IP), so a new
    /// user can start before they have any AI account.
    pub fn free_without_key(self) -> bool {
        matches!(self, Provider::Kilo)
    }

    /// The free model a keyless Kilo account starts on: Kilo routes it to a free model.
    pub const KILO_FREE_DEFAULT: &'static str = "kilo-auto/free";
    /// Free models checked to call tools reliably. Kilo's auto-router sometimes lands on
    /// one that can't; agent turns retry here when that happens (see `agent::run`).
    /// Lightning first: the super-vl model took 30–190 s a step, so a new user waited minutes
    /// for the setup guide's first answer (lightning answered the same request in 5 s).
    pub const KILO_FREE_TOOL_MODEL: &'static str = "nvidia/nemotron-3.5-lightning:free";
    /// Free Kilo models that call tools, tried in this order when the one in use is busy,
    /// failing or gone. Ends on the auto-router, which Kilo keeps pointed at what's up.
    pub const KILO_FREE_FALLBACKS: &'static [&'static str] = &[
        "nvidia/nemotron-3.5-lightning:free",
        "nvidia/nemotron-3.5-super-vl:free",
        "baidu/ernie-5.5-flash-preview:free",
        "reflection/beam-free",
        "kilo-auto/free",
    ];

    /// A model on Kilo's free tier (no key needed).
    pub fn is_kilo_free(model: &str) -> bool {
        model == Self::KILO_FREE_DEFAULT
            || model.ends_with(":free")
            || Self::KILO_FREE_FALLBACKS.contains(&model)
    }

    pub fn parse(s: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.id() == s)
    }

    /// Best guess at who serves a model id ("claude-…" → Anthropic, "llama3.2:latest" → Ollama…).
    pub fn for_model(model: &str) -> Option<Provider> {
        let m = model.to_ascii_lowercase();
        // "vendor/model[:tag]" ids (e.g. "z-ai/glm-5:free") are gateway models.
        if m.starts_with("kilo/") || (m.contains('/') && !m.starts_with("local:")) {
            return Some(Provider::Kilo);
        }
        if m.starts_with("claude") {
            Some(Provider::Anthropic)
        } else if m.starts_with("gpt")
            || m.starts_with("chatgpt")
            || (m.starts_with('o') && m.chars().nth(1).is_some_and(|c| c.is_ascii_digit()))
        {
            Some(Provider::Openai)
        } else if m.starts_with("gemini") || m.starts_with("gemma") {
            Some(Provider::Google)
        } else if m.starts_with("grok") {
            Some(Provider::Xai)
        } else if m.starts_with("local:")
            || m.contains(':')
            || m.starts_with("llama")
            || m.starts_with("qwen")
            || m.starts_with("mistral")
        {
            Some(Provider::Ollama)
        } else {
            None
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}
