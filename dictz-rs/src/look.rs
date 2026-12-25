//! How articles look: the ready styles and what is set for one dictionary.
//! Same values as `dictz/core/look.py`; `tests/data/parity/look_golden.json`
//! compares the two.

use serde_json::{json, Map, Value};

/// A ready style: factors on the reader's own numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// Name in the settings.
    pub name: &'static str,
    /// Line spacing.
    pub spacing: f64,
    /// Headword size.
    pub head: f64,
    /// Air around the text.
    pub pad: f64,
    /// A serif face, when no font is chosen.
    pub serif: bool,
    /// Width in pixels (0 = the reader's).
    pub width: i64,
}

const fn s(
    name: &'static str,
    spacing: f64,
    head: f64,
    pad: f64,
    serif: bool,
    width: i64,
) -> Style {
    Style {
        name,
        spacing,
        head,
        pad,
        serif,
        width,
    }
}

/// The styles; the first is the default.
pub const STYLES: &[Style] = &[
    s("standard", 1.0, 1.0, 1.0, false, 0),
    s("compact", 0.86, 0.92, 0.5, false, 0),
    s("airy", 1.16, 1.15, 1.6, false, 0),
    s("book", 1.12, 1.25, 1.4, true, 760),
];

/// Serif faces tried in this order.
pub const SERIF: &[&str] = &[
    "Literata",
    "Noto Serif",
    "Source Serif 4",
    "Georgia",
    "DejaVu Serif",
    "Liberation Serif",
    "Times New Roman",
];

/// Settings that give a script its own font.
pub const SCRIPTS: &[&str] = &[
    "article.font_arabic",
    "article.font_cjk",
    "article.font_cyrillic",
    "article.font_indic",
    "article.font_hebrew",
];

/// The style called `name`, else the default one.
pub fn style(name: &str) -> &'static Style {
    STYLES.iter().find(|s| s.name == name).unwrap_or(&STYLES[0])
}

/// What is set for one dictionary (`view` in `dictionaries.json`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct View {
    /// Its article starts folded.
    pub closed: bool,
    /// Its pictures are not drawn.
    pub no_images: bool,
    /// Its text runs from the right.
    pub rtl: bool,
    /// The search inside articles leaves it out.
    pub no_fulltext: bool,
    /// Text size in percent (0 = 100).
    pub scale: i64,
    /// A font of its own.
    pub font: String,
    /// The reader's note.
    pub note: String,
    /// Language its headwords are read in ("off" = no speaker).
    pub voice: String,
}

impl View {
    /// From JSON: only what makes sense is taken.
    pub fn from_value(v: &Value) -> Self {
        let flag = |k: &str| v.get(k) == Some(&Value::Bool(true));
        let text = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .map(|t| crate::text::py_strip(t).to_string())
                .unwrap_or_default()
        };
        let scale = v
            .get("scale")
            .and_then(Value::as_f64)
            .map_or(100, |n| (n as i64).clamp(50, 300));
        Self {
            closed: flag("closed"),
            no_images: flag("no_images"),
            rtl: flag("rtl"),
            no_fulltext: flag("no_fulltext"),
            scale: if scale == 100 { 0 } else { scale },
            font: text("font"),
            note: text("note"),
            voice: text("voice"),
        }
    }

    /// Only what differs from the defaults, in the order both editions write.
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        for (k, on) in [
            ("closed", self.closed),
            ("no_images", self.no_images),
            ("rtl", self.rtl),
            ("no_fulltext", self.no_fulltext),
        ] {
            if on {
                m.insert(k.into(), json!(true));
            }
        }
        if self.scale != 0 && self.scale != 100 {
            m.insert("scale".into(), json!(self.scale));
        }
        for (k, t) in [
            ("font", &self.font),
            ("note", &self.note),
            ("voice", &self.voice),
        ] {
            if !t.is_empty() {
                m.insert(k.into(), json!(t));
            }
        }
        Value::Object(m)
    }

    /// Nothing is set.
    pub fn is_empty(&self) -> bool {
        self.to_value().as_object().is_some_and(Map::is_empty)
    }

    /// Text size as a factor.
    pub fn factor(&self) -> f32 {
        if self.scale == 0 {
            1.0
        } else {
            self.scale as f32 / 100.0
        }
    }
}
