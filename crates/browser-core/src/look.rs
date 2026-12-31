//! How Dust looks: colours, shapes, and what is where. Everything the person chooses is checked, and text stays readable on any colour.

use crate::json_file;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::Path};

/// Colours by name, as the pages use them.
pub type Palette = BTreeMap<&'static str, String>;
type Rgb = [f64; 3];

/// The colours Dust offers. Everything else is mixed from the one that is chosen; the first is Dust's own look.
pub const SWATCHES: [(&str, &str); 14] = [
    ("Dust", ""), ("Graphite", "#6b6b6b"), ("Slate", "#5d6f86"), ("Blue", "#3b6fd4"), ("Sky", "#2f9bd8"), ("Teal", "#1f8a84"), ("Green", "#3c8a46"),
    ("Olive", "#7c8a2e"), ("Gold", "#c99a1a"), ("Orange", "#d46a2a"), ("Red", "#c7403c"), ("Pink", "#cf4f86"), ("Purple", "#8250c4"), ("Lavender", "#8f82d8"),
];
/// What can have a colour of its own.
pub const PARTS: [&str; 8] = ["strip", "bar", "field", "page", "text", "accent", "line", "mote"];
pub const FONTS: [&str; 10] = ["dust", "system", "rounded", "soft", "modern", "classic", "book", "elegant", "playful", "mono"];
/// Backgrounds that Dust paints. "plain" hides the person's own picture without deleting it; nothing at all shows it if there is one.
pub const SCENES: [&str; 9] = ["plain", "silk", "ember", "velvet", "dunes", "mist", "aurora", "nebula", "marble"];
/// Whether the page floats on the frame as a card of its own, or reaches the edges of the window.
pub const FRAMES: [&str; 2] = ["float", "full"];
/// Tabs that float, that are joined with what is below them, or that only have a line.
pub const TABS: [&str; 3] = ["pill", "joined", "line"];
pub const DENSITIES: [&str; 3] = ["compact", "normal", "roomy"];
/// Every button that can be in the toolbar, besides the menu.
pub const BUTTONS: [&str; 16] = ["extensions", "private", "history", "bookmarks", "copy_link", "devtools", "media", "downloads", "find", "print", "focus", "customize", "profile", "assistant", "tasks", "time"];
const BUTTONS_AT_FIRST: [&str; 5] = ["extensions", "media", "downloads", "assistant", "profile"];
/// What it was before 1.0. Whoever never changed it gets the shorter row.
const BUTTONS_BEFORE: [&str; 8] = ["extensions", "private", "history", "copy_link", "devtools", "media", "downloads", "profile"];
const SAVED_LIMIT: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    /// The one colour the rest is mixed from.
    pub color: Option<String>,
    /// The colour that the frame of the window turns into at its other end.
    pub glow: Option<String>,
    /// The light in the corner of the homepage. Without one it follows the colour of buttons.
    pub shine: Option<String>,
    /// Parts with a colour of their own, separately for the light and the dark look.
    pub light: BTreeMap<String, String>,
    pub dark: BTreeMap<String, String>,
    pub corners: u16,
    pub font: String,
    pub frame: String,
    pub tabs: String,
    pub search_shadow: bool,
    pub search_border: bool,
    pub home_greeting: bool,
    pub text_shadow: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self { color: None, glow: None, shine: None, light: BTreeMap::new(), dark: BTreeMap::new(), corners: 12, font: "dust".into(), frame: "float".into(), tabs: "pill".into(), search_shadow: true, search_border: true, home_greeting: true, text_shadow: true }
    }
}

