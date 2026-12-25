//! Drawing parsed article HTML with egui widgets.

use crate::i18n::tr;
use eframe::egui::{self, Align, Color32, CursorIcon, FontFamily, FontId, RichText, Sense};

use crate::html::{Inline, Line, Rgb};

use super::fonts::ARTICLE_BOLD;

/// What the user clicked inside an article.
#[derive(Debug, Clone)]
pub enum Click {
    /// A link (`bword://…`, `http…`).
    Link(String),
    /// A sound file.
    Audio(String),
}

/// Media lookup used while drawing: returns image bytes for a file name.
pub trait MediaSource {
    /// Bytes of the picture `name`, if it can be found.
    fn image(&mut self, name: &str) -> Option<std::sync::Arc<[u8]>>;
}

/// Drawing options (from the preferences).
#[derive(Clone)]
pub struct Opts {
    /// Base font size in points (zoom applied).
    pub size: f32,
    /// Extra space between wrapped rows, in points.
    pub row_gap: f32,
    /// Regular text font family.
    pub family: FontFamily,
    /// Draw pictures (otherwise `[name]`).
    pub show_images: bool,
    /// Every line runs from the right (set for the dictionary).
    pub rtl: bool,
    /// Colour of the example sentences, when the reader chose one.
    pub example: Option<Color32>,
    /// Picture height limit in points.
    pub max_image_height: f32,
    /// Find-in-page text, lowercased chars (empty = no highlighting).
    pub find: Vec<char>,
    /// Highlight background.
    pub highlight: Color32,
}

impl Opts {
    /// The same, with what is set for one dictionary.
    pub fn for_dictionary(&self, ctx: &egui::Context, v: &crate::look::View) -> Self {
        let mut o = self.clone();
        o.size *= v.factor();
        o.show_images &= !v.no_images;
        o.rtl |= v.rtl;
        if !v.font.is_empty() && super::fonts::ready(ctx, &v.font) {
            o.family = FontFamily::Name(super::fonts::own(&v.font).into());
        }
        o
    }
}

/// Find-in-page state shared across one frame's drawing.
#[derive(Default)]
pub struct Find {
    /// Matches drawn so far in this frame.
    pub counter: usize,
    /// Index of the current match.
    pub current: usize,
    /// Scroll the current match into view this frame.
    pub scroll: bool,
}

