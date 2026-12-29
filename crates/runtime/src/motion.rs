//! How parts of a website move, `rise 500 each 80 over lift`, and how a style becomes CSS.

use crate::style::{ACCENT, Style};
use std::fmt::Write;

const WORDS: &str = "fade rise fall left right grow blur draw, N milliseconds, wait N, each N, over lift|grow|glow, float pulse spin flow (these never end), still (nothing on the page moves)";

/// The classes and variables of a group, or the word that is wrong.
pub fn parse(t: &str) -> Result<(String, String), String> {
    let (mut class, mut vars) = (String::from("m"), String::new());
    let mut it = t.split_whitespace().peekable();
    let mut time = "t";
    while let Some(w) = it.next() {
        match w {
            "fade" | "rise" | "fall" | "left" | "right" | "grow" | "blur" => {
                time = "t";
                if !class.contains(" in") {
                    class += " in";
                }
                vars += match w {
                    "rise" => "--y:28px;",
                    "fall" => "--y:-28px;",
                    // It comes from this side.
                    "left" => "--x:-36px;",
                    "right" => "--x:36px;",
                    "grow" => "--s:.88;",
                    "blur" => "--b:10px;",
                    _ => "",
                };
            }
            "still" => class += " still",
            "draw" => {
                time = "t";
                class += " dr";
            }
            "float" | "pulse" | "spin" | "flow" => {
                time = "l";
                let _ = write!(class, " {w}");
            }
            "over" => match it.next() {
                Some(o @ ("lift" | "grow" | "glow")) => class += &format!(" o-{o}"),
                _ => return Err("`over` needs lift, grow or glow after it".into()),
            },
            "wait" | "each" => {
                let n = it.next().and_then(ms).ok_or(format!("`{w}` needs milliseconds after it, like `{w} 100`"))?;
                let _ = write!(vars, "--{}:{n}ms;", &w[..1]);
            }
            _ => {
                let n = ms(w).ok_or(format!("`{w}` is not a word of a motion: {WORDS}"))?;
                let _ = write!(vars, "--{time}:{n}ms;");
            }
        }
    }
    Ok((class, vars))
}
fn ms(w: &str) -> Option<u32> {
    w.parse().ok().filter(|n| *n <= 600_000)
}

fn color(c: u32) -> String {
    if c == ACCENT { "var(--main)".into() } else { format!("#{:06x}", c & 0xff_ffff) }
}
/// A style in the words of `kui`, for one part or one box. `part` says what its colors mean.
pub fn css(s: &Style, part: &str) -> String {
    let mut o = String::new();
    let back = s.back.filter(|b| *b != 0);
    let ink = s.color.map(|c| {
        // `readable`: what is easier to read on the color behind.
        if c > ACCENT { back.filter(|b| *b != ACCENT).map_or("var(--on)".into(), |b| color(crate::style::readable(b))) } else { color(c) }
    });
    if let Some(c) = &ink {
        let _ = match part {
            "page" => write!(o, "--ink:{c};color:{c};"),
            "progress" | "slider" | "check" => write!(o, "--main:{c};"),
            "line" => write!(o, "border-color:{c};"),
            _ => write!(o, "color:{c};"),
        };
    }
    if let Some(b) = back {
        let _ = match (part, s.back2) {
            ("page", None) => write!(o, "--bg:{};color-scheme:{};", color(b), if b != ACCENT && crate::style::readable(b) & 0xff_ffff > 0x80_0000 { "dark" } else { "light" }),
            (_, Some(c)) => write!(o, "background:linear-gradient(90deg,{},{});", color(b), color(c)),
            _ => write!(o, "background:{};", color(b)),
        };
    }
    match s.border {
        Some(0) => o += "border-color:transparent;box-shadow:none;",
        Some(c) => drop(write!(o, "border:1px solid {};", color(c))),
        None => {}
    }
    if let Some(a) = s.accent.filter(|a| *a != ACCENT) {
        let _ = write!(o, "--main:{};--on:{};", color(a), color(crate::style::readable(a)));
    }
    let mut size = |v: Option<f64>, n: &str| {
        if let Some(v) = v {
            let _ = write!(o, "{n}:{v}px;");
        }
    };
    size(s.round, "border-radius");
    size(s.pad, "padding");
    size(s.gap, "margin");
    size(s.wide, "width");
    size(s.high, "min-height");
    if s.wide.is_some() {
        o += "max-width:100%;";
    }
    if let Some(n) = s.size {
        // Large letters become smaller on a phone.
        let _ = if n > 30.0 { write!(o, "font-size:clamp({}px,{:.2}vw,{n}px);line-height:1.08;letter-spacing:-.025em;", (n * 0.58).max(28.0), n / 11.0) } else { write!(o, "font-size:{n}px;") };
    }
    if let (Some(a), Some(b)) = (&ink, s.into) {
        let _ = write!(o, "background:linear-gradient(100deg,{a},{});background-clip:text;-webkit-text-fill-color:transparent;padding-bottom:.14em;", color(b));
    }
    if let Some(c) = s.glow {
        let _ = write!(o, "box-shadow:0 0 90px -20px {};", color(c));
    }
    if s.mono == Some(true) {
        o += "font-family:'Cascadia Mono','Cascadia Code',Consolas,monospace;font-variant-ligatures:none;";
    }
    match s.bold {
        Some(true) => o += "font-weight:700;",
        Some(false) => o += "font-weight:400;",
        None => {}
    }
    match s.hidden {
        Some(true) => o += "display:none;",
        Some(false) => o += "display:revert;",
        None => {}
    }
    if let Some(a) = s.align {
        let (text, flex) = [("left", "start"), ("center", "center"), ("right", "end")][a.clamp(0, 2) as usize];
        let _ = write!(o, "text-align:{text};justify-content:{flex};--al:{flex};");
        if s.wide.is_some() {
            o += ["margin-right:auto;", "margin-left:auto;margin-right:auto;", "margin-left:auto;"][a.clamp(0, 2) as usize];
        }
    }
    if s.floating == Some(true) {
        o += "position:fixed;left:50%;top:50%;translate:-50% -50%;z-index:9;max-height:90vh;overflow:auto;box-shadow:0 18px 60px #0007;";
    }
    o
}