/// What is behind the homepage, as a theme keeps it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Back {
    pub scene: String,
    /// The person's own picture, by the name it is kept under.
    pub picture: String,
    pub dim: u16,
    pub motes: bool,
    pub moving: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    pub style: Style,
    /// Themes from before 0.14 know nothing of the background, and leave it alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<Back>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub style: Style,
    pub saved: Vec<Saved>,
    pub density: String,
    pub buttons: Vec<String>,
    pub address_left: bool,
    /// The profiles that are open stand beside the tabs.
    pub people_row: bool,
    /// The tabs stand at the side, one below the other.
    pub side_tabs: bool,
    /// At the right instead of the left, whichever way the language is written.
    pub tabs_right: bool,
    /// Only their pictures, until the pointer is on them.
    pub tabs_narrow: bool,
    /// The whole address of a page, and not only the name of its site.
    pub full_address: bool,
    pub bookmarks_bar: bool,
    pub clock: bool,
    /// How long websites were looked at today, on the homepage.
    pub screen_time: bool,
    pub motes: bool,
    /// What is behind the homepage moves, slowly.
    pub moving: bool,
    pub home_bookmarks: bool,
    pub home_shortcuts: bool,
    pub shortcuts_layout: String,
    pub shortcuts_position: String,
    /// Whether the homepage shows the person's own picture, and how much it is darkened.
    pub picture: bool,
    /// The name that this picture is kept under, for themes that have it too.
    pub picture_key: String,
    /// One of the backgrounds that Dust paints, which goes before the picture.
    pub scene: String,
    pub dim: u16,
    /// Which changes of Dust's own look this one has been through.
    #[serde(default = "never")]
    pub settled: u8,
}

fn never() -> u8 {
    0
}

impl Default for Look {
    fn default() -> Self {
        Self {
            style: Style::default(), saved: Vec::new(), density: "normal".into(), buttons: BUTTONS_AT_FIRST.map(str::to_owned).to_vec(), address_left: false, people_row: true, side_tabs: false, tabs_right: false, tabs_narrow: false, full_address: true,
            bookmarks_bar: true, clock: true, screen_time: true, motes: false, moving: false, home_bookmarks: false, home_shortcuts: true, shortcuts_layout: "tiles".into(), shortcuts_position: "under_search".into(), picture: false, picture_key: String::new(), scene: String::new(), dim: 30, settled: 2,
        }
    }
}

impl Style {
    fn clean(&mut self) {
        self.color = self.color.take().and_then(|c| tidy(&c));
        self.glow = self.glow.take().and_then(|c| tidy(&c));
        self.shine = self.shine.take().and_then(|c| tidy(&c));
        for own in [&mut self.light, &mut self.dark] {
            *own = std::mem::take(own).into_iter().filter(|(part, _)| PARTS.contains(&part.as_str())).filter_map(|(part, c)| Some((part, tidy(&c)?))).collect();
        }
        self.corners = self.corners.min(20);
        if !FONTS.contains(&self.font.as_str()) && !self.font.strip_prefix("own:").is_some_and(is_font) {
            self.font = "dust".into();
        }
        for (own, known) in [(&mut self.frame, &FRAMES[..]), (&mut self.tabs, &TABS[..])] {
            if !known.contains(&own.as_str()) {
                *own = known[0].into();
            }
        }
    }
}

