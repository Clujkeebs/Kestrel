//! Web search for agents, without a key: DuckDuckGo Lite, then DuckDuckGo's HTML page, then
//! Bing's RSS results. Plain HTTP from Rust (no browser to get bot-blocked), results trimmed to
//! title, address and snippet. Results are outside content: callers mark them untrusted.

use serde::Serialize;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    unescape(out.split_whitespace().collect::<Vec<_>>().join(" ").trim())
}

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let a = s.find(open)? + open.len();
    let b = s[a..].find(close)? + a;
    Some(&s[a..b])
}

/// Items from a Bing RSS page.
pub fn parse_bing_rss(xml: &str) -> Vec<Hit> {
    xml.split("<item>")
        .skip(1)
        .filter_map(|item| {
            let title = strip_tags(between(item, "<title>", "</title>")?);
            let url = unescape(between(item, "<link>", "</link>")?.trim());
            // RSS escapes the markup inside: unescape first, then drop the tags.
            let snippet = between(item, "<description>", "</description>")
                .map(|d| strip_tags(&unescape(d)))
                .unwrap_or_default();
            url.starts_with("http").then_some(Hit {
                title,
                url,
                snippet,
            })
        })
        .collect()
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Organic results from DuckDuckGo's HTML page (ads skipped).
pub fn parse_ddg_html(html: &str) -> Vec<Hit> {
    html.split("class=\"result__a\"")
        .skip(1)
        .filter_map(|chunk| {
            let href = unescape(between(chunk, "href=\"", "\"")?);
            if href.contains("ad_domain=") || href.contains("/y.js") {
                return None;
            }
            let url = match href.split_once("uddg=") {
                Some((_, rest)) => pct_decode(rest.split('&').next().unwrap_or(rest)),
                None => href.clone(),
            };
            let title = strip_tags(between(chunk, ">", "</a>")?);
            let snippet = between(chunk, "class=\"result__snippet\"", "</a>")
                .and_then(|s| s.split_once('>').map(|(_, t)| t))
                .map(strip_tags)
                .unwrap_or_default();
            url.starts_with("http").then_some(Hit {
                title,
                url,
                snippet,
            })
        })
        .collect()
}

/// Results from DuckDuckGo Lite: `class='result-link'` anchors, each followed by a snippet.
pub fn parse_ddg_lite(html: &str) -> Vec<Hit> {
    let parts: Vec<&str> = html.split("class='result-link'").collect();
    let mut out = Vec::new();
    for i in 1..parts.len() {
        // The href sits just before the class attribute, at the end of the previous part.
        let prev = parts[i - 1];
        let Some(h) = prev.rfind("href=\"") else {
            continue;
        };
        let href = unescape(prev[h + 6..].split('"').next().unwrap_or_default());
        if href.contains("ad_domain=") || href.contains("/y.js") || !href.starts_with("http") {
            continue;
        }
        let chunk = parts[i];
        let title = strip_tags(between(chunk, ">", "</a>").unwrap_or_default());
        let snippet = between(chunk, "class='result-snippet'>", "</td>")
            .map(strip_tags)
            .unwrap_or_default();
        out.push(Hit {
            title,
            url: href,
            snippet,
        });
    }
    out
}

fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Search the web. Up to 8 results.
pub async fn search(query: &str) -> Result<Vec<Hit>, String> {
    let q = query.trim();
    if q.is_empty() || q.chars().count() > 300 {
        return Err("A search needs 1–300 characters.".into());
    }
    let http = reqwest::Client::builder()
        .user_agent(UA)
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    // DuckDuckGo Lite first (best results for plain requests), then its HTML page, then Bing.
    let get = |url: String| {
        let http = http.clone();
        async move {
            match http.get(&url).send().await {
                Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
                _ => String::new(),
            }
        }
    };
    let mut hits =
        parse_ddg_lite(&get(format!("https://lite.duckduckgo.com/lite/?q={}", encode(q))).await);
    if hits.is_empty() {
        hits = parse_ddg_html(
            &get(format!("https://html.duckduckgo.com/html/?q={}", encode(q))).await,
        );
    }
    if hits.is_empty() {
        hits = parse_bing_rss(
            &get(format!(
                "https://www.bing.com/search?format=rss&count=10&q={}",
                encode(q)
            ))
            .await,
        );
    }
    if hits.is_empty() {
        return Err("The search engines didn't answer. Try other words, or open a site you know with browse.".into());
    }
    hits.truncate(8);
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bing_rss() {
        let xml = "<rss><channel><title>Bing: x</title><item><title>Run a shop &amp; ship</title><link>https://example.com/a?b=1&amp;c=2</link><description>How sellers &lt;b&gt;ship&lt;/b&gt; fast</description></item><item><title>No link</title></item></channel></rss>";
        let h = parse_bing_rss(xml);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].title, "Run a shop & ship");
        assert_eq!(h[0].url, "https://example.com/a?b=1&c=2");
        assert_eq!(h[0].snippet, "How sellers ship fast");
    }

    #[test]
    fn reads_ddg_lite() {
        let html = r#"<tr><td><a rel="nofollow" href="https://www.nextlevelapparel.com/p/9307" class='result-link'>Heavyweight Hoodie - <b>9307</b></a></td></tr>
<tr><td class='result-snippet'>
  Soft <b>fleece</b> &amp; quality construction.
</td></tr>
<a rel="nofollow" href="https://duckduckgo.com/y.js?ad_domain=x" class='result-link'>Ad</a>"#;
        let h = parse_ddg_lite(html);
        assert_eq!(h.len(), 1, "{h:?}");
        assert_eq!(h[0].url, "https://www.nextlevelapparel.com/p/9307");
        assert_eq!(h[0].title, "Heavyweight Hoodie - 9307");
        assert_eq!(h[0].snippet, "Soft fleece & quality construction.");
    }

    #[test]
    fn reads_ddg_and_skips_ads() {
        let html = r#"<a rel="nofollow" class="result__a" href="https://duckduckgo.com/y.js?ad_domain=x.com">Ad</a>
<a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fwww.reddit.com%2Fr%2Fflipping%2F&amp;rut=1">Selling from my <b>iPad</b></a>
<a class="result__snippet" href="x">I run my whole <b>reseller</b> business</a>"#;
        let h = parse_ddg_html(html);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].url, "https://www.reddit.com/r/flipping/");
        assert_eq!(h[0].title, "Selling from my iPad");
        assert_eq!(h[0].snippet, "I run my whole reseller business");
        assert_eq!(encode("ipad & cards"), "ipad+%26+cards");
    }
}
