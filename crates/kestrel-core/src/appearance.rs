//! Appearance: how the OS looks and is laid out, as validated data.
//!
//! The operator (or an agent, through the `set_appearance` tool) changes colors, fonts,
//! roundness, density, glass, wallpaper and layout by sending a *patch*. Kestrel merges
//! it onto the current look, validates the whole result deterministically (valid colors,
//! readable contrast, values in range) and stores it as a new history entry. Every change
//! can be undone. The shell only applies what this module accepts — generated looks are
//! data, never code.

use crate::realms::{now_ms, RealmError, RealmStore};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Colors {
    /// Desktop background.
    pub wall: String,
    /// Window and panel backgrounds.
    pub surface: String,
    pub raised: String,
    /// Main text, secondary text, quiet text.
    pub ink: String,
    pub mute: String,
    pub faint: String,
}

impl Default for Colors {
    fn default() -> Self {
        PRESETS[0].1.clone_colors()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Appearance {
    /// The preset the colors came from, or "custom".
    pub palette: String,
    pub colors: Colors,
    /// The one accent color (buttons, highlights, focus).
    pub accent: String,
    /// kestrel | system | serif | rounded | mono
    pub font: String,
    /// Text size multiplier, 0.85–1.3.
    pub font_scale: f64,
    /// Window corner radius in px, 0–28.
    pub radius: u32,
    /// compact | comfortable | roomy
    pub density: String,
    /// Window glass (blur + translucency), 0 (solid) – 1 (most glass).
    pub glass: f64,
    /// glow | contours | solid | grid
    pub wallpaper: String,
    /// drawer (slides over) | pinned (always open at the side)
    pub chat: String,
    /// bottom | hidden
    pub dock: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            palette: "obsidian".into(),
            colors: Colors::default(),
            accent: "#FF5500".into(),
            font: "kestrel".into(),
            font_scale: 1.0,
            radius: 12,
            density: "comfortable".into(),
            glass: 0.8,
            wallpaper: "contours".into(),
            chat: "drawer".into(),
            dock: "bottom".into(),
        }
    }
}

struct Preset {
    wall: &'static str,
    surface: &'static str,
    raised: &'static str,
    ink: &'static str,
    mute: &'static str,
    faint: &'static str,
}

impl Preset {
    fn clone_colors(&self) -> Colors {
        Colors {
            wall: self.wall.into(),
            surface: self.surface.into(),
            raised: self.raised.into(),
            ink: self.ink.into(),
            mute: self.mute.into(),
            faint: self.faint.into(),
        }
    }
}

/// Built-in palettes: six dark looks and two light ones (paper, daylight).
const PRESETS: &[(&str, Preset)] = &[
    (
        "obsidian",
        Preset {
            wall: "#070709",
            surface: "#121216",
            raised: "#18181d",
            ink: "#ececef",
            mute: "#9a9aa6",
            faint: "#7c7c88",
        },
    ),
    (
        "graphite",
        Preset {
            wall: "#0e0f11",
            surface: "#17191c",
            raised: "#1e2125",
            ink: "#e9ebee",
            mute: "#9aa1aa",
            faint: "#5f666f",
        },
    ),
    (
        "midnight",
        Preset {
            wall: "#060a12",
            surface: "#0e1522",
            raised: "#141d2d",
            ink: "#e6ecf5",
            mute: "#93a1b8",
            faint: "#56647b",
        },
    ),
    (
        "forest",
        Preset {
            wall: "#060b08",
            surface: "#0f1712",
            raised: "#152019",
            ink: "#e5efe8",
            mute: "#93a89a",
            faint: "#56695c",
        },
    ),
    (
        "ember",
        Preset {
            wall: "#0c0807",
            surface: "#171110",
            raised: "#1f1715",
            ink: "#f1e9e6",
            mute: "#ab9a94",
            faint: "#6b5a55",
        },
    ),
    (
        "paper",
        Preset {
            wall: "#ece6dc",
            surface: "#faf7f1",
            raised: "#f2ede4",
            ink: "#1c1a17",
            mute: "#5f5a52",
            faint: "#6e685f",
        },
    ),
    (
        "daylight",
        Preset {
            wall: "#e4e6ea",
            surface: "#ffffff",
            raised: "#f3f4f6",
            ink: "#16181c",
            mute: "#5a5f69",
            faint: "#6a707a",
        },
    ),
    (
        "slate",
        Preset {
            wall: "#0b0c10",
            surface: "#15171d",
            raised: "#1c1f27",
            ink: "#e8e9ef",
            mute: "#9a9daa",
            faint: "#5d606d",
        },
    ),
];