impl Look {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let mut look: Self = json_file::load(&dir.join("look.json"))?;
        if look.buttons == BUTTONS_BEFORE {
            look.buttons = BUTTONS_AT_FIRST.map(str::to_owned).to_vec();
        }
        // Who never chose anything had these before 0.11, and gets the new ones.
        if (look.style.corners, look.style.font.as_str()) == (9, "system") && look.style.color.is_none() && look.style.light.is_empty() && look.style.dark.is_empty() {
            look.style = Style::default();
        }
        // The homepage has only its light since 0.14. Who wants dust in the air can have it again.
        if look.settled == 0 {
            (look.motes, look.settled) = (false, 1);
        }
        // The assistant can be found in the toolbar since 0.15, also before it is switched on. Who switched it on or off chose already.
        if look.settled == 1 {
            look.settled = 2;
            if !dir.join("assistant.json").exists() && !look.buttons.iter().any(|b| b == "assistant") {
                let to = look.buttons.iter().position(|b| b == "profile").unwrap_or(look.buttons.len());
                look.buttons.insert(to, "assistant".into());
            }
        }
        look.clean();
        if !dir.join("look.json").exists() {
            // The homepage begins with the time and no bookmarks, but not for those who know it with them.
            look.home_bookmarks = crate::stores::was_used(dir);
            look.save(dir)?;
        }
        Ok(look)
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        json_file::save(&dir.join("look.json"), self)
    }

    /// Drops everything that is not one of the choices.
    pub fn clean(&mut self) {
        self.style.clean();
        if !["tiles", "menu"].contains(&self.shortcuts_layout.as_str()) { self.shortcuts_layout = "tiles".into(); }
        if !["under_search", "top_left", "top_right", "bottom_left", "bottom_right"].contains(&self.shortcuts_position.as_str()) { self.shortcuts_position = "under_search".into(); }
        self.saved.truncate(SAVED_LIMIT);
        for saved in &mut self.saved {
            saved.style.clean();
            saved.name = short(&saved.name, 40);
            if let Some(back) = &mut saved.back {
                back.dim = back.dim.min(90);
                if !SCENES.contains(&back.scene.as_str()) {
                    back.scene.clear();
                }
                if !is_key(&back.picture) {
                    back.picture.clear();
                }
            }
        }
        self.saved.retain(|s| !s.name.is_empty());
        if !DENSITIES.contains(&self.density.as_str()) {
            self.density = "normal".into();
        }
        if !SCENES.contains(&self.scene.as_str()) {
            self.scene.clear();
        }
        if !is_key(&self.picture_key) {
            self.picture_key.clear();
        }
        let mut seen = Vec::new();
        self.buttons.retain(|b| can_be_button(b) && !seen.contains(b) && { seen.push(b.clone()); true });
        self.gather();
        self.dim = self.dim.min(90);
    }

    /// Keeps the look under a name, with what is behind the homepage. The theme of the same name goes.
    pub fn keep(&mut self, name: &str) {
        let name = match short(name, 40) { n if n.is_empty() => return, n => n };
        let picture = if self.picture && self.scene.is_empty() { self.picture_key.clone() } else { String::new() };
        let back = Back { scene: if self.scene.is_empty() && picture.is_empty() { "plain".into() } else { self.scene.clone() }, picture, dim: self.dim, motes: self.motes, moving: self.moving };
        self.saved.retain(|s| s.name != name);
        self.saved.push(Saved { name, style: self.style.clone(), back: Some(back) });
        self.clean();
    }

    /// The pictures that a theme still needs, by name.
    pub fn pictures(&self) -> Vec<&str> {
        self.saved.iter().filter_map(|s| s.back.as_ref()).map(|b| b.picture.as_str()).filter(|p| !p.is_empty()).collect()
    }

    /// The buttons of extensions stand together, right before the one that lists them all.
    fn gather(&mut self) {
        let Some(first) = self.buttons.iter().position(|b| b.starts_with("ext:")) else { return };
        let (own, mut rest): (Vec<String>, Vec<String>) = std::mem::take(&mut self.buttons).into_iter().partition(|b| b.starts_with("ext:"));
        let at = rest.iter().position(|b| b == "extensions").unwrap_or(first);
        rest.splice(at..at, own);
        self.buttons = rest;
    }

    /// Puts a button at the end of the toolbar, or takes it away.
    pub fn pin(&mut self, button: &str, on: bool) {
        if !on {
            self.buttons.retain(|b| b != button);
        } else if can_be_button(button) && !self.buttons.iter().any(|b| b == button) {
            self.buttons.push(button.to_owned());
        }
        self.gather();
    }

    pub fn place(&mut self, button: &str, to: usize) {
        if let Some(from) = self.buttons.iter().position(|b| b == button) {
            let moved = self.buttons.remove(from);
            self.buttons.insert(to.min(self.buttons.len()), moved);
        }
        self.gather();
    }
}

