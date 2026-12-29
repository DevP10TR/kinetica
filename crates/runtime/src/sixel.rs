//! Icons in terminals that are not ours. Windows Terminal (from 1.22) shows real pictures that
//! are sent as text, "sixel"; there one cell is always 10 x 20 dots, whatever the font is.
//!
//! A program holds an icon as a private letter and spaces. Only here, on the way out, the letter
//! becomes a picture, so lengths, tables and `screen` need to know nothing about it.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::IsTerminal;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq)]
pub enum How {
    /// Another text instead.
    Text,
    /// Our terminal gets the shape.
    Ours,
    Sixel,
    /// KIN_SCREEN: letters stay, `print` shows the other text and `save` the picture.
    Script,
}
/// What a letter is in plain text.
pub static OTHERS: Mutex<std::collections::BTreeMap<char, String>> = Mutex::new(std::collections::BTreeMap::new());

/// Cells are drawn in a window of our own.
pub static WINDOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn how() -> How {
    if WINDOW.load(std::sync::atomic::Ordering::Relaxed) {
        return How::Script;
    }
    static HOW: OnceLock<How> = OnceLock::new();
    *HOW.get_or_init(|| {
        if std::env::var_os("KIN_SCREEN").is_some() {
            return How::Script;
        }
        // For tests, and for terminals that do not tell the truth.
        match std::env::var("KIN_SIXEL").as_deref() {
            Ok("1") => return How::Sixel,
            Ok("0") => return How::Text,
            _ => {}
        }
        if !std::io::stdout().is_terminal() {
            How::Text
        } else if std::env::var_os("KIN_ICONS").is_some() {
            How::Ours
        } else if can_sixel() {
            How::Sixel
        } else {
            How::Text
        }
    })
}

/// Asks the terminal what it can do; the answer comes as if it was typed.
#[cfg(windows)]
fn can_sixel() -> bool {
    use std::io::Write;
    type H = *mut std::ffi::c_void;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Record {
        kind: u16,
        _pad: u16,
        down: i32,
        _repeat: u16,
        _key: u16,
        _scan: u16,
        ch: u16,
        _state: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n: u32) -> H;
        fn GetConsoleMode(h: H, m: *mut u32) -> i32;
        fn SetConsoleMode(h: H, m: u32) -> i32;
        fn WaitForSingleObject(h: H, ms: u32) -> u32;
        fn ReadConsoleInputW(h: H, r: *mut Record, n: u32, got: *mut u32) -> i32;
        fn WriteConsoleInputW(h: H, r: *const Record, n: u32, got: *mut u32) -> i32;
    }
    unsafe {
        let h = GetStdHandle(-10i32 as u32);
        let mut old = 0;
        if GetConsoleMode(h, &mut old) == 0 || SetConsoleMode(h, 0x200) == 0 {
            return false;
        }
        let mut o = std::io::stdout().lock();
        let _ = o.write_all(b"\x1b[c");
        let _ = o.flush();
        let (mut text, mut other) = (String::new(), vec![]);
        let end = std::time::Instant::now() + std::time::Duration::from_millis(400);
        let mut done = false;
        while !done {
            let left = end.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
            if left == 0 || WaitForSingleObject(h, left) != 0 {
                break;
            }
            let mut r = [Record { kind: 0, _pad: 0, down: 0, _repeat: 0, _key: 0, _scan: 0, ch: 0, _state: 0 }; 1];
            let mut n = 0;
            if ReadConsoleInputW(h, r.as_mut_ptr(), 1, &mut n) == 0 || n == 0 {
                break;
            }
            let c = char::from_u32(r[0].ch as u32).unwrap_or('\0');
            let ours = r[0].kind == 1 && (c == '\x1b' && text.is_empty() || !text.is_empty() && (c.is_ascii_digit() || "[?;c".contains(c)));
            if !ours {
                other.push(r[0]);
            } else if r[0].down != 0 {
                text.push(c);
                done = c == 'c';
            }
        }
        SetConsoleMode(h, old);
        // What the person typed meanwhile is given back.
        if !other.is_empty() {
            let mut n = 0;
            WriteConsoleInputW(h, other.as_ptr(), other.len() as u32, &mut n);
        }
        done && text.trim_start_matches("\x1b[?").trim_end_matches('c').split(';').skip(1).any(|p| p == "4")
    }
}
#[cfg(not(windows))]
fn can_sixel() -> bool {
    false
}

