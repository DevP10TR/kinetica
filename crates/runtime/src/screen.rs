//! Full-screen terminal programs. The program draws every frame from scratch;
//! `show` sends only the cells that changed.
//!
//! Tests set KIN_SCREEN to a script such as `80x24 down down enter print q`:
//! each `show` then takes one step, time moves 16 ms per frame, and `print`
//! writes the frame as plain text. No terminal is needed.

use crate::{P, items, mk_str, now_ms, st};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use crossterm::{cursor, execute, terminal};
use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Copy, PartialEq, Default)]
pub struct Style {
    /// 0 is the terminal's own color, 1..=16 a named one, above that 0x1rrggbb.
    pub fg: u32,
    pub bg: u32,
    pub attr: u8,
}
pub const BOLD: u8 = 1;
pub const DIM: u8 = 2;
pub const UNDER: u8 = 4;
pub const REV: u8 = 8;
/// The letter lies on the picture of its cell.
pub const ON: u8 = 16;

/// As a background: the one that is there already.
pub const KEEP: u32 = 0x4000_0000;
#[derive(Clone, Copy, PartialEq)]
struct Cell {
    /// '\0' is the right half of a wide character.
    ch: char,
    s: Style,
    /// The picture that lies here, and which of its cells this is. The letter stands for it where pictures do not work.
    pic: (u32, u32),
}
const EMPTY: Cell = Cell { ch: ' ', s: Style { fg: 0, bg: 0, attr: 0 }, pic: (0, 0) };

/// A picture on the screen, 10 x 20 dots for a cell.
struct Picture {
    w: usize,
    px: Vec<u32>,
    /// The color of the terminal under each cell.
    under: Vec<u32>,
}
/// Something drawn over a row of cells.
#[derive(Clone, Copy, PartialEq)]
enum Over {
    Icon(char),
    /// The picture and its first cell here.
    Picture(u32, u32),
}

struct Table {
    top: usize,
    /// Where the rows were drawn: x, y, width, height, row count.
    area: (i64, i64, i64, i64, usize),
}
struct Ease {
    from: f64,
    to: f64,
    start: f64,
    ms: f64,
}
pub struct Screen {
    pub w: i64,
    pub h: i64,
    now: Vec<Cell>,
    shown: Vec<Cell>,
    pub keys: VecDeque<String>,
    pub mouse: (i64, i64),
    pub clicked: bool,
    /// The left button is held.
    pub down: bool,
    /// The right button was pressed.
    pub right: bool,
    /// Nothing is drawn outside: left, top, right, bottom.
    pub clip: (i64, i64, i64, i64),
    /// The cells are drawn in a window of our own; `closed` after somebody closed it.
    win: bool,
    pub closed: bool,
    /// How many cells the next border leaves open for its label.
    pub gap: i64,
    /// The last frame in the window, and its size.
    ready: (Vec<u32>, usize, usize),
    tables: HashMap<String, Table>,
    eases: HashMap<String, Ease>,
    /// Icons on the terminal now.
    over: Vec<(usize, usize, Over)>,
    pictures: HashMap<u32, Picture>,
    /// What was last shown at a place, and since when.
    places: HashMap<(i64, i64, i64, i64), (u32, f64)>,
    script: Option<VecDeque<String>>,
    frame: f64,
    last: f64,
}
/// Length of the last frame in ms, on the screen or in a window.
static STEP: AtomicU64 = AtomicU64::new(16f64.to_bits());
pub fn set_step(ms: f64) {
    STEP.store(ms.to_bits(), Relaxed);
}
/// Milliseconds since the last frame.
pub fn step() -> f64 {
    f64::from_bits(STEP.load(Relaxed))
}
static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);

/// Whether a grid of letters is open: `kui.show` and `kui.close` are for it then.
pub fn on() -> bool {
    SCREEN.lock().unwrap().is_some()
}

/// Runs `f` on the open screen; opens it if the program forgot to.
pub fn with<T>(f: impl FnOnce(&mut Screen) -> T) -> T {
    let mut g = SCREEN.lock().unwrap();
    if g.is_none() {
        *g = Some(open(""));
    }
    f(g.as_mut().unwrap())
}

fn open(title: &str) -> Screen {
    let mut script = None;
    let (mut w, mut h) = (80, 24);
    if let Ok(s) = std::env::var("KIN_SCREEN") {
        let mut v: VecDeque<String> = s.split_whitespace().map(String::from).collect();
        if let Some((a, b)) = v.front().and_then(|f| f.split_once('x')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))) {
            (w, h) = (a, b);
            v.pop_front();
        }
        script = Some(v);
    } else {
        crate::flush();
        if terminal::enable_raw_mode().is_err() {
            eprintln!("this program needs a terminal window");
            std::process::exit(1);
        }
        let _ = execute!(
            std::io::stdout(),
            terminal::EnterAlternateScreen,
            event::EnableMouseCapture,
            cursor::Hide,
            terminal::SetTitle(title)
        );
        (w, h) = terminal::size().map_or((w, h), |(a, b)| (a as i64, b as i64));
    }
    blank(w, h, script, false)
}
fn blank(w: i64, h: i64, script: Option<VecDeque<String>>, win: bool) -> Screen {
    let n = (w * h) as usize;
    Screen {
        w,
        h,
        now: vec![EMPTY; n],
        shown: vec![Cell { ch: '\u{1}', ..EMPTY }; n],
        keys: VecDeque::new(),
        mouse: (-1, -1),
        clicked: false,
        down: false,
        right: false,
        clip: (0, 0, w, h),
        win,
        closed: false,
        gap: 0,
        ready: (vec![], 0, 0),
        tables: HashMap::new(),
        eases: HashMap::new(),
        over: vec![],
        pictures: HashMap::new(),
        places: HashMap::new(),
        script,
        frame: 0.0,
        last: now_ms(),
    }
}

