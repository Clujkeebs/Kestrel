//! Calendars by their private iCal link (Google Calendar, iCloud, Outlook all offer one):
//! read-only, no vendor-approved app needed. Links are secrets (anyone with one can read the
//! calendar), so they live in the vault; the UI and agents only ever see the calendar's name.
//! Fetches go only to public https hosts, pinned to the address that was checked.

use crate::clock::Zone;
use crate::realms::RealmStore;
use chrono::{Datelike, Duration as CDuration, NaiveDate, NaiveDateTime, TimeZone, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

const LIST_KEY: &str = "calendar.feeds";
const MAX_FEEDS: usize = 8;
const MAX_BYTES: usize = 5 * 1024 * 1024;
/// A fetched calendar is reused this long (Today, the agent and widgets ask often).
const CACHE_MS: i64 = 5 * 60_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pub name: String,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub calendar: String,
    pub title: String,
    /// Start and end (ms). All-day events run from local midnight to the next.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub location: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Events {
    pub events: Vec<Event>,
    /// Calendars that couldn't be read just now, with why.
    pub errors: Vec<String>,
}

fn secret_name(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("calendar.{slug}")
}

pub fn feeds(store: &RealmStore) -> Vec<Feed> {
    store
        .setting(LIST_KEY)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

fn save_feeds(store: &RealmStore, list: &[Feed]) -> Result<(), String> {
    store
        .set_setting(LIST_KEY, &serde_json::to_string(list).unwrap_or_default())
        .map_err(|e| e.to_string())
}

/// `webcal://…` is the same address over https.
fn normalize(url: &str) -> Result<reqwest::Url, String> {
    let url = url.trim();
    let url = url
        .strip_prefix("webcal://")
        .map(|r| format!("https://{r}"))
        .unwrap_or_else(|| url.to_string());
    let u = reqwest::Url::parse(&url).map_err(|_| {
        "That isn't a calendar link. Copy the private iCal address (it ends in .ics).".to_string()
    })?;
    if u.scheme() != "https" {
        return Err("Calendar links must start with https:// or webcal://.".into());
    }
    if u.host_str().is_none() {
        return Err("That calendar link has no address.".into());
    }
    Ok(u)
}

/// GET a public https URL, refusing private addresses and checking each redirect too.
async fn fetch(url: &reqwest::Url) -> Result<String, String> {
    let mut u = url.clone();
    for _ in 0..4 {
        if u.scheme() != "https" {
            return Err("The calendar link redirected somewhere that isn't https.".into());
        }
        let host = u.host_str().unwrap_or("").to_string();
        let port = u.port_or_known_default().unwrap_or(443);
        let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
            .await
            .map_err(|_| format!("Couldn't find {host}."))?
            .collect();
        let Some(addr) = addrs.first().copied() else {
            return Err(format!("Couldn't find {host}."));
        };
        if addrs.iter().any(|a| crate::ghost::private_ip(a.ip())) {
            return Err("Calendar links must be on the public internet.".into());
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, addr)
            .user_agent("Kestrel calendar")
            .build()
            .map_err(|e| e.to_string())?;
        let r = http
            .get(u.clone())
            .send()
            .await
            .map_err(|_| format!("{host} didn't answer."))?;
        if r.status().is_redirection() {
            let to = r
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or("The calendar link redirected nowhere.")?;
            u = u.join(to).map_err(|e| e.to_string())?;
            continue;
        }
        if r.status().as_u16() == 404 || r.status().as_u16() == 401 || r.status().as_u16() == 403 {
            return Err(format!(
                "{host} refused the link ({}). It may have been reset: copy the private address again.",
                r.status().as_u16()
            ));
        }
        if !r.status().is_success() {
            return Err(format!("{host} answered {}.", r.status().as_u16()));
        }
        let bytes = r.bytes().await.map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("That calendar is too big to read (over 5 MB).".into());
        }
        let text = String::from_utf8_lossy(&bytes).to_string();
        if !text.contains("BEGIN:VCALENDAR") {
            return Err("That link isn't a calendar. Use the private iCal address (.ics), not the web page.".into());
        }
        return Ok(text);
    }
    Err("The calendar link redirected too many times.".into())
}

static CACHE: Mutex<Option<HashMap<String, (i64, String)>>> = Mutex::new(None);