/// The colors of the terminal: 0 is its own, 1..=16 have names, above that 0x1rrggbb.
pub fn rgb(c: u32, own: u32) -> u32 {
    const NAMED: [u32; 16] = [
        0x0c0c0c, 0xc50f1f, 0x13a10e, 0xc19c00, 0x0037da, 0x881798, 0x3a96dd, 0xcccccc, 0x767676, 0xe74856, 0x16c60c, 0xf9f1a5, 0x3b78ff, 0xb4009e, 0x61d6d6, 0xf2f2f2,
    ];
    match c {
        0 => own,
        1..=16 => NAMED[c as usize - 1],
        _ => c & 0xff_ffff,
    }
}
pub const FRONT: u32 = 0xcccccc;
pub const BACK: u32 = 0x0c0c0c;

/// The paths, the line and the size behind a private letter.
pub fn shape(c: char) -> Option<(String, usize, usize)> {
    if !('\u{e000}'..'\u{f770}').contains(&c) || !matches!(how(), How::Sixel | How::Script) {
        return None;
    }
    let v = crate::SHAPES.lock().unwrap();
    let mut p = v.iter().find(|x| x.1 == c)?.0.rsplitn(3, ';');
    let (size, line) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    Some((p.next()?.to_string(), line, size))
}

/// One line of an icon as a picture, `cells` wide.
pub fn picture(c: char, cells: usize, front: u32, back: u32) -> String {
    static READY: Mutex<Option<HashMap<(char, usize, u32, u32), String>>> = Mutex::new(None);
    let mut ready = READY.lock().unwrap();
    let ready = ready.get_or_insert_default();
    if let Some(s) = ready.get(&(c, cells, front, back)) {
        return s.clone();
    }
    let Some((paths, line, size)) = shape(c) else { return String::new() };
    let side = 20 * size;
    let mut d = crate::draw::Draw::new(side, side, side as f64 / 24.0);
    d.icon(0.0, 0.0, 24.0, &format!("#{front:06x}"), &paths.split('|').collect::<Vec<_>>());
    let w = side.min(10 * cells);
    // Seven steps between the color of the icon and the color behind it make smooth edges.
    // One color is exact; only an icon with colors of its own is read back from the dots.
    let many = paths.contains('#');
    let px: Vec<u32> = (0..20 * w)
        .map(|i| {
            let p = d.px[(line * 20 + i / w) * side + i % w];
            let a = p >> 24;
            match (a * 7 + 127) / 255 {
                0 => 0,
                n => {
                    let one = |k: u32| if many { ((p >> k & 255) * 255 / a).min(255) } else { front >> k & 255 };
                    let mix = |k: u32| (one(k) * n + (back >> k & 255) * (7 - n)) / 7 << k;
                    0xff00_0000 | mix(16) | mix(8) | mix(0)
                }
            }
        })
        .collect();
    let o = pack(&px, w);
    if ready.len() > 4000 {
        ready.clear();
    }
    ready.insert((c, cells, front, back), o.clone());
    o
}