/// Whether this can be the name of a kept picture. It becomes a part of a file's name.
pub fn is_key(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether this can be the name of a font. It goes into style sheets, so nothing in it may end a name there.
pub fn is_font(name: &str) -> bool {
    !name.is_empty() && name.trim() == name && name.chars().count() <= 64 && name.chars().all(|c| c.is_alphanumeric() || " -_.&+()".contains(c))
}

/// One of Dust's own, or "ext:" and the number of an extension.
fn can_be_button(name: &str) -> bool {
    BUTTONS.contains(&name) || name.strip_prefix("ext:").is_some_and(crate::extension::is_id)
}

/// The start of a text the person typed, without space around it.
pub fn short(text: &str, limit: usize) -> String {
    text.trim().chars().filter(|c| !c.is_control()).take(limit).collect::<String>().trim_end().to_owned()
}

/// A picture that can be shown as it is, and nothing that could mean something else to the page.
pub fn is_picture(address: &str) -> bool {
    ["jpeg", "png", "webp"].iter().filter_map(|kind| address.strip_prefix(&format!("data:image/{kind};base64,")))
        .any(|data| !data.is_empty() && data.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')))
}

fn tidy(color: &str) -> Option<String> {
    parse(color).map(hex)
}

fn parse(color: &str) -> Option<Rgb> {
    let digits = color.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let part = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok().map(|v| f64::from(v) / 255.0);
    Some([part(0)?, part(2)?, part(4)?])
}

fn hex(c: Rgb) -> String {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn luminance(c: Rgb) -> f64 {
    let [r, g, b] = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn between(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// How well two colours can be told apart, from 1 to 21. Text needs 4.5.
pub fn contrast(a: &str, b: &str) -> f64 {
    parse(a).zip(parse(b)).map_or(1.0, |(a, b)| between(a, b))
}

fn mix(a: Rgb, b: Rgb, share: f64) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * share)
}

fn hsl(h: f64, s: f64, l: f64) -> Rgb {
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + h * 12.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

fn hue_and_strength([r, g, b]: Rgb) -> (f64, f64) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (d, l) = (max - min, (max + min) / 2.0);
    if d < 1e-6 {
        return (0.0, 0.0);
    }
    let h = if max == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h / 6.0, d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6))
}

/// The nearest colour to the wanted one that can be read on this background.
fn readable(wanted: Rgb, on: Rgb) -> Rgb {
    let goal = if between([0.0; 3], on) > between([1.0; 3], on) { [0.0; 3] } else { [1.0; 3] };
    // Rounding to whole steps must not take it below the limit.
    (0..=20).map(|i| mix(wanted, goal, f64::from(i) / 20.0)).find(|c| between(*c, on) >= 4.55).unwrap_or(goal)
}

struct Base {
    strip: Rgb, end: Rgb, bar: Rgb, field: Rgb, page: Rgb, text: Rgb, muted: Rgb, line: Rgb, accent: Rgb, mote: Rgb, danger: Rgb,
}

fn known(c: &str) -> Rgb {
    parse(c).unwrap_or_default()
}

fn base(color: Option<Rgb>, glow: Option<Rgb>, dark: bool) -> Base {
    let danger = known(if dark { "#ff9d94" } else { "#b3261e" });
    let Some(color) = color else {
        let c = if dark { ["#1c2030", "#1a1d26", "#282d3a", "#11131a", "#f4f6fa", "#aeb6c5", "#2b303d", "#a5b5ff", "#f0b866", "#2a2138"] }
            else { ["#dfe5fa", "#f6f7fc", "#eaedf6", "#ffffff", "#171a21", "#566074", "#dde1ec", "#3e58c9", "#a8741a", "#f1dff2"] }.map(known);
        return Base { strip: c[0], end: glow.map_or(c[9], |g| like(g, c[0])), bar: c[1], field: c[2], page: c[3], text: c[4], muted: c[5], line: c[6], accent: c[7], mote: c[8], danger };
    };
    let (h, s) = hue_and_strength(color);
    let far = |l: f64, share: f64| { let (h, s) = hue_and_strength(glow.unwrap_or(color)); hsl(h, (s * share).min(share), l) };
    let tone = |share: f64, l: f64| hsl(h, (s * share).min(share), l);
    if dark {
        Base { strip: tone(0.42, 0.155), end: far(0.17, 0.42), bar: tone(0.3, 0.135), field: tone(0.28, 0.205), page: tone(0.34, 0.085), text: tone(0.25, 0.94), muted: tone(0.2, 0.72),
            line: tone(0.25, 0.25), accent: tone(0.8, 0.72), mote: tone(0.9, 0.68), danger }
    } else {
        Base { strip: tone(0.62, 0.885), end: far(0.89, 0.62), bar: tone(0.5, 0.968), field: tone(0.45, 0.93), page: tone(0.6, 0.995), text: tone(0.3, 0.12), muted: tone(0.2, 0.36),
            line: tone(0.35, 0.83), accent: tone(0.8, 0.36), mote: tone(0.8, 0.5), danger }
    }
}

pub fn palette(style: &Style, dark: bool) -> Palette {
    let own = if dark { &style.dark } else { &style.light };
    let chosen = |part: &str| own.get(part).and_then(|c| parse(c));
    derive(base(style.color.as_deref().and_then(parse), style.glow.as_deref().and_then(parse), dark), dark, chosen)
}

/// Private windows look different at a glance, so they keep their own colours.
pub fn private_palette() -> Palette {
    let c = ["#17181b", "#232529", "#34373d", "#1b1c1f", "#f1f3f6", "#b3b8c1", "#3b3f46", "#b9cdf0", "#8d98ab", "#ff9d94", "#23272f"].map(known);
    derive(Base { strip: c[0], end: c[10], bar: c[1], field: c[2], page: c[3], text: c[4], muted: c[5], line: c[6], accent: c[7], mote: c[8], danger: c[9] }, true, |_| None)
}

/// The hue of one colour, as light as the other.
fn like(color: Rgb, light: Rgb) -> Rgb {
    let (h, s) = hue_and_strength(color);
    let l = (light.iter().copied().fold(0.0, f64::max) + light.iter().copied().fold(1.0, f64::min)) / 2.0;
    hsl(h, (s * 0.5).min(0.5), l)
}

fn derive(b: Base, dark: bool, own: impl Fn(&str) -> Option<Rgb>) -> Palette {
    const NAMES: [[&str; 5]; 5] = [
        ["strip", "strip-text", "strip-muted", "strip-ink", "strip-danger"], ["bar", "bar-text", "bar-muted", "bar-ink", "bar-danger"],
        ["field", "field-text", "field-muted", "field-ink", "field-danger"], ["page", "page-text", "page-muted", "page-ink", "page-danger"],
        ["address", "address-text", "address-muted", "address-ink", "address-danger"],
    ];
    let mut p = Palette::new();
    let accent = own("accent").unwrap_or(b.accent);
    let bar = own("bar").unwrap_or(b.bar);
    // Boxes follow a bar with its own colour, so they never look forgotten.
    let field = own("field").unwrap_or_else(|| if own("bar").is_some() { mix(bar, readable(b.text, bar), 0.09) } else { b.field });
    let (strip, page) = (own("strip").unwrap_or(b.strip), own("page").unwrap_or(b.page));
    // The address and the open tab stand out from the frame: towards the page in light, and sunk into it in the dark.
    let address = own("field").unwrap_or_else(|| mix(strip, page, if dark { 0.62 } else { 0.86 }));
    for (names, ground) in NAMES.iter().zip([strip, bar, field, page, address]) {
        // The person's own text colour is used wherever it can be read.
        let text = own("text").filter(|c| between(*c, ground) >= 4.5).unwrap_or_else(|| readable(b.text, ground));
        let muted = if own("text").is_some() { mix(text, ground, 0.3) } else { b.muted };
        for (name, color) in names.iter().zip([ground, text, if between(muted, ground) >= 4.5 { muted } else { readable(mix(text, ground, 0.35), ground) }, readable(accent, ground), readable(b.danger, ground)]) {
            p.insert(name, hex(color));
        }
    }
    // What is written on the frame can be read from one end to the other.
    let end = if own("strip").is_some() { strip } else { b.end };
    let on_frame = [&p["strip-text"], &p["strip-muted"], &p["strip-ink"]].map(|c| parse(c).unwrap_or_default());
    let end = (0..=10).map(|i| mix(end, strip, f64::from(i) / 10.0)).find(|e| on_frame.iter().all(|c| between(*c, *e) >= 4.5)).unwrap_or(strip);
    p.insert("strip-end", hex(end));
    p.insert("line", hex(own("line").unwrap_or_else(|| if own("bar").is_some() { mix(bar, readable(b.text, bar), 0.15) } else { b.line })));
    p.insert("accent", hex(accent));
    p.insert("on-accent", hex(if between([1.0; 3], accent) >= 4.5 { [1.0; 3] } else { [0.0; 3] }));
    p.insert("mote", hex(own("mote").unwrap_or(b.mote)));
    p
}