/// A style where a color can be two, `#0f172a|#e6edf3`: for the light and for the dark theme.
pub fn both(t: &str, f: impl Fn(&Style) -> String) -> Result<String, String> {
    if !t.contains('|') {
        return Ok(f(&crate::style::parse(t)?));
    }
    let side = |n: usize| t.split_whitespace().map(|w| w.split('|').nth(n).unwrap_or(w)).collect::<Vec<_>>().join(" ");
    let one = |n: usize| crate::style::parse(&side(n)).map(|s| f(&s).replace("color-scheme:dark;", "").replace("color-scheme:light;", ""));
    let (light, dark) = (one(0)?, one(1)?);
    // Both texts differ only in the colors.
    let (mut a, mut b, mut o) = (light.as_str(), dark.as_str(), String::new());
    while let (Some(i), Some(j)) = (a.find('#'), b.find('#')) {
        o += &a[..i];
        (a, b) = (&a[i..], &b[j..]);
        let hex = |t: &str| t[1..].find(|c: char| !c.is_ascii_hexdigit()).map_or(t.len(), |n| n + 1);
        let (x, y) = (hex(a), hex(b));
        if a[..x] == b[..y] { o += &a[..x] } else { let _ = write!(o, "light-dark({},{})", &a[..x], &b[..y]); }
        (a, b) = (&a[x..], &b[y..]);
    }
    Ok(o + a)
}
/// The rule for `button`, `button over` or `button Send`; "" for a part that websites do not have.
pub fn rule(name: &str, s: &Style) -> String {
    let (part, rest) = name.split_once(' ').unwrap_or((name, ""));
    let (label, state) = match rest.rsplit_once(' ').unwrap_or(("", rest)) {
        (l, st @ ("over" | "focus" | "chosen")) => (l, st),
        _ => (rest, ""),
    };
    let base = match part {
        "page" => "#k",
        "title" => "#k h1",
        "bar" => "#k header",
        "text" => "#k p",
        "weak" => "#k .note",
        "link" => "#k main a",
        "button" => "#k .b",
        "input" | "prompt" => "#k .f :is(input:not([type=range]),textarea,select)",
        "list" => "#k ul",
        "head" => "#k th",
        "card" => "#k :is(.card,.tile)",
        "tabs" => "#k .tabs button",
        "check" => "#k .c",
        "slider" => "#k [type=range]",
        "progress" => "#k .bar",
        "line" => "#k hr",
        "code" | "editor" => "#k pre",
        "menu" => "#k aside",
        "message" => "#toast",
        _ => return String::new(),
    };
    let mut at = base.to_string();
    if part == "button" && !label.is_empty() {
        let l: String = label.chars().filter(|c| !matches!(c, '"' | '\\' | '<' | '>' | '\n')).collect();
        let _ = write!(at, "[id=\"b:{l}\"]");
    }
    at += match state {
        "over" => ":hover",
        "focus" => ":focus",
        "chosen" if part == "tabs" => "[aria-selected=true]",
        "chosen" => ".on",
        _ => "",
    };
    format!("{at}{{{}}}", css(s, part))
}