pub fn preset_names() -> Vec<&'static str> {
    PRESETS.iter().map(|(n, _)| *n).collect()
}

fn hex(s: &str) -> Option<(f64, f64, f64)> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| {
        u8::from_str_radix(&h[i..i + 2], 16)
            .ok()
            .map(|b| b as f64 / 255.0)
    };
    Some((v(0)?, v(2)?, v(4)?))
}

fn luminance((r, g, b): (f64, f64, f64)) -> f64 {
    let c = |x: f64| {
        if x <= 0.03928 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * c(r) + 0.7152 * c(g) + 0.0722 * c(b)
}

/// WCAG contrast ratio between two #RRGGBB colors.
pub fn contrast(a: &str, b: &str) -> Option<f64> {
    let (la, lb) = (luminance(hex(a)?), luminance(hex(b)?));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    Some((hi + 0.05) / (lo + 0.05))
}

/// `accent` darkened in small steps until it reaches 3:1 on `surface` (unchanged if it already does).
fn readable_accent(accent: &str, surface: &str) -> String {
    let Some((mut r, mut g, mut b)) = hex(accent) else {
        return accent.to_string();
    };
    let to_hex = |r: f64, g: f64, b: f64| {
        let c = |x: f64| (x * 255.0).round().clamp(0.0, 255.0) as u8;
        format!("#{:02X}{:02X}{:02X}", c(r), c(g), c(b))
    };
    for _ in 0..30 {
        let cur = to_hex(r, g, b);
        if contrast(&cur, surface).unwrap_or(21.0) >= 3.0 {
            return cur;
        }
        (r, g, b) = (r * 0.95, g * 0.95, b * 0.95);
    }
    to_hex(r, g, b)
}

fn one_of(field: &str, v: &str, allowed: &[&str]) -> Result<(), String> {
    if allowed.contains(&v) {
        Ok(())
    } else {
        Err(format!("{field} must be one of: {}.", allowed.join(", ")))
    }
}

impl Appearance {
    /// Every rule a look must meet before the shell will show it.
    pub fn validate(&self) -> Result<(), String> {
        let c = &self.colors;
        for (name, v) in [
            ("wall", &c.wall),
            ("surface", &c.surface),
            ("raised", &c.raised),
            ("ink", &c.ink),
            ("mute", &c.mute),
            ("faint", &c.faint),
            ("accent", &self.accent),
        ] {
            if hex(v).is_none() {
                return Err(format!("{name} must be a #RRGGBB color (got \"{v}\")."));
            }
        }
        // A look is dark or light, never a muddy middle grey that suits neither.
        let lum = |v: &str| luminance(hex(v).unwrap_or_default());
        let light = lum(&c.surface) > 0.2;
        if light && lum(&c.surface) < 0.6 {
            return Err(
                "That surface is a middle grey: pick a darker one or a light one (cream, white)."
                    .into(),
            );
        }
        if light != (lum(&c.wall) > 0.2) || light != (lum(&c.raised) > 0.2) {
            return Err(
                "Desktop, windows and panels must all be light or all dark: use the paper or daylight palette for a light look."
                    .into(),
            );
        }
        let need = |fg: &str, bg: &str, min: f64, what: &str| -> Result<(), String> {
            let r = contrast(fg, bg).unwrap_or(0.0);
            if r < min {
                Err(format!(
                    "{what} would be hard to read ({r:.1}:1, needs {min}:1)."
                ))
            } else {
                Ok(())
            }
        };
        need(&c.ink, &c.surface, 7.0, "Main text on windows")?;
        need(&c.ink, &c.wall, 7.0, "Main text on the desktop")?;
        need(&c.mute, &c.surface, 4.5, "Secondary text")?;
        need(&self.accent, &c.surface, 3.0, "The accent")?;
        one_of(
            "font",
            &self.font,
            &["kestrel", "system", "serif", "rounded", "mono"],
        )?;
        one_of(
            "density",
            &self.density,
            &["compact", "comfortable", "roomy"],
        )?;
        one_of(
            "wallpaper",
            &self.wallpaper,
            &["glow", "contours", "solid", "grid"],
        )?;
        one_of("chat", &self.chat, &["drawer", "pinned"])?;
        one_of("dock", &self.dock, &["bottom", "hidden"])?;
        if !(0.85..=1.3).contains(&self.font_scale) {
            return Err("fontScale must be between 0.85 and 1.3.".into());
        }
        if self.radius > 28 {
            return Err("radius must be 0–28 px.".into());
        }
        if !(0.0..=1.0).contains(&self.glass) {
            return Err("glass must be between 0 and 1.".into());
        }
        Ok(())
    }

    /// Merge a JSON patch (camelCase, any subset of fields) onto this look.
    /// `palette: "<preset>"` also loads that preset's colors (unless the patch sets colors too).
    pub fn patched(&self, patch: &Value) -> Result<Appearance, String> {
        let mut patch = patch.clone();
        // "dark" / "light" are what people ask for; they mean the default dark and light looks
        // (live check: "Unknown palette \"dark\"" on most setups before a retry).
        if let Some(p) = patch.get_mut("palette") {
            let alias = match p.as_str().map(|s| s.trim().to_ascii_lowercase()) {
                Some(s) if s == "dark" => Some("obsidian"),
                Some(s) if s == "light" => Some("paper"),
                _ => None,
            };
            if let Some(a) = alias {
                *p = Value::String(a.into());
            }
        }
        let obj = patch
            .as_object()
            .ok_or("The change must be an object of appearance fields.")?;
        let mut base = serde_json::to_value(self).map_err(|e| e.to_string())?;
        if let Some(name) = obj.get("palette").and_then(Value::as_str) {
            if name != "custom" {
                let (_, p) = PRESETS.iter().find(|(n, _)| *n == name).ok_or_else(|| {
                    format!(
                        "Unknown palette \"{name}\". Presets: {}.",
                        preset_names().join(", ")
                    )
                })?;
                base["colors"] =
                    serde_json::to_value(p.clone_colors()).map_err(|e| e.to_string())?;
            }
        }
        for (k, v) in obj {
            if k == "colors" {
                let colors = v.as_object().ok_or("colors must be an object.")?;
                for (ck, cv) in colors {
                    if !base["colors"]
                        .as_object()
                        .is_some_and(|o| o.contains_key(ck))
                    {
                        return Err(format!(
                            "Unknown color \"{ck}\" (wall, surface, raised, ink, mute, faint)."
                        ));
                    }
                    base["colors"][ck] = cv.clone();
                }
                if !obj.contains_key("palette") {
                    base["palette"] = Value::String("custom".into());
                }
            } else if base.get(k).is_some() {
                base[k] = v.clone();
            } else {
                return Err(format!("Unknown appearance field \"{k}\"."));
            }
        }
        let mut next: Appearance =
            serde_json::from_value(base).map_err(|e| format!("That change doesn't fit: {e}"))?;
        next.accent = next.accent.to_uppercase().replace("0X", "#");
        // A new palette keeps the person's accent, deepened just enough to read on it
        // (Signal Orange is a touch too bright for a cream window).
        if !obj.contains_key("accent") {
            next.accent = readable_accent(&next.accent, &next.colors.surface);
        }
        next.validate()?;
        Ok(next)
    }
}

/// One saved look, newest last.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceChange {
    pub id: i64,
    pub note: String,
    pub created_at: i64,
}

