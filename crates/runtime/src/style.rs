//! How the parts of `app` look: `white on blue to purple round 10 border gray pad 20`.
//! Sizes are in points: 10 for a column of a terminal, 20 for a line.

use std::sync::Mutex;

/// 0x1RRGGBB, or one of these two.
pub const ACCENT: u32 = 0x200_0000;
/// Black or white, what is easier to read on the color behind.
const READABLE: u32 = 0x300_0000;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Style {
    pub color: Option<u32>,
    pub back: Option<u32>,
    /// The other end of a color that changes from left to right.
    pub back2: Option<u32>,
    pub border: Option<u32>,
    pub accent: Option<u32>,
    pub bold: Option<bool>,
    pub hidden: Option<bool>,
    /// In the middle of the screen, above everything.
    pub floating: Option<bool>,
    /// 0 left, 1 center, 2 right.
    pub align: Option<i64>,
    pub round: Option<f64>,
    pub pad: Option<f64>,
    /// Empty room around it.
    pub gap: Option<f64>,
    pub wide: Option<f64>,
    pub high: Option<f64>,
    /// Only on websites: the size of letters, their second color, a light around.
    pub size: Option<f64>,
    pub into: Option<u32>,
    pub glow: Option<u32>,
    pub mono: Option<bool>,
}
const WORDS: &str = "a color, `on` COLOR, `to` COLOR, bold, plain, hidden, shown, floating, left, center, right, round N, border COLOR, flat, pad N, gap N, wide N, high N, accent COLOR, and on websites mono, size N, into COLOR, glow COLOR";

/// Whether an app shows its light theme now.
pub static LIGHT_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// `#0f172a|#e6edf3`: a color for the light theme and one for the dark theme.
pub fn now(c: &str) -> &str {
    c.split_once('|').map_or(c, |(a, b)| if LIGHT_NOW.load(std::sync::atomic::Ordering::Relaxed) { a } else { b })
}

/// Reads a style, or tells the word that is wrong.
pub fn parse(t: &str) -> Result<Style, String> {
    let mut s = Style::default();
    let mut back = false;
    let mut it = t.split_whitespace();
    let color = |w: &str| match w {
        "accent" => Some(ACCENT),
        "readable" => Some(READABLE),
        _ => crate::draw::rgb_of(now(w)).map(|c| c | 0x100_0000),
    };
    let need = |w: Option<&str>, after: &str| w.and_then(color).ok_or(format!("`{after}` needs a color after it"));
    while let Some(w) = it.next() {
        match w {
            "on" => {
                back = true;
                (s.back, s.back2) = (Some(need(it.next(), w)?), None);
            }
            "to" if back => s.back2 = Some(need(it.next(), w)?),
            "into" => s.into = Some(need(it.next(), w)?),
            "glow" => s.glow = Some(need(it.next(), w)?),
            "border" => s.border = Some(need(it.next(), w)?),
            "accent" if it.clone().next().and_then(color).is_some() => s.accent = Some(need(it.next(), w)?),
            "flat" => s.border = Some(0),
            "mono" => s.mono = Some(true),
            "bold" => s.bold = Some(true),
            "plain" => s.bold = Some(false),
            "hidden" => s.hidden = Some(true),
            "shown" => s.hidden = Some(false),
            "floating" => s.floating = Some(true),
            "left" => s.align = Some(0),
            "center" => s.align = Some(1),
            "right" => s.align = Some(2),
            "round" | "pad" | "gap" | "wide" | "high" | "size" => {
                let n = it.next().and_then(|n| n.parse::<f64>().ok()).filter(|n| (0.0..=10_000.0).contains(n)).ok_or(format!("`{w}` needs a number after it, like `{w} 10`"))?;
                *match w {
                    "round" => &mut s.round,
                    "pad" => &mut s.pad,
                    "gap" => &mut s.gap,
                    "wide" => &mut s.wide,
                    "size" => &mut s.size,
                    _ => &mut s.high,
                } = Some(n);
            }
            _ => s.color = Some(color(w).ok_or(format!("`{w}` is not a word of a style: {WORDS}"))?),
        }
    }
    Ok(s)
}
impl Style {
    fn over(&mut self, o: &Style) {
        if o.back.is_some() {
            self.back2 = None;
        }
        macro_rules! put { ($($f:ident)*) => { $( if o.$f.is_some() { self.$f = o.$f; } )* } }
        put!(color back back2 border accent bold hidden floating align round pad gap wide high size into glow mono);
    }
}