/// Gives the terminal back. Safe to call at any time, also from error handling.
pub fn restore() {
    let s = match SCREEN.try_lock() {
        Ok(mut g) => g.take(),
        Err(_) => return,
    };
    if s.as_ref().is_some_and(|s| s.win) {
        crate::sixel::WINDOW.store(false, Relaxed);
        crate::window::window_close();
    } else if s.is_some_and(|s| s.script.is_none()) {
        let mut o = std::io::stdout();
        let _ = write!(o, "\x1b[0m");
        let _ = execute!(o, cursor::Show, event::DisableMouseCapture, terminal::LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

pub fn color(n: &str) -> Option<u32> {
    const NAMES: [&str; 8] = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
    if let Some(h) = n.strip_prefix('#') {
        return (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(|v| v | 0x100_0000);
    }
    if n == "gray" || n == "grey" {
        return Some(9);
    }
    let (n, add) = n.strip_prefix("bright_").map_or((n, 1), |n| (n, 9));
    NAMES.iter().position(|x| *x == n).map(|i| i as u32 + add)
}
/// Reads a style like `bold yellow on blue`. Unknown words have no effect.
fn style(s: &str) -> Style {
    let mut r = Style::default();
    let mut back = false;
    for w in s.split_whitespace() {
        match w {
            "on" => back = true,
            "bold" => r.attr |= BOLD,
            "dim" => r.attr |= DIM,
            "underline" => r.attr |= UNDER,
            "reverse" => r.attr |= REV,
            _ => {
                if let Some(c) = color(w) {
                    *(if back { &mut r.bg } else { &mut r.fg }) = c;
                }
            }
        }
    }
    r
}

/// The same words as codes for a terminal.
pub fn codes(look: &str) -> String {
    let s = style(look);
    let mut o = String::new();
    for (bit, code) in [(BOLD, "1"), (DIM, "2"), (UNDER, "4"), (REV, "7")] {
        if s.attr & bit != 0 {
            o += &format!("\x1b[{code}m");
        }
    }
    for (c, k) in [(s.fg, 0), (s.bg, 10)] {
        match c {
            0 => {}
            1..=8 => o += &format!("\x1b[{}m", c + 29 + k),
            9..=16 => o += &format!("\x1b[{}m", c + 81 + k),
            _ => o += &format!("\x1b[{};2;{};{};{}m", 38 + k, c >> 16 & 255, c >> 8 & 255, c & 255),
        }
    }
    o
}
pub fn width(s: &str) -> i64 {
    s.chars().map(|c| c.width().unwrap_or(0) as i64).sum()
}
/// Shortens text to `w` columns, ending in `…` when something was cut.
pub fn fit(s: &str, w: i64) -> String {
    if width(s) <= w {
        return s.into();
    }
    let (mut o, mut n) = (String::new(), 0);
    for c in s.chars() {
        let k = c.width().unwrap_or(0) as i64;
        if n + k > w - 1 {
            break;
        }
        n += k;
        o.push(c);
    }
    if w > 0 {
        o.push('…');
    }
    o
}

impl Screen {
    fn inside(&self, x: i64, y: i64) -> bool {
        let c = self.clip;
        x >= 0 && y >= 0 && x < self.w && y < self.h && x >= c.0 && y >= c.1 && x < c.2 && y < c.3
    }
    pub fn put(&mut self, x: i64, y: i64, ch: char, s: Style) {
        if !self.inside(x, y) {
            return;
        }
        let i = (y * self.w + x) as usize;
        // Overwriting half of a wide character blanks the other half.
        if self.now[i].ch == '\0' && ch != '\0' && x > 0 {
            self.now[i - 1].ch = ' ';
        }
        if x + 1 < self.w && self.now[i + 1].ch == '\0' {
            self.now[i + 1].ch = ' ';
        }
        let mut s = s;
        if s.bg == KEEP {
            s.bg = self.now[i].s.bg;
        }
        self.now[i] = Cell { ch, s, pic: (0, 0) };
    }
    pub fn text(&mut self, mut x: i64, y: i64, t: &str, s: Style) {
        for c in t.chars() {
            match c.width() {
                Some(0) | None => {}
                Some(2) => {
                    if x + 1 < self.w {
                        self.put(x, y, c, s);
                        self.put(x + 1, y, '\0', s);
                    }
                    x += 2;
                }
                _ => {
                    self.put(x, y, c, s);
                    x += 1;
                }
            }
        }
    }
    pub fn fill(&mut self, x: i64, y: i64, w: i64, h: i64, s: Style) {
        for j in y.max(0)..(y.saturating_add(h)).min(self.h) {
            for i in x.max(0)..(x.saturating_add(w)).min(self.w) {
                self.put(i, j, ' ', s);
            }
        }
    }
    pub fn time(&self) -> f64 {
        if self.script.is_some() { self.frame * 16.0 } else { now_ms() }
    }

    fn table(&mut self, name: &str, (x, y, w, h): (i64, i64, i64, i64), head: &[&str], rows: &[i64], sel: i64) {
        let body = (h - 1).max(0) as usize;
        let t = self.tables.entry(name.into()).or_insert(Table { top: 0, area: (0, 0, 0, 0, 0) });
        if sel >= 0 {
            let s = sel as usize;
            t.top = t.top.min(s).max((s + 1).saturating_sub(body));
        }
        t.top = t.top.min(rows.len().saturating_sub(body));
        t.area = (x, y + 1, w, body as i64, rows.len());
        let top = t.top;
        let cell = |r: usize, c: usize| -> &str { unsafe { items(rows[r] as P).get(c).map_or("", |v| st(*v as P)) } };
        // Columns get what they need; the widest one takes the rest.
        let seen = top..rows.len().min(top + body);
        let mut cols: Vec<i64> = (0..head.len())
            .map(|c| seen.clone().map(|r| width(cell(r, c))).max().unwrap_or(0).max(width(head[c])).min(w / 2) + 2)
            .collect();
        let sum: i64 = cols.iter().sum();
        if let Some(widest) = cols.iter_mut().rev().max_by_key(|c| **c) {
            *widest = (*widest + w - 1 - sum).max(4);
        }
        let hs = style("bold cyan");
        self.fill(x, y, w, h, Style::default());
        let bar = rows.len() > body && body > 0;
        for line in 0..=seen.len() {
            let mut cx = x;
            let st = if line == 0 {
                hs
            } else if (top + line - 1) as i64 == sel {
                style("bold white on blue")
            } else {
                Style::default()
            };
            if line > 0 && st.bg != 0 {
                self.fill(x, y + line as i64, w - bar as i64, 1, st);
            }
            for (c, cw) in cols.iter().enumerate() {
                let t = if line == 0 { head[c] } else { cell(top + line - 1, c) };
                let room = (cw - 1).min(x + w - cx - bar as i64);
                self.text(cx, y + line as i64, &fit(t, room), st);
                cx += cw;
            }
        }
        if bar {
            let size = (body * body / rows.len()).max(1);
            let at = top * (body - size) / (rows.len() - body);
            for i in 0..body {
                let c = if i >= at && i < at + size { '█' } else { '│' };
                self.put(x + w - 1, y + 1 + i as i64, c, style("gray"));
            }
        }
    }

    fn sgr(s: Style, o: &mut String) {
        o.push_str("\x1b[0");
        for (bit, code) in [(BOLD, 1), (DIM, 2), (UNDER, 4), (REV, 7)] {
            if s.attr & bit != 0 {
                let _ = write!(o, ";{code}");
            }
        }
        for (c, base) in [(s.fg, 30), (s.bg, 40)] {
            let _ = match c {
                0 => Ok(()),
                1..=8 => write!(o, ";{}", base + c - 1),
                9..=16 => write!(o, ";{}", base + 60 + c - 9),
                _ => write!(o, ";{};2;{};{};{}", base + 8, c >> 16 & 255, c >> 8 & 255, c & 255),
            };
        }
        o.push('m');
    }

    /// Icons and rows of pictures among the cells: first cell, width, what it is.
    fn find_over(&self, v: &[Cell]) -> Vec<(usize, usize, Over)> {
        let mut out = vec![];
        let mut i = 0;
        while i < v.len() {
            let row = &v[i..(i / self.w as usize + 1) * self.w as usize];
            let c = row[0];
            let mut n = 1;
            if c.pic.0 != 0 {
                n = row.iter().enumerate().take_while(|(k, x)| x.pic == (c.pic.0, c.pic.1 + *k as u32)).count();
                out.push((i, n, Over::Picture(c.pic.0, c.pic.1)));
            } else if let Some((_, _, size)) = crate::sixel::shape(c.ch) {
                n = 1 + row[1..].iter().take(2 * size - 1).take_while(|c| c.ch == ' ' && c.pic.0 == 0).count();
                out.push((i, n, Over::Icon(c.ch)));
            }
            i += n;
        }
        out
    }
    /// The dots of a picture for `n` cells from cell `at`.
    fn dots(p: &Picture, at: usize, n: usize) -> Vec<u32> {
        let (row, col) = (at / p.w, at % p.w);
        (0..20).flat_map(|y| &p.px[(row * 20 + y) * p.w * 10 + col * 10..][..n * 10]).copied().collect()
    }
    /// The screen as a picture, for a look at it without a terminal.
    fn save(&self, file: &str) -> bool {
        let mut d = crate::draw::Draw::new(self.w as usize * 10, self.h as usize * 20, 1.0);
        self.paint(&mut d, (10, 20), &vec![true; self.h as usize]);
        d.save(file)
    }
    /// Draws the lines of cells that `lines` tells, with cells of that many pixels.
    fn paint(&self, d: &mut crate::draw::Draw, (cw, ch): (usize, usize), lines: &[bool]) {
        use crate::sixel::{BACK, FRONT, rgb};
        let k = d.scale();
        let (cx, cy) = (cw as f64 / k, ch as f64 / k);
        let size = cx / d.ui_char_width('M', 1.0, "mono");
        let up = (cy - d.ui_height(size, "mono")) / 2.0;
        let one = 1.0 / k;
        let w = self.w as usize;
        let look = |s: Style| {
            let (mut f, mut b) = (rgb(s.fg, FRONT), rgb(s.bg, BACK));
            if s.attr & REV != 0 {
                (f, b) = (b, f);
            }
            if s.attr & DIM != 0 {
                f = [16, 8, 0].iter().map(|k| ((f >> k & 255) + (b >> k & 255)) / 2 << k).sum();
            }
            (f, b)
        };
        let place = |i: usize| ((i % w) as f64 * cx, (i / w) as f64 * cy);
        for (i, c) in self.now.iter().enumerate().filter(|x| lines[x.0 / w]) {
            let back = if let Some(p) = self.pictures.get(&c.pic.0) { rgb(p.under[c.pic.1 as usize], BACK) } else { look(c.s).1 };
            let (px, py) = (i % w * cw, i / w * ch);
            // The cells at the edges take the pixels that are left.
            let right = if i % w == w - 1 { d.w } else { (px + cw).min(d.w) };
            let below = if i / w + 1 == self.h as usize { d.h } else { (py + ch).min(d.h) };
            for y in py.min(d.h)..below {
                let from = y * d.w;
                d.px[from + px.min(d.w)..from + right].fill(0xff00_0000 | back);
            }
        }
        for (i, c) in self.now.iter().enumerate().filter(|x| lines[x.0 / w]) {
            if c.ch == ' ' && c.s.attr == 0 {
                continue;
            }
            let (x, y) = place(i);
            let color = format!("#{:06x}", look(c.s).0);
            if c.pic.0 == 0 && !matches!(c.ch, ' ' | '\0') && crate::sixel::shape(c.ch).is_none() {
                let bold = if c.s.attr & BOLD != 0 { "bold " } else { "" };
                d.ui_text(x, y + up, &c.ch.to_string(), size, &format!("{bold}mono {color}"));
            }
            if c.s.attr & UNDER != 0 {
                d.ui_rect(x, y + cy - 2.0 * one, cx, one, 0.0, &color);
            }
        }
        for (i, n, o) in self.find_over(&self.now).into_iter().filter(|x| lines[x.0 / w]) {
            let (x, y) = place(i);
            // As it is, or as big as the cells.
            let big = |n: usize| if (cw, ch) == (10, 20) && k == 1.0 { (0.0, 0.0) } else { (n as f64 * cx, cy) };
            match o {
                Over::Icon(c) => {
                    if let Some((paths, line, size)) = crate::sixel::shape(c) {
                        let side = 20 * size;
                        let mut k = crate::draw::Draw::new(side, side, 1.0);
                        k.icon(0.0, 0.0, side as f64, &format!("#{:06x}", look(self.now[i].s).0), &paths.split('|').collect::<Vec<_>>());
                        let w = side.min(10 * n);
                        let b = big(1);
                        let px = (0..20).flat_map(|y| &k.px[(line * 20 + y) * side..][..w]).copied().collect();
                        d.image(x, y, b.0 * w as f64 / 10.0, b.1, &crate::image::Image { w, h: 20, px });
                    }
                }
                Over::Picture(id, at) => {
                    let px = Self::dots(&self.pictures[&id], at as usize, n);
                    d.image(x, y, big(n).0, big(n).1, &crate::image::Image { w: 10 * n, h: 20, px });
                }
            }
        }
        for (i, c) in self.now.iter().enumerate().filter(|x| lines[x.0 / w] && x.1.pic.0 != 0 && x.1.s.attr & ON != 0) {
            let (x, y) = place(i);
            d.ui_text(x, y + up, &c.ch.to_string(), size, &format!("mono #{:06x}", look(c.s).0));
        }
    }
    /// A label in the line of a border: the letters lie on what is there, and the colors under them stay.
    pub fn label(&mut self, x: i64, y: i64, t: &str, s: Style) {
        for (n, ch) in t.chars().enumerate() {
            let i = x + n as i64;
            let k = (y * self.w + i) as usize;
            if !self.inside(i, y) || unicode_width::UnicodeWidthStr::width(t) != t.chars().count() || self.now[k].pic.0 == 0 {
                self.text(i, y, &t.chars().skip(n).collect::<String>(), s);
                return;
            }
            if ch == ' ' {
                continue;
            }
            if crate::sixel::how() == crate::sixel::How::Script {
                self.now[k].ch = ch;
                self.now[k].s = Style { fg: s.fg, attr: s.attr | ON, ..self.now[k].s };
                continue;
            }
            // A terminal has either a letter or a picture in a cell, so the letter goes into the picture.
            let (Some(px), Some(p)) = (self.seen(k), self.pictures.get(&self.now[k].pic.0)) else { continue };
            let under = p.under[self.now[k].pic.1 as usize];
            let fg = crate::sixel::rgb(s.fg, crate::sixel::FRONT);
            let id = px.iter().fold(0x811c_9dc5u32 ^ under ^ fg.rotate_left(8) ^ ch as u32, |h, v| (h ^ v).wrapping_mul(16_777_619).rotate_left(5)) | 1;
            if !self.pictures.contains_key(&id) {
                let mut d = crate::draw::Draw::new(10, 20, 1.0);
                d.px = px.iter().map(|p| 0xff00_0000 | p).collect();
                let size = 10.0 / d.ui_char_width('M', 1.0, "mono");
                let up = (20.0 - d.ui_height(size, "mono")) / 2.0;
                d.ui_text(0.0, up, &ch.to_string(), size, &format!("mono #{fg:06x}"));
                self.pictures.insert(id, Picture { w: 1, px: d.px, under: vec![under] });
            }
            self.now[k].pic = (id, 0);
        }
    }
    /// Lines of text; an icon is its other text.
    fn plain(&self) -> Vec<Vec<Cell>> {
        let mut v = self.now.clone();
        let others = crate::sixel::OTHERS.lock().unwrap();
        for i in 0..v.len() {
            if let Some(t) = others.get(&v[i].ch) {
                let (s, left) = (v[i].s, self.w as usize - i % self.w as usize);
                v[i].ch = ' ';
                for (k, ch) in t.chars().take(left).enumerate() {
                    v[i + k] = Cell { ch, s, pic: (0, 0) };
                }
            }
        }
        v.chunks(self.w as usize).map(|l| l.to_vec()).collect()
    }

    pub fn show(&mut self) {
        self.frame += 1.0;
        (self.clicked, self.right) = (false, false);
        self.clip = (0, 0, self.w, self.h);
        if self.win {
            self.show_window();
        } else if self.script.is_some() {
            self.scripted();
        } else {
            // Synchronized output, so that a frame never appears half drawn.
            let mut o = String::from("\x1b[?2026h");
            let mut cur = None;
            // A picture lies over its cells: when one of them changes, all have to be written.
            let over = self.find_over(&self.now);
            let mut again = vec![false; self.now.len()];
            if !over.is_empty() || !self.over.is_empty() {
                let all: Vec<_> = over.iter().chain(&self.over).copied().collect();
                let mut more = true;
                while more {
                    more = false;
                    for (i, n, _) in &all {
                        let r = *i..(*i + *n).min(again.len());
                        if r.clone().any(|k| again[k] || self.now[k] != self.shown[k]) && !r.clone().all(|k| again[k]) {
                            again[r].fill(true);
                            more = true;
                        }
                    }
                }
            }
            // Our own terminal gets the dots first, and shows them where their letter is.
            let mut letters = HashMap::new();
            if crate::sixel::how() == crate::sixel::How::Ours {
                for (i, n, what) in over.iter().filter(|v| again[v.0]) {
                    if let Over::Picture(id, first) = what {
                        let t = crate::sixel::pack(&Self::dots(&self.pictures[id], *first as usize, *n), 10 * n);
                        letters.insert(*i, crate::sixel::letter(&t, *n, &mut o));
                    }
                }
            }
            for y in 0..self.h {
                let mut at = -1;
                for x in 0..self.w {
                    let i = (y * self.w + x) as usize;
                    let c = self.now[i];
                    if c == self.shown[i] && !again[i] || c.ch == '\0' {
                        continue;
                    }
                    if at != x {
                        let _ = write!(o, "\x1b[{};{}H", y + 1, x + 1);
                    }
                    let mut c = c;
                    if let Some(p) = self.pictures.get(&c.pic.0) {
                        c.ch = letters.get(&i).copied().unwrap_or(' ');
                        c.s = Style { bg: p.under[c.pic.1 as usize], ..Style::default() };
                    } else if crate::sixel::shape(c.ch).is_some() {
                        c.ch = ' ';
                    }
                    if cur != Some(c.s) {
                        Self::sgr(c.s, &mut o);
                        cur = Some(c.s);
                    }
                    o.push(c.ch);
                    at = x + c.ch.width().unwrap_or(1) as i64;
                }
            }
            for (i, n, what) in over.iter().filter(|v| again[v.0]) {
                let t = match what {
                    Over::Icon(ch) => {
                        let st = self.now[*i].s;
                        crate::sixel::picture(*ch, *n, crate::sixel::rgb(st.fg, crate::sixel::FRONT), crate::sixel::rgb(st.bg, crate::sixel::BACK))
                    }
                    Over::Picture(id, first) if letters.is_empty() => crate::sixel::pack(&Self::dots(&self.pictures[id], *first as usize, *n), 10 * n),
                    _ => continue,
                };
                let _ = write!(o, "\x1b[{};{}H{t}", *i as i64 / self.w + 1, *i as i64 % self.w + 1);
            }
            self.over = over;
            o.push_str("\x1b[?2026l");
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(o.as_bytes());
            let _ = out.flush();
            drop(out);
            std::mem::swap(&mut self.shown, &mut self.now);
            if self.pictures.len() > 30 {
                let used: std::collections::HashSet<u32> = self.shown.iter().map(|c| c.pic.0).collect();
                self.pictures.retain(|k, _| used.contains(k));
            }
            // Wait for the next frame, but answer input at once.
            let next = self.last + 16.0;
            loop {
                let left = (next - now_ms()).max(0.0);
                match event::poll(std::time::Duration::from_micros((left * 1000.0) as u64)) {
                    Ok(true) => {
                        if let Ok(e) = event::read() {
                            self.event(e);
                        }
                    }
                    _ => break,
                }
                if now_ms() >= next || !self.keys.is_empty() {
                    break;
                }
            }
            let t = now_ms();
            set_step(t - self.last);
            self.last = t;
        }
        self.now.fill(EMPTY);
        self.clip = (0, 0, self.w, self.h);
    }

    /// The cells in a window of our own; only lines that changed are drawn again.
    fn show_window(&mut self) {
        use crate::window as win;
        let k = {
            let mut g = crate::draw::DRAW.lock().unwrap();
            let Some(d) = g.as_mut() else { return };
            let (k, w) = (d.scale(), self.w as usize);
            let cell = Self::cell(k);
            let same = self.ready.1 == d.w && self.ready.2 == d.h && self.ready.0.len() == d.px.len();
            if same {
                d.px.copy_from_slice(&self.ready.0);
            } else {
                d.px.fill(0xff00_0000 | crate::sixel::rgb(self.now[0].s.bg, crate::sixel::BACK));
            }
            let lines: Vec<bool> = (0..self.h as usize).map(|y| !same || self.now[y * w..(y + 1) * w] != self.shown[y * w..(y + 1) * w]).collect();
            if lines.contains(&true) {
                // Letters may reach into the lines next to theirs; those get their pixels back.
                let near: Vec<bool> = (0..lines.len()).map(|y| lines[y.saturating_sub(1)..(y + 2).min(lines.len())].contains(&true)).collect();
                self.paint(d, cell, &near);
                if same {
                    for y in (0..lines.len()).filter(|y| !near[*y]) {
                        let r = (y * cell.1 * d.w).min(d.px.len())..((y + 1) * cell.1 * d.w).min(d.px.len());
                        d.px[r.clone()].copy_from_slice(&self.ready.0[r]);
                    }
                }
                self.ready = (d.px.clone(), d.w, d.h);
            }
            k
        };
        std::mem::swap(&mut self.shown, &mut self.now);
        if self.pictures.len() > 30 {
            let used: std::collections::HashSet<u32> = self.shown.iter().map(|c| c.pic.0).collect();
            self.pictures.retain(|k, _| used.contains(k));
        }
        if win::window_show() == 0 {
            self.closed = true;
            return;
        }
        loop {
            let k = win::next_key();
            if k.is_empty() {
                break;
            }
            self.keys.push_back(k);
        }
        let _ = k;
        let (w, h, k) = crate::draw::with(|d| (d.w, d.h, d.scale()));
        let (cw, ch) = Self::cell(k);
        self.mouse = ((win::window_mouse_x() * k / cw as f64).floor() as i64, (win::window_mouse_y() * k / ch as f64).floor() as i64);
        (self.clicked, self.down, self.right) = (win::window_clicked() != 0, win::window_pressed() != 0, win::window_right_clicked() != 0);
        let wheel = win::window_wheel();
        for _ in 0..wheel.abs().ceil().min(20.0) as usize {
            self.keys.push_back(if wheel > 0.0 { "wheelup" } else { "wheeldown" }.into());
        }
        self.set_size((w / cw).max(10) as i64, (h / ch).max(4) as i64);
    }
    /// Pixels of a cell in a window.
    fn cell(k: f64) -> (usize, usize) {
        ((10.0 * k).round().max(1.0) as usize, (20.0 * k).round().max(1.0) as usize)
    }
    fn set_size(&mut self, w: i64, h: i64) {
        if (w, h) != (self.w, self.h) {
            (self.w, self.h) = (w, h);
            let n = (w * h) as usize;
            self.now = vec![EMPTY; n];
            self.shown = vec![Cell { ch: '\u{1}', ..EMPTY }; n];
            self.over.clear();
            self.ready.0.clear();
        }
    }

    fn event(&mut self, e: Event) {
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                // ctrl+left, shift+end, alt+up and so on.
                let m = |x| k.modifiers.contains(x);
                let named = match k.code {
                    KeyCode::Up => "up",
                    KeyCode::Down => "down",
                    KeyCode::Left => "left",
                    KeyCode::Right => "right",
                    KeyCode::Home => "home",
                    KeyCode::End => "end",
                    KeyCode::PageUp => "pageup",
                    KeyCode::PageDown => "pagedown",
                    KeyCode::Delete => "delete",
                    KeyCode::Tab => "tab",
                    KeyCode::Enter => "enter",
                    _ => "",
                };
                if !named.is_empty() && (m(KeyModifiers::CONTROL) || m(KeyModifiers::ALT) || m(KeyModifiers::SHIFT)) {
                    let mut n = String::new();
                    for (x, t) in [(KeyModifiers::CONTROL, "ctrl+"), (KeyModifiers::ALT, "alt+"), (KeyModifiers::SHIFT, "shift+")] {
                        if m(x) {
                            n += t;
                        }
                    }
                    self.keys.push_back(n + named);
                    return;
                }
                let ctrl = k.modifiers.contains(KeyModifiers::CONTROL) && !k.modifiers.contains(KeyModifiers::ALT);
                let n = match k.code {
                    KeyCode::Char('c') if ctrl => "ctrl+c".into(),
                    KeyCode::Backspace if ctrl => "ctrl+backspace".into(),
                    KeyCode::Char(c) if ctrl && m(KeyModifiers::SHIFT) => format!("ctrl+shift+{}", c.to_lowercase()),
                    KeyCode::Char(c) if ctrl => format!("ctrl+{c}"),
                    KeyCode::Char(c) if m(KeyModifiers::ALT) && !m(KeyModifiers::CONTROL) => format!("alt+{c}"),
                    KeyCode::Char(c) => c.to_string(),
                    KeyCode::F(n) if m(KeyModifiers::SHIFT) => format!("shift+f{n}"),
                    KeyCode::F(n) => format!("f{n}"),
                    KeyCode::Up => "up".into(),
                    KeyCode::Down => "down".into(),
                    KeyCode::Left => "left".into(),
                    KeyCode::Right => "right".into(),
                    KeyCode::Enter => "enter".into(),
                    KeyCode::Esc => "esc".into(),
                    KeyCode::Tab => "tab".into(),
                    KeyCode::BackTab => "shift+tab".into(),
                    KeyCode::Backspace => "backspace".into(),
                    KeyCode::Delete => "delete".into(),
                    KeyCode::Insert => "insert".into(),
                    KeyCode::Home => "home".into(),
                    KeyCode::End => "end".into(),
                    KeyCode::PageUp => "pageup".into(),
                    KeyCode::PageDown => "pagedown".into(),
                    _ => return,
                };
                self.keys.push_back(n);
            }
            Event::Mouse(m) => {
                self.mouse = (m.column as i64, m.row as i64);
                match m.kind {
                    MouseEventKind::Down(MouseButton::Left) => (self.clicked, self.down) = (true, true),
                    MouseEventKind::Up(MouseButton::Left) => self.down = false,
                    MouseEventKind::Down(MouseButton::Right) => self.right = true,
                    MouseEventKind::ScrollUp => self.keys.push_back("wheelup".into()),
                    MouseEventKind::ScrollDown => self.keys.push_back("wheeldown".into()),
                    _ => {}
                }
            }
            Event::Resize(w, h) => {
                self.w = 0;
                self.set_size(w as i64, h as i64);
                let _ = write!(std::io::stdout(), "\x1b[0m\x1b[2J");
            }
            _ => {}
        }
    }

    fn scripted(&mut self) {
        loop {
            let Some(s) = self.script.as_mut().unwrap().pop_front() else {
                crate::flush();
                println!("script ended");
                std::process::exit(0);
            };
            // Like print, but a colored empty cell becomes a letter for its color.
            if s == "colors" {
                let mut seen = vec![];
                for l in self.plain() {
                    let mut t = String::new();
                    for c in l.iter().filter(|c| c.ch != '\0') {
                        if c.ch != ' ' || c.s.bg == 0 {
                            t.push(c.ch);
                            continue;
                        }
                        let i = seen.iter().position(|b| *b == c.s.bg).unwrap_or_else(|| {
                            seen.push(c.s.bg);
                            seen.len() - 1
                        });
                        t.push((b'a' + (i % 26) as u8) as char);
                    }
                    println!("{}", t.trim_end());
                }
                if !seen.is_empty() {
                    println!("(the letters a to {} above are empty cells, one letter for each background color)", (b'a' + (seen.len() - 1).min(25) as u8) as char);
                }
                continue;
            }
            if let Some(f) = s.strip_prefix("save:") {
                println!("{} {f}", if self.save(f) { "saved" } else { "cannot save" });
                continue;
            }
            if s == "print" {
                for l in self.plain() {
                    let t: String = l.iter().map(|c| c.ch).filter(|c| *c != '\0').collect();
                    println!("{}", t.trim_end());
                }
                continue;
            }
            if let Some(n) = s.strip_prefix("wait") {
                let n: usize = n.parse().unwrap_or(1);
                if n > 1 {
                    self.script.as_mut().unwrap().push_front(format!("wait{}", n - 1));
                }
            } else if let Some((x, y)) = s.strip_prefix('@').and_then(|s| s.split_once(',')) {
                self.mouse = (x.parse().unwrap_or(0), y.parse().unwrap_or(0));
                self.clicked = true;
            } else if let Some((how, x, y)) = s.split_once(':').and_then(|(h, p)| p.split_once(',').map(|(x, y)| (h, x, y))) {
                // `press:x,y`, `move:x,y`, `up:x,y` and `right:x,y`, as in a window.
                self.mouse = (x.parse().unwrap_or(0), y.parse().unwrap_or(0));
                match how {
                    "press" => (self.clicked, self.down) = (true, true),
                    "up" => self.down = false,
                    "right" => self.right = true,
                    _ => {}
                }
            } else if let Some(n) = s.strip_prefix("sleep:") {
                std::thread::sleep(std::time::Duration::from_millis(n.parse().unwrap_or(0)));
            } else {
                self.keys.push_back(if s == "space" { " ".into() } else { s });
            }
            return;
        }
    }
}

fn s<'a>(p: P) -> &'a str {
    unsafe { st(p) }
}

pub fn begin(title: &str) {
    let mut g = SCREEN.lock().unwrap();
    if g.is_none() {
        *g = Some(open(title));
    }
}
/// Cells in a window of our own instead of a terminal.
pub fn begin_window(title: P, w: f64, h: f64) {
    let mut g = SCREEN.lock().unwrap();
    if g.is_some() {
        return;
    }
    crate::sixel::WINDOW.store(true, Relaxed);
    crate::window::window_open(title, w, h);
    let (pw, ph, k) = crate::draw::with(|d| (d.w, d.h, d.scale()));
    let (cw, ch) = Screen::cell(k);
    let (w, h) = ((pw / cw).max(10) as i64, (ph / ch).max(4) as i64);
    *g = Some(blank(w, h, None, true));
}
pub extern "C" fn screen_open(t: P) {
    begin(s(t));
}
pub extern "C" fn screen_close() {
    restore();
}
pub extern "C" fn screen_show() {
    with(|c| c.show());
}
pub extern "C" fn screen_width() -> i64 {
    with(|c| c.w)
}
pub extern "C" fn screen_height() -> i64 {
    with(|c| c.h)
}
pub extern "C" fn screen_key() -> P {
    let k = with(|c| c.keys.pop_front()).unwrap_or_default();
    if k == "ctrl+c" {
        // Always a way out, whatever the program does with keys.
        restore();
        std::process::exit(130);
    }
    mk_str(&k)
}
pub extern "C" fn screen_text(x: i64, y: i64, t: P, st: P) {
    with(|c| c.text(x, y, s(t), style(s(st))));
}
pub extern "C" fn screen_fill(x: i64, y: i64, w: i64, h: i64, st: P) {
    with(|c| c.fill(x, y, w, h, style(s(st))));
}
/// An icon with the paths of `draw.icon`: `size` lines high, two cells wide for each line.
pub extern "C" fn screen_icon(x: i64, y: i64, size: i64, st: P, paths: P, other: P) {
    let v: Vec<&str> = unsafe { items(paths) }.iter().map(|p| s(*p as P)).collect();
    // The terminal is asked what it can do before the screen is locked.
    let t = crate::icon_text(&v.join("|"), s(other), size);
    with(|c| {
        for (i, l) in t.lines().enumerate() {
            c.text(x, y + i as i64, l, style(s(st)));
        }
    });
}
impl Screen {
    /// What a cell shows as dots, if it is more than a color: a letter or a piece of a picture.
    fn seen(&self, k: usize) -> Option<Vec<u32>> {
        use crate::sixel::{BACK, FRONT, rgb};
        let c = self.now[k];
        let full = |v: Vec<u32>, back: u32| v.into_iter().map(|p| if p >> 24 == 0 { back } else { p & 0xff_ffff }).collect();
        if let Some(p) = self.pictures.get(&c.pic.0) {
            return Some(full(Self::dots(p, c.pic.1 as usize, 1), rgb(p.under[c.pic.1 as usize], BACK)));
        }
        if matches!(c.ch, ' ' | '\0') {
            return None;
        }
        thread_local!(static LETTERS: std::cell::RefCell<HashMap<(char, u32, u32, bool), Vec<u32>>> = Default::default());
        let (mut f, mut b) = (rgb(c.s.fg, FRONT), rgb(c.s.bg, BACK));
        if c.s.attr & REV != 0 {
            (f, b) = (b, f);
        }
        let bold = c.s.attr & BOLD != 0;
        LETTERS.with(|m| {
            let mut m = m.borrow_mut();
            if m.len() > 2000 {
                m.clear();
            }
            let v = m.entry((c.ch, f, b, bold)).or_insert_with(|| {
                let mut d = crate::draw::Draw::new(10, 20, 1.0);
                let size = 10.0 / d.ui_char_width('M', 1.0, "mono");
                let up = (20.0 - d.ui_height(size, "mono")) / 2.0;
                d.ui_rect(0.0, 0.0, 10.0, 20.0, 0.0, &format!("#{b:06x}"));
                d.ui_text(0.0, up, &c.ch.to_string(), size, &format!("{}mono #{f:06x}", if bold { "bold " } else { "" }));
                full(d.px, b)
            });
            Some(v.clone())
        })
    }
    /// A colored area with round corners, a border or both. Only its shape covers what is there already.
    /// `half` leaves out the upper half of the first line and the lower of the last.
    /// A border is in the middle of the outer cells, and the color ends at it.
    /// Where a terminal shows no pictures the corners are square.
    pub fn panel(&mut self, (x, y, w, h): (i64, i64, i64, i64), half: bool, round: f64, fill: Option<(u32, u32)>, border: Option<u32>, top: i64) {
        use crate::sixel::{BACK, rgb};
        use crate::style::{even, mix};
        if w <= 0 || h <= 0 || y >= self.h || y + h <= top || fill.is_none() && border.is_none() {
            return;
        }
        let (a, b) = fill.map_or((0, 0), |(a, b)| (even(a), even(b)));
        let at = |i: i64| if a == b || w < 2 { a } else { even(mix(a, b, i as f64 / (w - 1) as f64)) };
        let place = |s: &Screen, i: i64, j: i64| (y + j >= top && s.inside(x + i, y + j)).then_some(((y + j) * s.w + x + i) as usize);
        // A thin border with small corners is made of letters.
        let fine = crate::sixel::how() != crate::sixel::How::Text && (fill.is_some() || round > 10.0);
        // From the edge of the cells to the edge of the shape, in points.
        let (ix, iy) = if border.is_some() { (4.0, 9.0) } else { (0.0, if half && h > 1 { 10.0 } else { 0.0 }) };
        let (wide, high) = (w as f64 * 10.0, h as f64 * 20.0);
        let r = round.min(wide / 2.0 - ix).min(high / 2.0 - iy).max(0.0);
        // How many cells the round part of a corner takes.
        let (cw, ch) = (((r + ix) / 10.0).ceil() as i64, ((r + iy) / 20.0).ceil() as i64);
        let gap = std::mem::take(&mut self.gap);
        let corner = |i: i64, j: i64| r >= 1.0 && (i < cw || i >= w - cw) && (j < ch || j >= h - ch);
        for j in 0..h {
            for i in 0..w {
                let rim = i == 0 || j == 0 || i == w - 1 || j == h - 1;
                let Some(k) = place(self, i, j) else { continue };
                if fill.is_none() && !rim && !(fine && corner(i, j)) {
                    continue;
                }
                let bare = j == 0 && (2..2 + gap).contains(&i);
                let c = at(i);
                let old = self.now[k];
                let bg = old.s.bg;
                let halves = border.is_none() && half && h > 1 && (j == 0 || j == h - 1);
                let maybe = fine && (corner(i, j) || border.is_some() && rim || halves);
                let seen = if maybe { self.seen(k) } else { None };
                let dots = maybe && (!halves || corner(i, j) || seen.is_some());
                if bare && !fine {
                    self.put(x + i, y + j, ' ', Style { fg: 0, bg: KEEP, attr: 0 });
                } else if let (Some(b), true) = (border, rim && !bare) {
                    let sharp = round < 1.0;
                    let ch = match (i == 0, i == w - 1, j == 0, j == h - 1) {
                        (true, _, true, _) => if sharp { '┌' } else { '╭' },
                        (_, true, true, _) => if sharp { '┐' } else { '╮' },
                        (true, _, _, true) => if sharp { '└' } else { '╰' },
                        (_, true, _, true) => if sharp { '┘' } else { '╯' },
                        (_, _, false, false) => '│',
                        _ => '─',
                    };
                    self.put(x + i, y + j, ch, Style { fg: b, bg: KEEP, attr: 0 });
                } else if halves {
                    self.put(x + i, y + j, if j == 0 { '▄' } else { '▀' }, Style { fg: c, bg: KEEP, attr: 0 });
                } else if fill.is_some() {
                    self.put(x + i, y + j, ' ', Style { fg: 0, bg: c, attr: 0 });
                }
                if !dots {
                    continue;
                }
                let back = rgb(bg, BACK);
                let mut any = false;
                let px: Vec<u32> = (0..200)
                    .map(|n| {
                        let (px, py) = ((i * 10 + n % 10) as f64 + 0.5, (j * 20 + n / 10) as f64 + 0.5);
                        // How far outside of the rounded shape this dot is.
                        let (dx, dy) = ((px - wide / 2.0).abs() - (wide / 2.0 - ix - r), (py - high / 2.0).abs() - (high / 2.0 - iy - r));
                        let far = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
                        let part = (0.5 - far).clamp(0.0, 1.0);
                        // The line is two dots wide.
                        let line = if border.is_some() && !bare { part * (far + 2.5).clamp(0.0, 1.0) } else { 0.0 };
                        let inner = if fill.is_some() { part } else { 0.0 };
                        any |= inner < 0.98;
                        let under = seen.as_ref().map(|v| v[n as usize]);
                        if under.is_none() && line.max(inner) < 0.02 {
                            return 0;
                        }
                        let c = mix(under.unwrap_or(back), c & 0xff_ffff, inner);
                        0xff00_0000 | mix(c & 0xff_ffff, border.unwrap_or(0) & 0xff_ffff, line) & 0xff_ffff
                    })
                    .collect();
                if !any && border.is_none() {
                    continue;
                }
                if px.iter().all(|p| *p == 0) || seen.as_ref().is_some_and(|v| v.iter().zip(&px).all(|(a, b)| *a == *b & 0xff_ffff)) {
                    // It is all outside of the corner.
                    self.now[k] = old;
                    continue;
                }
                let id = px.iter().fold(0x811c_9dc5u32 ^ bg, |h, v| (h ^ v).wrapping_mul(16_777_619).rotate_left(5)) | 1;
                self.pictures.entry(id).or_insert(Picture { w: 1, px, under: vec![bg] });
                self.now[k].pic = (id, 0);
            }
        }
    }
    /// A line of cells made of flat bands: how many points high, and the color; none leaves what is there.
    /// `edge` is a fine line at the right end of the bands from `from` to `to`. `ch` stands there without pictures.
    pub fn bands(&mut self, (x, y, w): (i64, i64, i64), bands: &[(usize, Option<u32>)], edge: Option<(u32, usize, usize)>, (ch, fg): (char, u32)) {
        use crate::sixel::{BACK, How, how, rgb};
        for i in x..x + w {
            if !self.inside(i, y) {
                continue;
            }
            let k = (y * self.w + i) as usize;
            let bg = self.now[k].s.bg;
            self.put(i, y, ch, Style { fg, bg: KEEP, attr: 0 });
            if how() == How::Text {
                continue;
            }
            let mut px = Vec::with_capacity(200);
            for (n, c) in bands {
                let c = c.map_or(rgb(bg, BACK), |c| c & 0xff_ffff);
                px.resize((px.len() + n * 10).min(200), 0xff00_0000 | c);
            }
            px.resize(200, 0xff00_0000 | rgb(bg, BACK));
            if let Some((c, from, to)) = edge.filter(|_| i == x + w - 1) {
                (from..to.min(20)).for_each(|n| px[n * 10 + 9] = 0xff00_0000 | c & 0xff_ffff);
            }
            let id = px.iter().fold(0x811c_9dc5u32 ^ bg, |h, v| (h ^ v).wrapping_mul(16_777_619).rotate_left(5)) | 1;
            self.pictures.entry(id).or_insert(Picture { w: 1, px, under: vec![bg] });
            self.now[k].pic = (id, 0);
        }
    }
    /// A picture that was made before; false if it is not known any more.
    pub fn again(&mut self, id: u32, (x, y, w, h): (i64, i64, i64, i64), top: i64) -> bool {
        let Some(p) = self.pictures.get(&id) else { return false };
        // What shines through is a part of the picture, so it is made again on another color.
        let same = |i: i64, j: i64| self.now[((y + j) * self.w + x + i) as usize].s.bg == p.under[(j * w + i) as usize];
        if !(0..h).all(|j| (0..w).all(|i| y + j < top || !self.inside(x + i, y + j) || same(i, j))) {
            return false;
        }
        for (i, j) in (0..h).flat_map(|j| (0..w).map(move |i| (i, j))) {
            if y + j >= top && self.inside(x + i, y + j) {
                self.put(x + i, y + j, ' ', Style { fg: 0, bg: KEEP, attr: 0 });
                self.now[((y + j) * self.w + x + i) as usize].pic = (id, (j * w + i) as u32);
            }
        }
        true
    }
}

/// Puts what was drawn with `draw` into cells: as it is where the terminal shows pictures,
/// else two dots in each cell.
pub extern "C" fn screen_picture(x: i64, y: i64, w: i64, h: i64) {
    crate::draw::with(|d| with(|c| show_canvas(c, d, (x, y, w, h), 0, false)));
}
/// Gives the number of the picture, or 0 if only cells were drawn.
pub fn show_canvas(c: &mut Screen, d: &crate::draw::Draw, (x, y, w, h): (i64, i64, i64, i64), top: i64, still: bool) -> u32 {
    let (w, h) = (w.clamp(0, 1000), h.clamp(0, 1000));
    if w == 0 || h == 0 {
        return 0;
    }
    let fine = crate::sixel::how() != crate::sixel::How::Text && w * h <= 20_000;
    let sample = |d: &crate::draw::Draw, w: i64, h: i64| -> Vec<[u32; 4]> {
        let (cw, ch) = (d.w as f64 / w as f64, d.h as f64 / h as f64);
        (0..h * w).map(|i| ((i % w) as f64 * cw, (i / w) as f64 * ch)).map(|(a, b)| d.sample(a, b, a + cw, b + ch)).collect()
    };
    let (pixels, dots) = (sample(d, w, 2 * h), if fine { sample(d, 10 * w, 20 * h) } else { vec![] });
    let color = |p: [u32; 4]| (p[3] >= 100).then_some(0x100_0000 | p[0] << 16 | p[1] << 8 | p[2]);
    {
        let mut under = vec![0; (w * h) as usize];
        let mut id = 0;
        if fine {
            for (i, u) in under.iter_mut().enumerate() {
                let (a, b) = (x + i as i64 % w, y + i as i64 / w);
                if a >= 0 && b >= top && a < c.w && b < c.h {
                    let cell = c.now[(b * c.w + a) as usize];
                    *u = c.pictures.get(&cell.pic.0).map_or(cell.s.bg, |p| p.under[cell.pic.1 as usize]);
                }
            }
            // Half clear dots take the color under them, for a terminal knows only full ones.
            let px: Vec<u32> = dots
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let back = crate::sixel::rgb(under[i / (200 * w as usize) * w as usize + i % (10 * w as usize) / 10], crate::sixel::BACK);
                    let mix = |k: u32, v: u32| (v * p[3] + (back >> k & 255) * (255 - p[3]) + 127) / 255 << k;
                    if p[3] < 8 { 0 } else { 0xff00_0000 | mix(16, p[0]) | mix(8, p[1]) | mix(0, p[2]) }
                })
                .collect();
            id = px.iter().chain(&under).fold(0x811c_9dc5u32, |h, v| (h ^ v).wrapping_mul(16_777_619).rotate_left(5)) | 1;
            // A moving picture would be too much text for a terminal: it gets cells until it rests.
            let now = c.time();
            let place = c.places.entry((x, y, w, h)).or_insert((id, f64::MIN));
            if place.0 != id {
                *place = (id, now);
            }
            if !still && c.script.is_none() && now - place.1 < 150.0 && w * h > 60 {
                id = 0;
            } else {
                c.pictures.entry(id).or_insert(Picture { w: w as usize, px, under });
            }
        }
        for j in 0..h {
            for i in 0..w {
                let (a, b) = (color(pixels[(2 * j * w + i) as usize]), color(pixels[((2 * j + 1) * w + i) as usize]));
                if y + j < top || !c.inside(x + i, y + j) {
                    continue;
                }
                let at = ((y + j) * c.w + x + i) as usize;
                let old = c.now[at].s.bg;
                match (a, b) {
                    (None, None) => {}
                    (Some(a), Some(b)) => c.put(x + i, y + j, '▀', Style { fg: a, bg: b, attr: 0 }),
                    (Some(a), None) => c.put(x + i, y + j, '▀', Style { fg: a, bg: old, attr: 0 }),
                    (None, Some(b)) => c.put(x + i, y + j, '▄', Style { fg: b, bg: old, attr: 0 }),
                }
                if id != 0 {
                    let first = ((j * 20 * w + i) * 10) as usize;
                    let any = (0..20).any(|l| dots[first + l * 10 * w as usize..][..10].iter().any(|p| p[3] >= 8));
                    if any && (a.is_some() || b.is_some() || c.now[at].ch == ' ') {
                        c.now[at].pic = (id, (j * w + i) as u32);
                    }
                }
            }
        }
        id
    }
}
pub extern "C" fn screen_window(t: P, x: i64, y: i64, w: i64, h: i64, focus: i64) {
    if w < 2 || h < 2 {
        return;
    }
    with(|c| {
        let st = style(if focus != 0 { "cyan" } else { "gray" });
        c.fill(x, y, w, h, Style::default());
        for i in x.max(0)..(x + w).min(c.w) {
            c.put(i, y, '─', st);
            c.put(i, y + h - 1, '─', st);
        }
        for j in y.max(0)..(y + h).min(c.h) {
            c.put(x, j, '│', st);
            c.put(x + w - 1, j, '│', st);
        }
        for (i, j, ch) in [(x, y, '╭'), (x + w - 1, y, '╮'), (x, y + h - 1, '╰'), (x + w - 1, y + h - 1, '╯')] {
            c.put(i, j, ch, st);
        }
        if !s(t).is_empty() && w > 6 {
            let title = format!(" {} ", fit(s(t), w - 6));
            c.text(x + 2, y, &title, Style { attr: BOLD, ..st });
        }
    });
}
pub extern "C" fn screen_table(n: P, x: i64, y: i64, w: i64, h: i64, head: P, rows: P, sel: i64) {
    let head: Vec<&str> = unsafe { items(head) }.iter().map(|v| s(*v as P)).collect();
    with(|c| c.table(s(n), (x, y, w, h), &head, unsafe { items(rows) }, sel));
}
pub extern "C" fn screen_row_at(n: P, x: i64, y: i64) -> i64 {
    with(|c| match c.tables.get(s(n)) {
        Some(t) => {
            let (tx, ty, w, h, rows) = t.area;
            let r = y - ty + t.top as i64;
            if x >= tx && x < tx + w && y >= ty && y < ty + h && r < rows as i64 { r } else { -1 }
        }
        None => -1,
    })
}
pub extern "C" fn screen_progress(x: i64, y: i64, w: i64, f: f64) {
    let f = if f.is_finite() { f.clamp(0.0, 1.0) } else { 0.0 };
    let eighths = (f * w.max(0) as f64 * 8.0).round() as i64;
    with(|c| {
        for i in 0..w.min(c.w) {
            let k = (eighths - i * 8).clamp(0, 8);
            let ch = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'][k as usize];
            c.put(x + i, y, ch, style("cyan on #303030"));
        }
    });
}
pub extern "C" fn screen_edit(v: P, k: P) -> P {
    let (mut v, k) = (s(v).to_string(), s(k));
    if k == "backspace" {
        v.pop();
    } else if k.chars().count() == 1 {
        v.push_str(k);
    }
    mk_str(&v)
}
/// One frame of `animate x to TARGET over MS`: the next value of `x`. It needs no
/// memory, so the target may change at any time, and any number of values can move.
pub extern "C" fn screen_move(x: f64, to: f64, ms: i64) -> f64 {
    let step = f64::from_bits(STEP.load(Relaxed));
    // After `ms` less than 1% of the way is left.
    let left = (to - x) * (-4.6 * step / (ms.max(1) as f64)).exp();
    if left.abs() < 0.01 { to } else { to - left }
}
/// Moves smoothly toward `to`, fast at first. A new name starts at 0.
pub extern "C" fn screen_ease(n: P, to: f64, ms: i64) -> f64 {
    with(|c| {
        let t = c.time();
        let at = |e: &Ease| {
            let p = if e.ms <= 0.0 { 1.0 } else { ((t - e.start) / e.ms).clamp(0.0, 1.0) };
            if p >= 1.0 { e.to } else { e.from + (e.to - e.from) * (1.0 - (1.0 - p).powi(3)) }
        };
        let e = c.eases.entry(s(n).into()).or_insert(Ease { from: 0.0, to, start: t, ms: ms as f64 });
        if e.to != to {
            *e = Ease { from: at(e), to, start: t, ms: ms as f64 };
        }
        at(e)
    })
}
pub extern "C" fn screen_spinner() -> P {
    mk_str(&spin(with(|c| c.time())).to_string())
}
pub fn spin(t: f64) -> char {
    ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'][(t / 80.0) as usize % 10]
}
pub extern "C" fn screen_clicked() -> i64 {
    with(|c| c.clicked as i64)
}
pub extern "C" fn screen_mouse_x() -> i64 {
    with(|c| c.mouse.0)
}
pub extern "C" fn screen_mouse_y() -> i64 {
    with(|c| c.mouse.1)
}