const KEEP: i64 = 50;

impl RealmStore {
    /// The current look (defaults until the first change).
    pub fn appearance(&self) -> Result<Appearance, RealmError> {
        let raw: Option<String> = self
            .db()
            .query_row(
                "SELECT json FROM appearance_log ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw
            .and_then(|j| serde_json::from_str::<Appearance>(&j).ok())
            .filter(|a| a.validate().is_ok())
            .unwrap_or_default())
    }

    /// Apply a patch; returns the new look. Invalid looks are refused with a reason.
    pub fn set_appearance(&self, patch: &Value, note: &str) -> Result<Appearance, RealmError> {
        let next = self
            .appearance()?
            .patched(patch)
            .map_err(RealmError::Invalid)?;
        let json = serde_json::to_string(&next).map_err(|e| RealmError::Invalid(e.to_string()))?;
        let note: String = note.trim().chars().take(140).collect();
        let db = self.db();
        db.execute(
            "INSERT INTO appearance_log (json, note, created_at) VALUES (?1, ?2, ?3)",
            params![
                json,
                if note.is_empty() {
                    "Changed the look"
                } else {
                    &note
                },
                now_ms()
            ],
        )?;
        db.execute(
            "DELETE FROM appearance_log WHERE id <= (SELECT MAX(id) FROM appearance_log) - ?1",
            [KEEP],
        )?;
        Ok(next)
    }