/// The parts that can have a style, and their states.
pub const PARTS: &[&str] = &["page", "bar", "weak", "title", "text", "link", "button", "input", "list", "head", "card", "tabs", "check", "slider", "progress", "chart", "scroll", "line", "bubble", "name", "steps", "prompt", "status", "code", "plus", "minus", "menu", "message", "pane", "split", "tab", "palette", "tip", "editor", "number", "select", "found", "keyword", "string", "comment", "digit", "function", "type", "shell"];
const DARK: &[(&str, &str)] = &[
    ("page", "#e0e0e0 on #121212 accent #0178d4"),
    ("bar", "hidden bold #e0e0e0 on #242f38"),
    ("weak", "#8b949e"),
    ("title", "bold"),
    ("link", "accent"),
    ("button", "bold #e0e0e0 on #2d3640 round 10"),
    ("button over", "on #3b4753"),
    ("button focus", "readable on accent"),
    ("input", "border #454a4d round 10"),
    ("input focus", "border accent"),
    ("list", "on #1e1e1e round 10"),
    ("list focus", "bold readable on accent"),
    ("list over", "on #272727"),
    ("list chosen", "on #2f3a44"),
    ("card", "on #1e1e1e round 10 pad 20"),
    ("head", "bold accent"),
    ("tabs", "#8b949e"),
    ("tabs over", "#e0e0e0"),
    ("tabs focus", "bold accent"),
    ("check", "accent on #5a6168"),
    ("slider", "accent on #454a4d"),
    ("progress", "accent on #454a4d"),
    ("chart", "accent"),
    ("scroll", "#454a4d"),
    ("line", "#454a4d"),
    ("name", "bold accent"),
    ("steps", "#8b949e"),
    ("steps over", "#e0e0e0"),
    ("plus", "#4ebf71"),
    ("minus", "#f06a6a"),
    ("tabs chosen", "bold #e0e0e0"),
    ("bubble", "on #1b2836 round 10 pad 20"),
    ("prompt", "on #1e1e1e round 10"),
    ("status", "#8b949e"),
    ("code", "#7cc7ff on #1a222b"),
    ("menu", "on #242f38"),
    ("menu chosen", "bold readable on accent"),
    ("message", "bold readable on accent round 10"),
    ("pane head", "bold #8b949e"),
    ("split", "#30363d"),
    ("split over", "accent"),
    ("tab", "#8b949e on #1a1a1a"),
    ("tab over", "#e0e0e0 on #242424"),
    ("tab chosen", "bold #e0e0e0 on #1e1e1e"),
    ("palette", "on #1e252c border accent round 10"),
    ("tip", "#e0e0e0 on #3b4753"),
    ("editor", "#d4d4d4 on #1e1e1e"),
    ("editor chosen", "on #262a2f"),
    ("number", "#5a6168"),
    ("select", "on #264f78"),
    ("found", "on #6b5312"),
    ("keyword", "#c586c0"),
    ("string", "#ce9178"),
    ("comment", "#6a9955"),
    ("digit", "#b5cea8"),
    ("function", "#dcdcaa"),
    ("type", "#4ec9b0"),
    ("shell", "#d4d4d4 on #161616"),
];
const LIGHT: &[(&str, &str)] = &[
    ("page", "#1f2328 on #f5f5f5 accent #0060b0"),
    ("bar", "bold #1f2328 on #d8dee4"),
    ("weak", "#656d76"),
    ("button", "bold #1f2328 on #d8dee4 round 10"),
    ("button over", "on #c5ced7"),
    ("input", "border #b6bec7 round 10"),
    ("list", "on #ffffff round 10"),
    ("list over", "on #eef1f4"),
    ("list chosen", "on #d3e3f3"),
    ("card", "on #ffffff round 10 pad 20"),
    ("tabs", "#656d76"),
    ("tabs over", "#1f2328"),
    ("check", "accent on #a0a9b2"),
    ("slider", "accent on #c5ced7"),
    ("progress", "accent on #c5ced7"),
    ("scroll", "#b6bec7"),
    ("line", "#c5ced7"),
    ("steps", "#656d76"),
    ("steps over", "#1f2328"),
    ("plus", "#1a7f37"),
    ("minus", "#cf222e"),
    ("tabs chosen", "bold #1f2328"),
    ("bubble", "on #dcebfa round 10 pad 20"),
    ("prompt", "on #ffffff round 10"),
    ("status", "#656d76"),
    ("code", "#0a4a8a on #e6ebf0"),
    ("menu", "on #ffffff"),
    ("pane head", "bold #656d76"),
    ("split", "#d0d7de"),
    ("tab", "#656d76 on #e6ebf0"),
    ("tab over", "#1f2328 on #eef1f4"),
    ("tab chosen", "bold #1f2328 on #ffffff"),
    ("palette", "on #ffffff border accent round 10"),
    ("tip", "#ffffff on #3b4753"),
    ("editor", "#1f2328 on #ffffff"),
    ("editor chosen", "on #f0f3f6"),
    ("number", "#a0a9b2"),
    ("select", "on #add6ff"),
    ("found", "on #ffe08a"),
    ("keyword", "#af00db"),
    ("string", "#a31515"),
    ("comment", "#008000"),
    ("digit", "#098658"),
    ("function", "#795e26"),
    ("type", "#267f99"),
    ("shell", "#1f2328 on #fafafa"),
];