async fn fetch_cached(url: &str) -> Result<String, String> {
    let now = crate::realms::now_ms();
    if let Some((at, text)) = CACHE
        .lock()
        .ok()
        .and_then(|c| c.as_ref().and_then(|m| m.get(url).cloned()))
    {
        if now - at < CACHE_MS {
            return Ok(text);
        }
    }
    let text = fetch(&normalize(url)?).await?;
    if let Ok(mut c) = CACHE.lock() {
        let m = c.get_or_insert_with(HashMap::new);
        if m.len() > 64 {
            m.clear();
        }
        m.insert(url.to_string(), (now, text.clone()));
    }
    Ok(text)
}

/// Add a calendar: the link is checked (it must really be a calendar) before it's saved.
pub async fn add(
    vault: &crate::vault::Vault,
    store: &RealmStore,
    name: &str,
    url: &str,
) -> Result<Vec<Feed>, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("Give the calendar a short name (e.g. Work, Family).".into());
    }
    let mut list = feeds(store);
    let replacing = list.iter().any(|f| f.name.eq_ignore_ascii_case(name));
    if !replacing && list.len() >= MAX_FEEDS {
        return Err(format!("Kestrel reads up to {MAX_FEEDS} calendars."));
    }
    let u = normalize(url)?;
    let text = fetch(&u).await?;
    parse(&text, Zone::Machine)?;
    vault
        .set_named_secret(&secret_name(name), u.as_str())
        .map_err(|e| e.to_string())?;
    list.retain(|f| !f.name.eq_ignore_ascii_case(name));
    list.push(Feed {
        name: name.to_string(),
        added_at: crate::realms::now_ms(),
    });
    save_feeds(store, &list)?;
    Ok(list)
}

pub fn remove(
    vault: &crate::vault::Vault,
    store: &RealmStore,
    name: &str,
) -> Result<Vec<Feed>, String> {
    let _ = vault.clear_named_secret(&secret_name(name));
    let mut list = feeds(store);
    list.retain(|f| !f.name.eq_ignore_ascii_case(name));
    save_feeds(store, &list)?;
    Ok(list)
}

/// Every connected calendar's events that overlap [from, to), soonest first.
pub async fn events(vault: &crate::vault::Vault, store: &RealmStore, from: i64, to: i64) -> Events {
    let zone = store.zone();
    let mut out = Events {
        events: vec![],
        errors: vec![],
    };
    for f in feeds(store) {
        let Some(url) = vault.named_secret(&secret_name(&f.name)).ok().flatten() else {
            out.errors
                .push(format!("{}: its link is missing — add it again.", f.name));
            continue;
        };
        match fetch_cached(&url).await.and_then(|t| parse(&t, zone)) {
            Ok(raw) => out
                .events
                .extend(expand(&raw, zone, from, to).into_iter().map(|mut e| {
                    e.calendar = f.name.clone();
                    e
                })),
            Err(e) => out.errors.push(format!("{}: {e}", f.name)),
        }
    }
    out.events
        .sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    out
}

// ── iCal parsing ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
enum When {
    /// A day (all-day events).
    Day(NaiveDate),
    /// A wall-clock time in a zone (floating times use the account's zone).
    Local(NaiveDateTime, Zone),
    /// An instant (UTC "Z" times).
    Utc(i64),
}

impl When {
    fn instant(self, zone: Zone) -> Option<i64> {
        match self {
            When::Day(d) => zone.instant(d.and_hms_opt(0, 0, 0)?),
            When::Local(t, z) => z.instant(t),
            When::Utc(ms) => Some(ms),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Raw {
    uid: String,
    title: String,
    location: String,
    start: Option<When>,
    end: Option<When>,
    duration_ms: Option<i64>,
    rrule: String,
    exdates: Vec<i64>,
    recurrence_id: Option<i64>,
    cancelled: bool,
}

fn unescape(v: &str) -> String {
    v.replace("\\n", " ")
        .replace("\\N", " ")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
        .trim()
        .to_string()
}

fn param<'a>(params: &'a str, key: &str) -> Option<&'a str> {
    params.split(';').find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.eq_ignore_ascii_case(key).then(|| v.trim_matches('"'))
    })
}