    /// Go back to the previous look. Returns it (defaults when nothing is left).
    pub fn undo_appearance(&self) -> Result<Appearance, RealmError> {
        self.db().execute(
            "DELETE FROM appearance_log WHERE id = (SELECT MAX(id) FROM appearance_log)",
            [],
        )?;
        self.appearance()
    }

    pub fn appearance_history(&self) -> Result<Vec<AppearanceChange>, RealmError> {
        let db = self.db();
        let mut st = db
            .prepare("SELECT id, note, created_at FROM appearance_log ORDER BY id DESC LIMIT 20")?;
        let rows = st.query_map([], |r| {
            Ok(AppearanceChange {
                id: r.get(0)?,
                note: r.get(1)?,
                created_at: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_and_presets_are_valid() {
        Appearance::default().validate().unwrap();
        for name in preset_names() {
            Appearance::default()
                .patched(&json!({ "palette": name }))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }

    #[test]
    fn unreadable_or_unknown_looks_are_refused() {
        let a = Appearance::default();
        assert!(a
            .patched(&json!({ "colors": { "ink": "#20202a" } }))
            .unwrap_err()
            .contains("hard to read"));
        assert!(a.patched(&json!({ "accent": "red" })).is_err());
        // "dark" and "light" are the plain names for the default looks, not unknown palettes.
        assert_eq!(
            a.patched(&json!({ "palette": "Dark" })).unwrap().palette,
            "obsidian"
        );
        assert_eq!(
            a.patched(&json!({ "palette": "light" })).unwrap().palette,
            "paper"
        );
        assert!(a
            .patched(&json!({ "colors": { "surface": "#ffffff", "ink": "#000000" } }))
            .unwrap_err()
            .contains("all be light or all dark"));
        assert!(a
            .patched(&json!({ "colors": { "wall": "#777777", "surface": "#808080", "raised": "#888888", "ink": "#000000", "mute": "#000000", "faint": "#000000" } }))
            .unwrap_err()
            .contains("middle grey"));
        let light = a.patched(&json!({ "palette": "paper" })).unwrap();
        assert_eq!(light.colors.surface, "#faf7f1");
        assert!(contrast(&light.accent, "#faf7f1").unwrap() >= 3.0);
        assert!(light.accent.starts_with('#') && light.accent != "#FF5500");
        assert!(a.patched(&json!({ "radius": 99 })).is_err());
        assert!(a.patched(&json!({ "font": "comic" })).is_err());
        assert!(a
            .patched(&json!({ "script": "alert(1)" }))
            .unwrap_err()
            .contains("Unknown"));
        assert!(a.patched(&json!({ "palette": "neon" })).is_err());
        let b = a
            .patched(
                &json!({ "accent": "#ccff00", "font": "rounded", "chat": "pinned", "radius": 20 }),
            )
            .unwrap();
        assert_eq!(
            (
                b.accent.as_str(),
                b.font.as_str(),
                b.chat.as_str(),
                b.radius
            ),
            ("#CCFF00", "rounded", "pinned", 20)
        );
        let c = b
            .patched(&json!({ "colors": { "wall": "#000000" } }))
            .unwrap();
        assert_eq!(c.palette, "custom");
        assert!(contrast("#ffffff", "#000000").unwrap() > 20.0);
    }

    #[test]
    fn changes_are_kept_and_undoable() {
        let s = RealmStore::in_memory().unwrap();
        assert_eq!(s.appearance().unwrap(), Appearance::default());
        s.set_appearance(&json!({ "palette": "forest" }), "forest look")
            .unwrap();
        s.set_appearance(&json!({ "chat": "pinned" }), "pin chat")
            .unwrap();
        assert_eq!(s.appearance().unwrap().chat, "pinned");
        assert_eq!(s.appearance_history().unwrap()[0].note, "pin chat");
        assert!(s.set_appearance(&json!({ "radius": 500 }), "").is_err());
        assert_eq!(
            s.appearance().unwrap().chat,
            "pinned",
            "a refused change changes nothing"
        );
        let back = s.undo_appearance().unwrap();
        assert_eq!(
            (back.chat.as_str(), back.palette.as_str()),
            ("drawer", "forest")
        );
        s.undo_appearance().unwrap();
        assert_eq!(s.appearance().unwrap(), Appearance::default());
    }
}