static MINE: Mutex<Vec<(String, Style)>> = Mutex::new(vec![]);
/// The ready looks, read once.
static READY: std::sync::OnceLock<[Vec<(&'static str, Style)>; 2]> = std::sync::OnceLock::new();

pub fn forget() {
    MINE.lock().unwrap().clear();
}
/// What is wrong with the name of a part.
pub fn bad_part(name: &str) -> Option<String> {
    let first = name.split_whitespace().next().unwrap_or("");
    (!PARTS.contains(&first)).then(|| format!("there is no part `{first}`: {}", PARTS.join(" ")))
}
pub fn set(name: &str, s: Style) {
    let mut m = MINE.lock().unwrap();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    match m.iter_mut().find(|x| x.0 == name) {
        // Set in every frame it stays one style.
        Some(x) => x.1.over(&s),
        None => m.push((name, s)),
    }
}
/// The look of a part: first the ready one, then what the program says of the part, then of the one with this name.
pub fn of(light: bool, part: &str, label: &str, state: &str) -> Style {
    let ready = READY.get_or_init(|| [DARK, LIGHT].map(|t| t.iter().map(|(n, s)| (*n, parse(s).unwrap())).collect()));
    let mut out = Style::default();
    let mut add = |n: &str| {
        for t in if light { &ready[..] } else { &ready[..1] } {
            if let Some(x) = t.iter().find(|x| x.0 == n) {
                out.over(&x.1);
            }
        }
    };
    let with = format!("{part} {state}");
    add(part);
    if !state.is_empty() {
        add(&with);
    }
    let m = MINE.lock().unwrap();
    // Names of styles have single spaces; an icon ends with one.
    let label = &label.split_whitespace().collect::<Vec<_>>().join(" ");
    let named = format!("{part} {label}");
    // A chosen line keeps its own look while its list has the keys.
    let chosen = if state == "focus" { "chosen" } else { state };
    for n in [part.to_string(), format!("{part} {chosen}"), with, named.clone(), format!("{named} {chosen}"), format!("{named} {state}")] {
        if let Some(x) = m.iter().find(|x| x.0 == n && !(label.is_empty() && n.ends_with(' '))) {
            out.over(&x.1);
        }
    }
    let accent = if part == "page" { out.accent } else { m.iter().find(|x| x.0 == "page").and_then(|x| x.1.accent) };
    let accent = accent.filter(|a| *a < ACCENT).unwrap_or_else(|| ready[light as usize][0].1.accent.unwrap());
    let fix = |c: &mut Option<u32>| {
        if *c == Some(ACCENT) {
            *c = Some(accent);
        }
    };
    out.accent = Some(accent);
    fix(&mut out.back);
    fix(&mut out.back2);
    fix(&mut out.border);
    fix(&mut out.color);
    if out.color == Some(READABLE) {
        out.color = Some(readable(out.back.unwrap_or(accent)));
    }
    out
}
pub fn readable(back: u32) -> u32 {
    let (r, g, b) = (back >> 16 & 255, back >> 8 & 255, back & 255);
    if r * 3 + g * 6 + b > 1500 { 0x110_1014 } else { 0x1ff_ffff }
}
pub fn mix(a: u32, b: u32, t: f64) -> u32 {
    let f = |k: u32| ((a >> k & 255) as f64 * (1.0 - t) + (b >> k & 255) as f64 * t + 0.5) as u32;
    0x100_0000 | f(16) << 16 | f(8) << 8 | f(0)
}
/// The nearest color that a picture in a terminal can have, so that its cells and pictures look the same.
pub fn even(c: u32) -> u32 {
    let f = |k: u32| (((c >> k & 255) * 100 + 127) / 255 * 255 + 50) / 100;
    if c > 0x1ff_ffff { c } else { 0x100_0000 | f(16) << 16 | f(8) << 8 | f(0) }
}