fn parse_when(params: &str, value: &str, zone: Zone) -> Option<When> {
    let v = value.trim();
    if v.len() == 8 || param(params, "VALUE").is_some_and(|x| x.eq_ignore_ascii_case("DATE")) {
        return NaiveDate::parse_from_str(&v[..8.min(v.len())], "%Y%m%d")
            .ok()
            .map(When::Day);
    }
    let utc = v.ends_with('Z');
    let t = NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y%m%dT%H%M%S").ok()?;
    if utc {
        return Some(When::Utc(
            chrono::Utc.from_utc_datetime(&t).timestamp_millis(),
        ));
    }
    // A named zone (Outlook's Windows names aren't IANA: those fall back to the account's).
    let z = param(params, "TZID").and_then(Zone::parse).unwrap_or(zone);
    Some(When::Local(t, z))
}

/// "PT1H30M", "P1D" → ms.
fn parse_duration(v: &str) -> Option<i64> {
    let v = v.trim().trim_start_matches('+');
    let (neg, v) = match v.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, v),
    };
    let v = v.strip_prefix('P')?;
    let (mut ms, mut num) = (0i64, String::new());
    let mut in_time = false;
    for c in v.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => num.push(c),
            _ => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                ms += n * match (c, in_time) {
                    ('W', _) => 7 * 86_400_000,
                    ('D', _) => 86_400_000,
                    ('H', true) => 3_600_000,
                    ('M', true) => 60_000,
                    ('S', true) => 1000,
                    _ => return None,
                };
            }
        }
    }
    Some(if neg { -ms } else { ms })
}

fn parse(text: &str, zone: Zone) -> Result<Vec<Raw>, String> {
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("That isn't a calendar.".into());
    }
    // Unfold: a line starting with a space or tab continues the one before.
    let mut lines: Vec<String> = Vec::new();
    for l in text.split('\n') {
        let l = l.trim_end_matches('\r');
        if (l.starts_with(' ') || l.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().unwrap().push_str(&l[1..]);
        } else {
            lines.push(l.to_string());
        }
    }
    let mut out = Vec::new();
    let mut cur: Option<Raw> = None;
    let mut depth = 0; // nested blocks inside an event (VALARM)
    for l in lines {
        if l == "BEGIN:VEVENT" {
            cur = Some(Raw::default());
            depth = 0;
            continue;
        }
        let Some(ev) = cur.as_mut() else { continue };
        if l.starts_with("BEGIN:") {
            depth += 1;
            continue;
        }
        if l == "END:VEVENT" {
            out.push(cur.take().unwrap());
            continue;
        }
        if l.starts_with("END:") {
            depth -= 1;
            continue;
        }
        if depth > 0 {
            continue;
        }
        let Some((head, value)) = l.split_once(':') else {
            continue;
        };
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        match name.to_ascii_uppercase().as_str() {
            "UID" => ev.uid = value.trim().to_string(),
            "SUMMARY" => ev.title = unescape(value),
            "LOCATION" => ev.location = unescape(value),
            "DTSTART" => ev.start = parse_when(params, value, zone),
            "DTEND" => ev.end = parse_when(params, value, zone),
            "DURATION" => ev.duration_ms = parse_duration(value),
            "RRULE" => ev.rrule = value.trim().to_string(),
            "STATUS" => ev.cancelled = value.trim().eq_ignore_ascii_case("CANCELLED"),
            "EXDATE" => {
                for v in value.split(',') {
                    if let Some(ms) = parse_when(params, v, zone).and_then(|w| w.instant(zone)) {
                        ev.exdates.push(ms);
                    }
                }
            }
            "RECURRENCE-ID" => {
                ev.recurrence_id = parse_when(params, value, zone).and_then(|w| w.instant(zone))
            }
            _ => {}
        }
    }
    Ok(out)
}

fn weekday(code: &str) -> Option<Weekday> {
    Some(match code {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    })
}

/// The nth (1-based; negative counts from the end) `wd` of a month.
fn nth_weekday(year: i32, month: u32, wd: Weekday, n: i32) -> Option<NaiveDate> {
    if n > 0 {
        NaiveDate::from_weekday_of_month_opt(year, month, wd, n as u8)
    } else {
        let next = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1)?
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1)?
        };
        let mut d = next.pred_opt()?;
        while d.weekday() != wd {
            d = d.pred_opt()?;
        }
        d.checked_sub_signed(CDuration::weeks((-n - 1) as i64))
    }
}

