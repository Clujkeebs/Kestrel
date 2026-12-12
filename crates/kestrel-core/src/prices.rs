//! Sold prices for collectibles (trading cards, video games, Funko, comics, LEGO) from
//! PriceCharting's public pages: prices by grade, how often it sells, and recent sales with
//! dates. eBay blocks plain server requests, so this is the reliable source for "what did it
//! sell for". Output is outside content: callers mark it untrusted.

use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";
const BASE: &str = "https://www.pricecharting.com";

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub title: String,
    pub set: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sale {
    pub date: String,
    pub title: String,
    pub price: String,
}

fn text(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn rows(html: &str) -> Vec<&str> {
    html.split("<tr")
        .skip(1)
        .map(|r| r.split("</tr>").next().unwrap_or(""))
        .collect()
}

/// Products in a search results page (title, set, address).
pub fn parse_search(html: &str) -> Vec<Match> {
    rows(html)
        .into_iter()
        .filter(|r| r.contains("id=\"product-") || r.contains("data-product="))
        .filter_map(|r| {
            let title_cell = r.split("class=\"title\"").nth(1)?;
            let link = title_cell.split("<a").nth(1)?;
            let href = link.split("href=\"").nth(1)?.split('"').next()?;
            let name = link.split_once('>')?.1.split("</a>").next()?;
            let set = title_cell
                .split("console-in-title")
                .nth(1)
                .map(|x| text(&format!("<x{}", x.split("</a>").next().unwrap_or(""))))
                .unwrap_or_default();
            let href = href.replace("&amp;", "&");
            let href = href.as_str();
            let url = if href.starts_with("http") {
                href.to_string()
            } else {
                format!("{BASE}{href}")
            };
            Some(Match {
                title: text(name),
                set: set.trim_start_matches(['"', '>']).trim().to_string(),
                url,
            })
        })
        .take(5)
        .collect()
}

/// A product page: (grade, price) pairs from the price table, and recent sales.
pub fn parse_product(html: &str) -> (Vec<(String, String)>, Vec<Sale>) {
    let mut grades = Vec::new();
    if let Some(box_) = html.split("id=\"price_data\"").nth(1) {
        let box_ = box_.split("</table>").next().unwrap_or("");
        let heads: Vec<String> = box_
            .split("<th")
            .skip(1)
            .map(|h| text(&format!("<{}", h.split("</th>").next().unwrap_or(""))))
            .filter(|h| !h.is_empty())
            .collect();
        let prices: Vec<String> = box_
            .split("class=\"price js-price\"")
            .skip(1)
            .map(|p| text(&format!("<x{}", p.split("</span>").next().unwrap_or(""))))
            .collect();
        for (h, p) in heads.iter().zip(prices.iter()) {
            if p.starts_with('$') && !grades.iter().any(|(g, _): &(String, String)| g == h) {
                grades.push((h.clone(), p.clone()));
            }
        }
    }
    let mut sales = Vec::new();
    // The sales tables themselves (the same names also appear on the tab buttons above).
    for part in [
        "class=\"completed-auctions-used",
        "class=\"completed-auctions-graded",
    ] {
        if let Some(seg) = html.split(part).nth(1) {
            let seg = seg.split("</table>").next().unwrap_or("");
            for r in rows(seg).into_iter().take(9) {
                let cells: Vec<String> = r
                    .split("<td")
                    .skip(1)
                    .map(|c| text(&format!("<x{c}")))
                    .collect();
                let date = cells
                    .iter()
                    .find(|c| c.len() == 10 && c.as_bytes()[4] == b'-')
                    .cloned();
                let price = cells.iter().rev().find(|c| c.starts_with('$')).cloned();
                let title = cells
                    .iter()
                    .filter(|c| c.len() > 12 && !c.starts_with('$'))
                    // The longest cell is the listing title, minus the site's photo-subscription note.
                    .map(|c| c.rsplit(" OK ").next().unwrap_or(c).trim().to_string())
                    .max_by_key(|c| c.len());
                if let (Some(date), Some(price)) = (date, price) {
                    let title = title.unwrap_or_default();
                    let title = title.split(" OK ").last().unwrap_or(&title).to_string();
                    let title = if title.contains("Subscribe (") || title.contains("Time Warp") {
                        "(title not shown)".to_string()
                    } else {
                        title
                    };
                    sales.push(Sale { date, title, price });
                }
            }
        }
    }
    sales.sort_by(|a, b| b.date.cmp(&a.date));
    sales.truncate(12);
    (grades, sales)
}

/// The match whose card number (and then most words) fit the query best.
pub fn best_match(found: &[Match], query: &str) -> Option<usize> {
    let q = query.to_lowercase();
    let number: Option<String> = q
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '/')
        .find_map(|w| {
            let n = w.split('/').next().unwrap_or(w).trim_start_matches('#');
            (!n.is_empty() && n.len() <= 4 && n.chars().all(|c| c.is_ascii_digit()))
                .then(|| n.to_string())
        });
    let words: Vec<&str> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1 && !w.chars().all(|c| c.is_ascii_digit()))
        .collect();
    let score = |m: &Match| -> i64 {
        let t = format!("{} {}", m.title, m.set).to_lowercase();
        let num = number.as_ref().is_some_and(|n| {
            t.split(|c: char| !c.is_ascii_alphanumeric()).any(|tok| {
                tok.trim_start_matches('0') == n.trim_start_matches('0') && !tok.is_empty()
            })
        });
        let overlap = words.iter().filter(|w| t.contains(*w)).count() as i64;
        // Words the title has that the query doesn't ("mega", "x") count a little against it.
        let extra = m
            .title
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() > 1 && !w.chars().all(|c| c.is_ascii_digit()) && !q.contains(*w))
            .count() as i64;
        (if num { 100 } else { 0 }) + overlap * 3 - extra
    };
    (0..found.len()).max_by_key(|&i| (score(&found[i]), -(i as i64)))
}

fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Sold prices for `query` as plain text for an agent, with the source address.
pub async fn sold_prices(query: &str) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() || q.chars().count() > 200 {
        return Err(
            "Say what to price in 1–200 characters, e.g. Umbreon VMAX 215 Evolving Skies.".into(),
        );
    }
    let http = reqwest::Client::builder()
        .user_agent(UA)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let get = |url: String| {
        let http = http.clone();
        async move {
            match http.get(&url).send().await {
                Ok(r) if r.status().is_success() => Ok(r.text().await.unwrap_or_default()),
                Ok(r) => Err(format!("PriceCharting answered {}.", r.status())),
                Err(e) => Err(format!("PriceCharting didn't answer ({e}).")),
            }
        }
    };
    let page = get(format!(
        "{BASE}/search-products?q={}&type=prices",
        encode(q)
    ))
    .await?;
    // A single exact hit redirects straight to the product page.
    let (product_url, others, page) = if page.contains("id=\"price_data\"") {
        (
            format!("{BASE}/search-products?q={}", encode(q)),
            Vec::new(),
            page,
        )
    } else {
        let mut found = parse_search(&page);
        // The right card is the one with the asked-for number ("199/165" → "#199"), not
        // whichever the site lists first ("Mega Charizard X ex #125").
        if let Some(i) = best_match(&found, q) {
            let m = found.remove(i);
            found.insert(0, m);
        }
        let Some(first) = found.first().cloned() else {
            return Ok(format!("No sold prices found for “{q}” on PriceCharting (it covers trading cards, video games, Funko, comics and LEGO). Try the card number and set, or use web_search for other items."));
        };
        let product = get(first.url.clone()).await?;
        (
            first.url.clone(),
            found.into_iter().skip(1).collect(),
            product,
        )
    };
    let (grades, sales) = parse_product(&page);
    let mut out = format!(
        "Sold prices from PriceCharting (recent eBay and marketplace sales), {product_url}\n"
    );
    if grades.is_empty() && sales.is_empty() {
        out.push_str("No price data on that page.\n");
    }
    if !grades.is_empty() {
        out.push_str("Current price by condition: ");
        out.push_str(
            &grades
                .iter()
                .map(|(g, p)| format!("{g} {p}"))
                .collect::<Vec<_>>()
                .join(" · "),
        );
        out.push('\n');
    }
    if !sales.is_empty() {
        out.push_str("Recent sales:\n");
        for s in &sales {
            out.push_str(&format!("- {} {} — {}\n", s.date, s.price, s.title));
        }
    }
    if !others.is_empty() {
        out.push_str("Other matches (if this isn't the right one, ask again with its name): ");
        out.push_str(
            &others
                .iter()
                .map(|m| format!("{} ({})", m.title, m.set))
                .collect::<Vec<_>>()
                .join("; "),
        );
        out.push('\n');
    }
    out.push_str(&format!(
        "Checked {}. In the answer: link the page, say the date, and use these grade names as they are (Ungraded, Grade 9, PSA 10…), not a mix.\n",
        chrono::Utc::now().format("%b %-d, %Y")
    ));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_search_results_and_a_product_page() {
        let search = r#"<table id="games_table"><thead><tr><th>Title</th></tr></thead>
<tr id="product-2513024" data-product="2513024"><td class="image"></td><td class="title"> <a href="https://www.pricecharting.com/game/pokemon-evolving-skies/umbreon-vmax-215" title="2513024"> Umbreon VMAX #215</a> <div class="console-in-title"> <a href="/console/pokemon-evolving-skies"> Pokemon Evolving Skies </a> <div> </td><td class="price numeric used_price"><span class="js-price">$1,465.58</span></td></tr>
<tr id="product-1" data-product="1"><td class="title"><a href="/game/x/y">Umbreon V #94</a><div class="console-in-title"><a>Pokemon Evolving Skies</a></div></td></tr></table>"#;
        let m = parse_search(search);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].title, "Umbreon VMAX #215");
        assert_eq!(m[0].set, "Pokemon Evolving Skies");
        assert_eq!(m[1].url, "https://www.pricecharting.com/game/x/y");

        let product = r#"<table id="price_data" class="info_box"><thead><tr><th>Ungraded</th><th>Grade 9</th><th>PSA 10</th></tr></thead><tbody><tr>