fn adjust(c: Rgb, dark: bool) -> Color32 {
    let [r, g, b] = c;
    let lum = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0;
    if dark && lum < 0.45 {
        // lift dark colors so they stay readable on a dark background
        let mix = |v: u8| (v as f32 + (255.0 - v as f32) * 0.55) as u8;
        Color32::from_rgb(mix(r), mix(g), mix(b))
    } else if !dark && lum > 0.85 {
        let mix = |v: u8| (v as f32 * 0.6) as u8;
        Color32::from_rgb(mix(r), mix(g), mix(b))
    } else {
        Color32::from_rgb(r, g, b)
    }
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Lowercased chars of `s` (one char per char, so indices line up).
pub fn lower_chars(s: &str) -> Vec<char> {
    s.chars().map(lower).collect()
}

/// Case-insensitive, non-overlapping matches of `needle` in `text` as
/// (start, end) char indices.
pub fn find_ranges(text: &str, needle: &[char]) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let hay = lower_chars(text);
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()] == *needle {
            out.push((i, i + needle.len()));
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Number of matches of `needle` in `lines`.
pub fn count_matches(lines: &[Line], needle: &[char]) -> usize {
    lines
        .iter()
        .flat_map(|l| l.items.iter())
        .map(|i| match i {
            Inline::Text(t, _) => find_ranges(t, needle).len(),
            _ => 0,
        })
        .sum()
}

/// Right-to-left letters (Hebrew, Arabic, Syriac, Thaana, NKo and their
/// presentation forms).
pub fn is_rtl_char(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

/// How a text run is turned into glyph order for egui, which draws left to
/// right without shaping.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Left-to-right line: runs with Arabic letters are shaped in place.
    Ltr,
    /// Right-to-left line: drawn word by word from the right.
    Rtl,
}

/// Direction of a line: its first strong letter decides (like `dir="auto"`).
pub fn line_dir(line: &Line) -> Dir {
    for item in &line.items {
        if let Inline::Text(t, _) = item {
            for c in t.chars() {
                if is_rtl_char(c) {
                    return Dir::Rtl;
                }
                if c.is_alphabetic() {
                    return Dir::Ltr;
                }
            }
        }
    }
    Dir::Ltr
}

fn for_display(seg: &str, dir: Dir) -> String {
    match dir {
        Dir::Rtl => crate::i18n::visual(seg),
        Dir::Ltr if seg.chars().any(is_rtl_char) => crate::i18n::visual_ltr(seg),
        Dir::Ltr => seg.to_string(),
    }
}

/// Split `text` into (segment, is_match) pieces.
fn segments(text: &str, needle: &[char]) -> Vec<(String, bool)> {
    let ranges = find_ranges(text, needle);
    if ranges.is_empty() {
        return vec![(text.to_string(), false)];
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut pos = 0;
    for (s, e) in ranges {
        if s > pos {
            out.push((chars[pos..s].iter().collect(), false));
        }
        out.push((chars[s..e].iter().collect(), true));
        pos = e;
    }
    if pos < chars.len() {
        out.push((chars[pos..].iter().collect(), false));
    }
    out
}

/// Draw `text` (one style) with find highlighting; returns the last response.
pub fn highlighted(
    ui: &mut egui::Ui,
    text: &str,
    style: &dyn Fn(RichText) -> RichText,
    opts: &Opts,
    find: &mut Find,
    sense: Option<Sense>,
    dir: Dir,
) -> Option<egui::Response> {
    let mut last: Option<egui::Response> = None;
    for (seg, hit) in segments(text, &opts.find) {
        let mut rt = style(RichText::new(for_display(&seg, dir)));
        let mut is_current = false;
        if hit {
            is_current = find.counter == find.current;
            let bg = if is_current {
                opts.highlight
            } else {
                opts.highlight.gamma_multiply(0.45)
            };
            rt = rt.background_color(bg).color(Color32::BLACK);
            find.counter += 1;
        }
        let mut label = egui::Label::new(rt);
        if let Some(s) = sense {
            label = label.sense(s);
        }
        let resp = ui.add(label);
        if is_current && find.scroll {
            resp.scroll_to_me(Some(Align::Center));
            find.scroll = false;
        }
        last = Some(match &last {
            Some(prev) => resp.union(prev.clone()),
            None => resp,
        });
    }
    last
}

/// Draw `lines`.
pub fn lines(
    ui: &mut egui::Ui,
    lines: &[Line],
    opts: &Opts,
    dict_key: &str,
    media: &mut dyn MediaSource,
    find: &mut Find,
    clicks: &mut Vec<Click>,
) {
    let size = opts.size;
    let dark = ui.visuals().dark_mode;
    let link_color = ui.visuals().hyperlink_color;
    for (li, line) in lines.iter().enumerate() {
        if line.items.is_empty() {
            ui.add_space(size * 0.5);
            continue;
        }
        let dir = if opts.rtl { Dir::Rtl } else { line_dir(line) };
        // a right-to-left line is laid out from the right, one word per label,
        // so it wraps like Arabic / Persian / Hebrew text should
        let layout = match dir {
            Dir::Ltr => egui::Layout::left_to_right(Align::Min).with_main_wrap(true),
            Dir::Rtl => egui::Layout::right_to_left(Align::Min).with_main_wrap(true),
        };
        // the indent is a margin of its own, so a long line wraps under its
        // own start and not under the margin (0.4.0, a hanging indent)
        let lead = line.indent * size + if line.quote { size * 0.75 } else { 0.0 };
        let outer = match dir {
            Dir::Ltr => egui::Layout::left_to_right(Align::Min),
            Dir::Rtl => egui::Layout::right_to_left(Align::Min),
        };
        let full = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        let drawn = ui.allocate_ui_with_layout(full, outer, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if lead > 0.0 {
                ui.add_space(lead);
            }
            let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(row, layout, |ui| {
                let gap = if dir == Dir::Rtl { size * 0.28 } else { 0.0 };
                ui.spacing_mut().item_spacing = egui::vec2(gap, opts.row_gap);
                for (ii, item) in line.items.iter().enumerate() {
                    match item {
                        Inline::Text(text, st) => {
                            let fsize = size * st.scale;
                            let family = if st.monospace {
                                FontFamily::Monospace
                            } else if st.bold {
                                FontFamily::Name(ARTICLE_BOLD.into())
                            } else {
                                opts.family.clone()
                            };
                            let link = st.link.as_ref().filter(|h| !h.starts_with("sound://"));
                            let style = |mut rt: RichText| {
                                rt = rt.font(FontId::new(fsize, family.clone()));
                                if st.bold {
                                    rt = rt.strong();
                                }
                                if st.italic {
                                    rt = rt.italics();
                                }
                                if st.underline || link.is_some() {
                                    rt = rt.underline();
                                }
                                if st.strike {
                                    rt = rt.strikethrough();
                                }
                                if st.sup {
                                    rt = rt.raised();
                                }
                                if let Some(c) = opts.example.filter(|_| line.quote) {
                                    rt = rt.color(c);
                                } else if let Some(c) = st.color {
                                    rt = rt.color(adjust(c, dark));
                                } else if link.is_some() {
                                    rt = rt.color(link_color);
                                }
                                rt
                            };
                            let pieces: Vec<&str> = match dir {
                                Dir::Ltr => vec![text.as_str()],
                                Dir::Rtl => text.split_whitespace().collect(),
                            };
                            for piece in pieces {
                                match link {
                                    Some(href) => {
                                        if let Some(resp) = highlighted(
                                            ui,
                                            piece,
                                            &style,
                                            opts,
                                            find,
                                            Some(Sense::click()),
                                            dir,
                                        ) {
                                            let resp = resp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text(href.as_str());
                                            if resp.clicked() {
                                                clicks.push(Click::Link(href.clone()));
                                            }
                                        }
                                    }
                                    None => {
                                        let sense = st.tip.as_ref().map(|_| Sense::hover());
                                        let r =
                                            highlighted(ui, piece, &style, opts, find, sense, dir);
                                        if let (Some(r), Some(tip)) = (r, &st.tip) {
                                            r.on_hover_text(tip.as_str());
                                        }
                                    }
                                }
                            }
                        }
                        Inline::Image(src) => {
                            let bytes = if opts.show_images {
                                media.image(src)
                            } else {
                                None
                            };
                            match bytes {
                                Some(bytes) => {
                                    let uri = format!("bytes://dictz/{}/{}", dict_key, src);
                                    // the picture's own size, only as wide as the
                                    // article (like GoldenDict); a height limit
                                    // only when one is set (0 = none, 0.2.5a)
                                    let mut img = egui::Image::from_bytes(
                                        uri,
                                        egui::load::Bytes::Shared(bytes),
                                    )
                                    .fit_to_original_size(1.0)
                                    .max_width(ui.available_width().max(64.0));
                                    if opts.max_image_height > 0.0 {
                                        img = img.max_height(opts.max_image_height);
                                    }
                                    ui.add(img).on_hover_text(src.as_str());
                                }
                                None => {
                                    ui.label(
                                        RichText::new(format!("[{}]", src))
                                            .weak()
                                            .size(size * 0.85),
                                    )
                                    .on_hover_text(
                                        if opts.show_images {
                                            tr("resim bulunamadı")
                                        } else {
                                            tr("resimler kapalı (Tercihler → Makale)")
                                        },
                                    );
                                }
                            }
                        }
                        Inline::Audio(src) => {
                            let id = egui::Id::new(("audio", dict_key, li, ii, src));
                            // only the speaker; the file name is in the tooltip
                            let tint = ui.visuals().hyperlink_color;
                            let tip = format!("{} — {}", tr("Sesi çal"), short(src));
                            let resp = ui
                                .push_id(id, |ui| {
                                    match super::uiicons::image(ui.ctx(), "sound", size * 1.3, tint)
                                    {
                                        Some(img) => ui.add(
                                            egui::Button::image(img)
                                                .frame(false)
                                                .min_size(egui::vec2(size * 1.4, size)),
                                        ),
                                        None => ui.add(egui::Button::new("🔊").small()),
                                    }
                                })
                                .inner;
                            if resp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(tip)
                                .clicked()
                            {
                                clicks.push(Click::Audio(src.clone()));
                            }
                        }
                    }
                }
            });
        });
        if line.quote {
            // an example: a quote with a soft bar in the link colour (0.4.0)
            let r = drawn.response.rect;
            let x = match dir {
                Dir::Ltr => r.left() + line.indent * size + size * 0.2,
                Dir::Rtl => r.right() - line.indent * size - size * 0.2,
            };
            let bar = link_color.gamma_multiply(0.55);
            ui.painter().line_segment(
                [
                    egui::pos2(x, r.top() + 2.0),
                    egui::pos2(x, r.bottom() - 2.0),
                ],
                egui::Stroke::new((size * 0.16).max(2.0), bar),
            );
        }
        // a little air between the lines of an article (0.4.0: "düz yazı gibi")
        ui.add_space(size * 0.14);
    }
}

/// First sound referenced in `lines`.
pub fn first_audio(lines: &[Line]) -> Option<&str> {
    lines
        .iter()
        .flat_map(|l| l.items.iter())
        .find_map(|i| match i {
            Inline::Audio(s) => Some(s.as_str()),
            Inline::Text(_, st) => st.link.as_deref().and_then(|h| h.strip_prefix("sound://")),
            _ => None,
        })
}

fn short(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_direction() {
        use crate::html::{Inline, Line};
        let mk = |t: &str| Line {
            items: vec![Inline::Text(t.into(), Default::default())],
            ..Default::default()
        };
        assert!(line_dir(&mk("1. كتاب book")) == Dir::Rtl);
        assert!(line_dir(&mk("book كتاب")) == Dir::Ltr);
        assert_eq!(for_display("abc", Dir::Ltr), "abc");
        assert_ne!(for_display("كتاب", Dir::Ltr), "كتاب");
    }

    #[test]
    fn ranges() {
        let n = lower_chars("an");
        assert_eq!(find_ranges("Banana", &n), vec![(1, 3), (3, 5)]);
        assert_eq!(find_ranges("İstanbul", &lower_chars("ist")).len(), 1);
        assert!(find_ranges("abc", &[]).is_empty());
        let s = segments("xAnx", &n);
        assert_eq!(
            s,
            vec![
                ("x".into(), false),
                ("An".into(), true),
                ("x".into(), false)
            ]
        );
    }
}