fn add_months(d: NaiveDate, months: i32) -> Option<NaiveDate> {
    let total = d.year() * 12 + d.month0() as i32 + months;
    NaiveDate::from_ymd_opt(
        total.div_euclid(12),
        total.rem_euclid(12) as u32 + 1,
        d.day(),
    )
}

/// The start times of a recurring event (wall-clock dates, in its own zone), up to `until`.
fn occurrences(start: NaiveDateTime, rrule: &str, until_wall: NaiveDateTime) -> Vec<NaiveDateTime> {
    let parts: HashMap<String, String> = rrule
        .split(';')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_ascii_uppercase(), v.to_string()))
        .collect();
    let freq = parts.get("FREQ").map(String::as_str).unwrap_or("");
    let interval: i64 = parts
        .get("INTERVAL")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .max(1);
    let count: Option<usize> = parts.get("COUNT").and_then(|v| v.parse().ok());
    let rule_until = parts.get("UNTIL").and_then(|v| {
        let v = v.trim_end_matches('Z');
        NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S")
            .ok()
            .or_else(|| {
                NaiveDate::parse_from_str(&v[..8.min(v.len())], "%Y%m%d")
                    .ok()?
                    .and_hms_opt(23, 59, 59)
            })
    });
    let end = rule_until.map_or(until_wall, |u| u.min(until_wall));
    let byday: Vec<(i32, Weekday)> = parts
        .get("BYDAY")
        .map(|v| {
            v.split(',')
                .filter_map(|d| {
                    let code = &d[d.len().saturating_sub(2)..];
                    let n: i32 = d[..d.len().saturating_sub(2)].parse().unwrap_or(0);
                    Some((n, weekday(code)?))
                })
                .collect()
        })
        .unwrap_or_default();
    let time = start.time();
    let mut out = Vec::new();
    let mut seen = 0usize;
    let mut push = |t: NaiveDateTime, out: &mut Vec<NaiveDateTime>| -> bool {
        if t < start {
            return true;
        }
        if t > end || count.is_some_and(|c| seen >= c) {
            return false;
        }
        seen += 1;
        out.push(t);
        true
    };
    let d0 = start.date();
    for step in 0..5000i64 {
        let more = match freq {
            "DAILY" => {
                let d = d0 + CDuration::days(step * interval);
                d.and_time(time) <= end && push(d.and_time(time), &mut out)
            }
            "WEEKLY" => {
                // The week (Monday) this step lands in, then each listed day in it.
                let monday = d0 - CDuration::days(d0.weekday().num_days_from_monday() as i64)
                    + CDuration::weeks(step * interval);
                if monday.and_time(time) > end {
                    false
                } else {
                    let mut days: Vec<Weekday> = byday.iter().map(|(_, w)| *w).collect();
                    if days.is_empty() {
                        days.push(d0.weekday());
                    }
                    days.sort_by_key(|w| w.num_days_from_monday());
                    days.iter().all(|w| {
                        push(
                            (monday + CDuration::days(w.num_days_from_monday() as i64))
                                .and_time(time),
                            &mut out,
                        )
                    })
                }
            }
            "MONTHLY" => {
                let Some(first) =
                    add_months(d0.with_day(1).unwrap_or(d0), (step * interval) as i32)
                else {
                    break;
                };
                if first.and_time(time) > end {
                    false
                } else if byday.is_empty() {
                    match NaiveDate::from_ymd_opt(first.year(), first.month(), d0.day()) {
                        Some(d) => push(d.and_time(time), &mut out),
                        None => true, // the 31st in a short month: skipped, like calendars do
                    }
                } else {
                    let mut ds: Vec<NaiveDate> = byday
                        .iter()
                        .filter_map(|(n, w)| {
                            nth_weekday(
                                first.year(),
                                first.month(),
                                *w,
                                if *n == 0 { 1 } else { *n },
                            )
                        })
                        .collect();
                    ds.sort();
                    ds.iter().all(|d| push(d.and_time(time), &mut out))
                }
            }
            "YEARLY" => match NaiveDate::from_ymd_opt(
                d0.year() + (step * interval) as i32,
                d0.month(),
                d0.day(),
            ) {
                Some(d) => d.and_time(time) <= end && push(d.and_time(time), &mut out),
                None => true,
            },
            _ => {
                push(start, &mut out);
                false
            }
        };
        if !more {
            break;
        }
    }
    out
}