<td><span class="price js-price">$1,465.58</span></td><td><span class="price js-price">$1,832.50</span></td><td><span class="price js-price">$3,390.31</span></td></tr></tbody></table>
<div class="completed-auctions-graded hidden"><table><tr><th>Sale Date</th><th>Title</th><th>Price</th></tr>
<tr><td class="date">2026-11-29</td><td class="title"><a>Pokemon Umbreon Vmax 215/203 Evolving Skies PSA9 English</a> [eBay]</td><td class="numeric"><span class="js-price">$1,810.00</span></td></tr></table></div>"#;
        let (g, s) = parse_product(product);
        assert_eq!(
            g,
            vec![
                ("Ungraded".into(), "$1,465.58".into()),
                ("Grade 9".into(), "$1,832.50".into()),
                ("PSA 10".into(), "$3,390.31".into())
            ]
        );
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].date, "2026-11-29");
        assert_eq!(s[0].price, "$1,810.00");
        assert!(s[0].title.contains("PSA9"), "{:?}", s[0]);
    }

    /// Live: `cargo test -p kestrel-core live_sold_prices -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn live_sold_prices() {
        let out = sold_prices("Charizard ex 199/165 SIR").await.unwrap();
        println!("{out}");
        assert!(
            out.contains("PSA 10") && out.contains("Recent sales"),
            "{out}"
        );
    }

    #[test]
    fn picks_the_card_with_the_asked_number() {
        let m = |t: &str| Match {
            title: t.into(),
            set: "Pokemon".into(),
            url: String::new(),
        };
        let found = vec![
            m("Mega Charizard X ex #125"),
            m("Charizard ex #199"),
            m("Charizard ex #223"),
        ];
        assert_eq!(best_match(&found, "Charizard ex 199/165 SIR"), Some(1));
        assert_eq!(best_match(&found, "charizard ex"), Some(1));
    }
}