/// Text on its way to the terminal, with pictures in place of the private letters.
pub fn out(t: &str) -> Cow<'_, str> {
    static COLORS: Mutex<(u32, u32)> = Mutex::new((0, 0));
    if crate::SHAPES.lock().unwrap().is_empty() || !matches!(how(), How::Sixel | How::Script) {
        return t.into();
    }
    let mut now = COLORS.lock().unwrap();
    let mut o = String::with_capacity(t.len() + 1000);
    let mut i = 0;
    while let Some(c) = t[i..].chars().next() {
        let from = i;
        i += c.len_utf8();
        if c == '\x1b' && t[i..].starts_with('[') {
            let n = t[i + 1..].find(|c: char| !c.is_ascii_digit() && c != ';').unwrap_or(t.len() - i - 1);
            if t[i + 1 + n..].starts_with('m') {
                colors(&t[i + 1..i + 1 + n], &mut now);
            }
            i += 1 + n;
        } else if let Some((_, _, size)) = shape(c) {
            let blank = t[i..].bytes().take(2 * size - 1).take_while(|b| *b == b' ').count();
            i += blank;
            if how() == How::Script {
                let t = OTHERS.lock().unwrap().get(&c).cloned().unwrap_or_default();
                o += &t;
                o += &" ".repeat((1 + blank).saturating_sub(unicode_width::UnicodeWidthStr::width(&*t)));
                continue;
            }
            let _ = write!(o, "\x1b7{}\x1b8{}\x1b8\x1b[{}C", " ".repeat(1 + blank), picture(c, 1 + blank, rgb(now.0, FRONT), rgb(now.1, BACK)), 1 + blank);
            continue;
        }
        o.push_str(&t[from..i]);
    }
    o.into()
}
/// Follows the colors of `\e[...m`.
fn colors(codes: &str, now: &mut (u32, u32)) {
    let v: Vec<u32> = codes.split(';').map(|p| p.parse().unwrap_or(0)).collect();
    let mut i = 0;
    while i < v.len() {
        let c = v[i];
        match c {
            0 => *now = (0, 0),
            30..=37 => now.0 = c - 29,
            90..=97 => now.0 = c - 81,
            39 => now.0 = 0,
            40..=47 => now.1 = c - 39,
            100..=107 => now.1 = c - 91,
            49 => now.1 = 0,
            38 | 48 => {
                if v.get(i + 1) == Some(&2) && i + 4 < v.len() {
                    let x = 0x100_0000 | (v[i + 2] & 255) << 16 | (v[i + 3] & 255) << 8 | v[i + 4] & 255;
                    *(if c == 38 { &mut now.0 } else { &mut now.1 }) = x;
                    i += 4;
                } else {
                    i += 2;
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// Pixels, 20 rows of them, as sixel text. Those without alpha stay as they are on the screen.
pub fn pack(px: &[u32], w: usize) -> String {
    // At most 255 colors: fewer steps until they fit.
    let mut lost = 0;
    let (names, dots) = loop {
        let mut names: HashMap<u32, usize> = HashMap::new();
        let half = (1u32 << lost) >> 1;
        let cut = |v: u32| (v + half).min(255) >> lost;
        let dots: Vec<usize> = px
            .iter()
            .map(|p| {
                if p >> 24 == 0 {
                    return 0;
                }
                let c = cut(p >> 16 & 255) << 16 | cut(p >> 8 & 255) << 8 | cut(p & 255);
                let n = names.len() + 1;
                *names.entry(c).or_insert(n)
            })
            .collect();
        if names.len() < 256 {
            break (names, dots);
        }
        lost += 1;
    };
    let h = px.len() / w;
    let mut o = format!("\x1bP0;1;0q\"1;1;{w};{h}");
    let mut names: Vec<_> = names.into_iter().collect();
    names.sort_by_key(|n| n.1);
    for (c, n) in &names {
        let part = |k: u32| (((c >> k & 255) << lost).min(255) * 100 + 127) / 255;
        let _ = write!(o, "#{n};2;{};{};{}", part(16), part(8), part(0));
    }
    for (b, band) in dots.chunks(6 * w).enumerate() {
        if b > 0 {
            o.push('-');
        }
        let mut used: Vec<usize> = band.iter().copied().filter(|d| *d > 0).collect();
        used.sort();
        used.dedup();
        for n in used {
            let row: Vec<u8> = (0..w).map(|x| 63 + (0..band.len() / w).map(|i| ((band[i * w + x] == n) as u8) << i).sum::<u8>()).collect();
            let end = row.iter().rposition(|b| *b != 63).map_or(0, |i| i + 1);
            let _ = write!(o, "#{n}");
            for g in row[..end].chunk_by(|a, b| a == b) {
                let _ = if g.len() > 3 { write!(o, "!{}{}", g.len(), g[0] as char) } else { write!(o, "{}", (g[0] as char).to_string().repeat(g.len())) };
            }
            o.push('$');
        }
    }
    o.push_str("\x1b\\");
    o
}

/// A letter for a picture in our own terminal, which gets the dots once.
pub fn letter(t: &str, cells: usize, o: &mut String) -> char {
    static SENT: Mutex<(Vec<String>, usize)> = Mutex::new((vec![], 0));
    const N: usize = 400;
    let mut g = SENT.lock().unwrap();
    let c = |i: usize| char::from_u32(0xf770 + i as u32).unwrap();
    if let Some(i) = g.0.iter().position(|x| x == t) {
        return c(i);
    }
    let i = g.1 % N;
    g.1 += 1;
    if i < g.0.len() { g.0[i] = t.into() } else { g.0.push(t.into()) }
    let body = t.trim_start_matches("\x1bP0;1;0q").trim_end_matches("\x1b\\");
    let _ = write!(o, "\x1b]7778;{};{cells};{body}\x07", c(i));
    c(i)
}