fn expand(raw: &[Raw], zone: Zone, from: i64, to: i64) -> Vec<Event> {
    // Moved or cancelled single dates of a series ("RECURRENCE-ID") replace that date.
    let mut overridden: HashMap<&str, Vec<i64>> = HashMap::new();
    for r in raw {
        if let Some(at) = r.recurrence_id {
            overridden.entry(r.uid.as_str()).or_default().push(at);
        }
    }
    let mut out = Vec::new();
    for r in raw {
        let Some(start) = r.start else { continue };
        let all_day = matches!(start, When::Day(_));
        let Some(s_ms) = start.instant(zone) else {
            continue;
        };
        let len = r
            .end
            .and_then(|e| e.instant(zone))
            .map(|e| e - s_ms)
            .or(r.duration_ms)
            .unwrap_or(if all_day { 86_400_000 } else { 0 })
            .max(0);
        let make = |at: i64| Event {
            calendar: String::new(),
            title: if r.title.is_empty() {
                "(No title)".into()
            } else {
                r.title.clone()
            },
            start: at,
            end: at + len,
            all_day,
            location: r.location.clone(),
        };
        let overlaps = |at: i64| at < to && at + len.max(1) > from;
        if r.rrule.is_empty() || r.recurrence_id.is_some() {
            if !r.cancelled && overlaps(s_ms) {
                out.push(make(s_ms));
            }
            continue;
        }
        if r.cancelled {
            continue;
        }
        // Expand in the event's own wall clock so 9:00 stays 9:00 across a DST change.
        let (wall, z) = match start {
            When::Day(d) => (d.and_hms_opt(0, 0, 0).unwrap_or_default(), zone),
            When::Local(t, z) => (t, z),
            When::Utc(ms) => (
                Zone::Named(chrono_tz::UTC).wall(ms).unwrap_or_default(),
                Zone::Named(chrono_tz::UTC),
            ),
        };
        let Some(until_wall) = z.wall(to) else {
            continue;
        };
        let skip = overridden.get(r.uid.as_str());
        for t in occurrences(wall, &r.rrule, until_wall) {
            let Some(at) = z.instant(t) else { continue };
            if r.exdates.contains(&at) || skip.is_some_and(|s| s.contains(&at)) {
                continue;
            }
            if overlaps(at) {
                out.push(make(at));
            }
        }
    }
    out
}

/// Events as lines for an agent: "Mon Dec 7 · 9:00 AM–10:00 AM · Lesson: Ava · Studio (Work)".
pub fn describe(events: &[Event], zone: Zone) -> String {
    events
        .iter()
        .map(|e| {
            let day = zone
                .wall(e.start)
                .map(|t| t.format("%a %b %-d").to_string())
                .unwrap_or_default();
            let clock = |ms: i64| {
                zone.wall(ms)
                    .map(|t| t.format("%-I:%M %p").to_string())
                    .unwrap_or_default()
            };
            let when = if e.all_day {
                "all day".to_string()
            } else {
                format!("{}–{}", clock(e.start), clock(e.end))
            };
            let place = if e.location.is_empty() {
                String::new()
            } else {
                format!(" · {}", e.location)
            };
            format!("{day} · {when} · {}{place} ({})", e.title, e.calendar)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICS: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART;TZID=America/New_York:20261201T160000\r\nDTEND;TZID=America/New_York:20261201T163000\r\nRRULE:FREQ=WEEKLY;BYDAY=TU,TH\r\nEXDATE;TZID=America/New_York:20261203T160000\r\nSUMMARY:Piano: Ava\\, Leo\r\nLOCATION:Studio\r\nBEGIN:VALARM\r\nTRIGGER:-PT15M\r\nSUMMARY:not this\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID;TZID=America/New_York:20261208T160000\r\nDTSTART;TZID=America/New_York:20261208T170000\r\nDTEND;TZID=America/New_York:20261208T173000\r\nSUMMARY:Piano: Ava\\, Leo (moved)\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\nDTSTART;VALUE=DATE:20261210\r\nDTEND;VALUE=DATE:20261211\r\nSUMMARY:Recital\r\n  day\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:c\r\nDTSTART:20261209T150000Z\r\nDURATION:PT1H\r\nSTATUS:CANCELLED\r\nSUMMARY:Gone\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn ny() -> Zone {
        Zone::parse("America/New_York").unwrap()
    }

    fn at(z: Zone, s: &str) -> i64 {
        z.instant(NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap())
            .unwrap()
    }

    #[test]
    fn reads_a_week_of_a_real_calendar() {
        let z = ny();
        let raw = parse(ICS, z).unwrap();
        let ev = expand(
            &raw,
            z,
            at(z, "2026-12-01 00:00"),
            at(z, "2026-12-11 00:00"),
        );
        let lines: Vec<String> = ev
            .iter()
            .map(|e| {
                format!(
                    "{} {}",
                    z.wall(e.start).unwrap().format("%m-%d %H:%M"),
                    e.title
                )
            })
            .collect();
        let mut lines = lines;
        lines.sort();
        assert_eq!(
            lines,
            [
                "12-01 16:00 Piano: Ava, Leo",
                // Dec 3 was taken out (EXDATE); Dec 8 moved to 17:00; the cancelled one is gone.
                "12-08 17:00 Piano: Ava, Leo (moved)",
                "12-10 00:00 Recital day",
                "12-10 16:00 Piano: Ava, Leo",
            ]
        );
        let recital = ev.iter().find(|e| e.title == "Recital day").unwrap();
        assert!(recital.all_day && recital.end - recital.start == 86_400_000);
        assert_eq!(ev[0].location, "Studio");
    }

    #[test]
    fn repeats_keep_their_wall_clock_and_stop_when_told() {
        let start = NaiveDateTime::parse_from_str("2026-10-26 09:00", "%Y-%m-%d %H:%M").unwrap();
        let far = start + CDuration::days(400);
        assert_eq!(occurrences(start, "FREQ=DAILY;COUNT=3", far).len(), 3);
        assert_eq!(
            occurrences(start, "FREQ=WEEKLY;INTERVAL=2;UNTIL=20261124T000000Z", far).len(),
            3
        );
        let m = occurrences(start, "FREQ=MONTHLY;BYDAY=-1FR;COUNT=2", far);
        assert_eq!(m[0].date(), NaiveDate::from_ymd_opt(2026, 10, 30).unwrap());
        assert_eq!(m[1].date(), NaiveDate::from_ymd_opt(2026, 11, 27).unwrap());
        // 9:00 in New York before and after the clocks change is still 9:00 there.
        let z = ny();
        let w = occurrences(start, "FREQ=WEEKLY;COUNT=2", far);
        let (a, b) = (z.instant(w[0]).unwrap(), z.instant(w[1]).unwrap());
        assert_eq!(b - a, 7 * 86_400_000 + 3_600_000);
    }

    #[test]
    fn only_public_https_links() {
        assert!(normalize("http://example.com/a.ics").is_err());
        assert_eq!(
            normalize("webcal://p01-caldav.icloud.com/x")
                .unwrap()
                .scheme(),
            "https"
        );
        assert!(normalize("not a link").is_err());
        assert_eq!(parse_duration("PT1H30M"), Some(5_400_000));
        assert_eq!(parse_duration("P1D"), Some(86_400_000));
    }

    #[tokio::test]
    async fn private_addresses_are_refused() {
        for u in [
            "https://127.0.0.1/a.ics",
            "https://169.254.169.254/latest",
            "https://localhost/a.ics",
        ] {
            let e = fetch(&normalize(u).unwrap()).await.unwrap_err();
            assert!(
                e.contains("public internet") || e.contains("Couldn't find"),
                "{u}: {e}"
            );
        }
    }
}

#[cfg(test)]
mod live {
    /// A real public calendar over the network: `cargo test -p kestrel-core calendar::live -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn reads_a_real_public_calendar() {
        let u = super::normalize(
            "https://calendar.google.com/calendar/ical/en.usa%23holiday%40group.v.calendar.google.com/public/basic.ics",
        )
        .unwrap();
        let text = super::fetch(&u).await.unwrap();
        let raw = super::parse(&text, crate::clock::Zone::Machine).unwrap();
        assert!(
            raw.iter().any(|r| r.title.contains("Christmas")),
            "{} events",
            raw.len()
        );
    }
}
