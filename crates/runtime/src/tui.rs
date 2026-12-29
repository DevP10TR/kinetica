//! The parts of `kui` in a terminal: the same calls as in a window, drawn with letters.
//! Everything is placed from top to bottom; the page scrolls when it is longer than the screen.

use crate::marks;
use crate::screen::{self, KEEP, Screen, Style};
use crate::style;
mod code;
mod colors;
mod parts;
mod vt;
pub use parts::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

static ON: AtomicBool = AtomicBool::new(false);
pub fn on() -> bool {
    ON.load(Relaxed)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Page,
    Row,
    Card,
    Side,
    /// Panels, and one of them.
    Split,
    Pane,
}
struct Box_ {
    kind: Kind,
    x: i64,
    y: i64,
    w: i64,
    /// Next free line.
    at: i64,
    /// For a row: its number, how wide its parts are, how many came, the highest one.
    n: usize,
    wide: Vec<Option<i64>>,
    col: usize,
    high: i64,
    top: i64,
    /// For a card: its number and the room around what is in it.
    seq: usize,
    pad: (i64, i64),
    least: i64,
    gap: (i64, i64),
    floating: bool,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Rect {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}
impl Rect {
    fn has(&self, p: Option<(i64, i64)>) -> bool {
        p.is_some_and(|(x, y)| x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h)
    }
}
/// The options of an open `choose`, drawn over everything else.
struct Menu {
    r: Rect,
    items: Vec<String>,
    at: usize,
}
#[derive(Default)]
pub struct State {
    title: String,
    light: bool,
    accent: Option<u32>,
    focus: String,
    /// Parts that can have the focus, in the last frame and in this one, with their lines.
    before: Vec<(String, Rect)>,
    order: Vec<(String, Rect)>,
    rows: Vec<Vec<Option<i64>>>,
    rows_now: Vec<Vec<Option<i64>>>,
    /// Whether a row has parts that are higher than a line.
    tall: Vec<bool>,
    tall_now: Vec<bool>,
    boxes: Vec<Box_>,
    scroll: i64,
    follow: bool,
    keys: Vec<String>,
    click: Option<(i64, i64)>,
    mouse: (i64, i64),
    down: bool,
    wheel: i64,
    /// Place of the cursor in a field, by letters.
    cursors: HashMap<String, usize>,
    tops: HashMap<String, i64>,
    menu: Option<(String, usize)>,
    draw_menu: Option<Menu>,
    note: String,
    note_at: f64,
    started: bool,
    /// Heights of the cards in the last frame and in this one: they are drawn before what is in them.
    cards: Vec<i64>,
    cards_now: Vec<i64>,
    look: Option<Look>,
    /// Steps that are open.
    open: HashSet<String>,
    /// What stays at the bottom: hint, text, cursor.
    prompt: Option<(String, Vec<char>, Option<usize>)>,
    status: Option<(String, String)>,
    /// 1 with the line at the top, 0 without it.
    head: i64,
    foot: i64,
    foot_click: bool,
    sent: bool,
    away: bool,
    pictures: HashMap<(String, i64, u64), u32>,
    /// Where the floating box is on the screen, and the click and the mouse that belong to it.
    float: Option<Rect>,
    float_now: Option<Rect>,
    held: (Option<(i64, i64)>, (i64, i64)),
    pop: Option<Pop>,
    /// Drawn at the end: over the parts, and over everything.
    late: Vec<Late>,
    over: Vec<Late>,
    /// Where the last part is on the screen.
    last: Rect,
    tip: (Rect, f64),
    split: Vec<Split>,
    kept: Vec<Kept>,
    /// Sizes of panels in cells, 0 for those that share the rest.
    splits: HashMap<String, Vec<i64>>,
    pane_scroll: HashMap<String, i64>,
    drag: Option<(String, usize)>,
    drag_in: String,
    /// The mouse is on a border that moves: 1 to the sides, 2 up and down.
    border: usize,
    border_old: usize,
    /// Colors that the frame of the window has.
    framed: (u32, u32),
    /// Panels take the whole screen, so the page does not scroll.
    full: bool,
    menus: Vec<String>,
    menus_now: Vec<String>,
    closed: i64,
    /// The program itself decides about its end; the person wants the end now.
    asks: bool,
    leaving: bool,
    /// The program gives the keys to the part with this name.
    want: String,
    codes: HashMap<String, code::Code>,
    shells: HashMap<String, Shell>,
}
static STATE: Mutex<Option<State>> = Mutex::new(None);

#[derive(Clone, Copy)]
pub struct Look {
    /// The color of the page. Parts are drawn on what is under them.
    page: u32,
    back: u32,
    pane: u32,
    edge: u32,
    text: u32,
    weak: u32,
    accent: u32,
}
impl State {
    fn look(&mut self) -> Look {
        if let Some(l) = self.look {
            return l;
        }
        let of = |p, st| style::of(self.light, p, "", st);
        let (page, input, menu) = (of("page", ""), of("input", ""), of("menu", ""));
        let accent = self.accent.or(page.accent).unwrap();
        let l = Look {
            page: page.back.unwrap(),
            back: KEEP,
            pane: menu.back.unwrap(),
            edge: input.border.filter(|b| *b != 0).unwrap_or(0x145_4a4d),
            text: page.color.unwrap(),
            weak: of("weak", "").color.unwrap(),
            accent,
        };
        self.look = Some(l);
        l
    }
    /// The style of a part, with the color that `app.accent` chose.
    fn style(&self, part: &str, label: &str, state: &str) -> style::Style {
        let mut s = style::of(self.light, part, label, state);
        if let (Some(new), old) = (self.accent, s.accent) {
            for c in [&mut s.back, &mut s.back2, &mut s.border, &mut s.color] {
                if *c == old {
                    *c = Some(new);
                }
            }
        }
        s
    }
    fn take(&mut self, k: &[&str]) -> bool {
        let n = self.keys.len();
        self.keys.retain(|x| !k.contains(&x.as_str()));
        n != self.keys.len()
    }
    /// Room for a part. `natural` is the width of parts that need no more, like buttons.
    fn room(&mut self, h: i64, natural: Option<i64>) -> Rect {
        let r = self.room_(h, natural);
        self.last = Rect { y: r.y - self.scroll, ..r };
        r
    }
    fn room_(&mut self, h: i64, natural: Option<i64>) -> Rect {
        let b = self.boxes.last_mut().unwrap();
        if b.kind != Kind::Row {
            let r = Rect { x: b.x, y: b.at, w: natural.unwrap_or(b.w).min(b.w), h };
            b.at += h;
            return r;
        }
        let (x, w) = b.column();
        b.wide_now(&mut self.rows_now, natural);
        b.high = b.high.max(h);
        // Low parts stand in the middle of high ones.
        let y = b.y + if h == 1 && b.wide.len() > 1 && self.tall.get(b.n).copied().unwrap_or(true) { 1 } else { 0 };
        b.least |= (h > 1) as i64;
        b.high = b.high.max(h + y - b.y);
        Rect { x, y, w: natural.unwrap_or(w).min(w), h }
    }
    /// Registers a part for tab; true while it has the focus.
    fn part(&mut self, id: String, r: Rect) -> bool {
        if self.click.is_some() && r.has(self.click) && self.menu.is_none() {
            self.focus = id.clone();
        }
        let wanted = !self.want.is_empty() && id[2..] == self.want;
        if wanted {
            self.want.clear();
        }
        if self.focus.is_empty() || wanted {
            self.focus = id.clone();
        }
        let f = self.focus == id;
        self.order.push((id, r));
        f
    }
    fn over(&self, r: Rect) -> bool {
        self.menu.is_none() && r.has(Some(self.mouse))
    }
    fn clicked(&mut self, r: Rect) -> bool {
        let y = self.menu.is_none() && r.has(self.click);
        if y {
            self.click = None;
        }
        y
    }
}
impl Box_ {
    fn column(&self) -> (i64, i64) {
        let n = self.wide.len().max(self.col + 1) as i64;
        let fixed: i64 = self.wide.iter().flatten().sum();
        let free = n - self.wide.iter().flatten().count() as i64;
        let rest = (self.w - fixed - (n - 1)).max(free);
        let of = |i: usize| self.wide.get(i).copied().flatten().unwrap_or(rest / free.max(1));
        let x = self.x + (0..self.col).map(|i| of(i) + 1).sum::<i64>();
        // The last free part takes what the division left.
        let last = (0..self.wide.len()).rev().find(|i| self.wide[*i].is_none()) == Some(self.col);
        (x, (of(self.col) + if last && free > 0 { rest % free } else { 0 }).min((self.x + self.w - x).max(0)))
    }
    fn wide_now(&mut self, rows: &mut [Vec<Option<i64>>], natural: Option<i64>) {
        rows[self.n].push(natural);
        self.col += 1;
    }
}

fn with<T>(f: impl FnOnce(&mut State, &mut Screen, Look) -> T) -> T {
    let mut g = STATE.lock().unwrap();
    let s = g.get_or_insert_default();
    if s.boxes.is_empty() {
        screen::with(|c| begin(s, c));
    }
    let l = s.look();
    screen::with(|c| f(s, c, l))
}
fn st(fg: u32, bg: u32) -> Style {
    Style { fg, bg, attr: 0 }
}
fn bold(fg: u32, bg: u32) -> Style {
    Style { fg, bg, attr: screen::BOLD }
}
fn cut(s: &str, w: i64) -> String {
    screen::fit(s, w.max(0))
}
/// The letters of a style.
fn ink(x: &style::Style, l: &Look) -> Style {
    Style { fg: x.color.unwrap_or(l.text), bg: KEEP, attr: if x.bold == Some(true) { screen::BOLD } else { 0 } }
}
/// The area of a part with its color, round corners or a border. A border has its label in the line.
fn panel(s: &State, c: &mut Screen, r: Rect, x: &style::Style, half: bool, label: &str, l: &Look) {
    let border = x.border.filter(|b| *b != 0);
    let round = x.round.unwrap_or(0.0);
    let name = cut(&format!(" {label} "), r.w - 4);
    if border.is_some() && !label.is_empty() {
        c.gap = name.width() as i64;
    }
    c.panel((r.x, r.y - s.scroll, r.w, r.h), half, round, x.back.map(|b| (b, x.back2.unwrap_or(b))), border, s.head);
    if let (Some(b), false) = (border, label.is_empty()) {
        let y = r.y - s.scroll;
        if y >= s.head {
            c.label(r.x + 2, y, &name, Style { fg: if b == l.accent { b } else { l.weak }, bg: KEEP, attr: 0 });
        }
    } else if !label.is_empty() {
        put(s, c, r.x + 2, r.y, label, r.w - 4, st(l.weak, KEEP));
    }
}
/// Columns and lines for points.
fn cells(x: f64, one: f64) -> i64 {
    (x / one).round().clamp(0.0, 1000.0) as i64
}
/// Draws in the page, which may be scrolled; nothing goes over the title.
fn put(s: &State, c: &mut Screen, x: i64, y: i64, t: &str, w: i64, style: Style) {
    let y = y - s.scroll;
    if y >= s.head && w > 0 {
        c.text(x, y, &cut(t, w), style);
    }
}
fn area(s: &State, c: &mut Screen, r: Rect, style: Style) {
    let y = (r.y - s.scroll).max(s.head);
    c.fill(r.x, y, r.w, r.y + r.h - s.scroll - y, style);
}
fn begin(s: &mut State, c: &mut Screen) {
    s.keys = c.keys.drain(..).collect();
    s.mouse = (c.mouse.0, c.mouse.1 + s.scroll);
    let on_foot = s.foot > 0 && c.mouse.1 >= c.h - s.foot;
    s.foot_click = c.clicked && on_foot;
    s.click = (c.clicked && c.mouse.1 >= s.head && !on_foot).then_some(s.mouse);
    if on_foot {
        s.mouse.1 = -1000;
    }
    // What lies under a floating box gets neither clicks nor the mouse.
    s.float = s.float_now.take();
    s.held = (None, (-1000, -1000));
    if let Some(r) = s.float
        && (s.menu.is_some() || r.has(Some(c.mouse)))
    {
        s.held = (s.click.take(), s.mouse);
        s.mouse.1 = -1000;
    }
    s.down = c.down;
    s.wheel = s.keys.iter().map(|k| (k == "wheeldown") as i64 - (k == "wheelup") as i64).sum();
    s.take(&["wheelup", "wheeldown"]);
    s.pop_first(c);
    s.kept.clear();
    s.split.clear();
    s.late.clear();
    s.over.clear();
    s.full = false;
    s.menus = std::mem::take(&mut s.menus_now);
    // In code and in a terminal the tab key writes.
    let writes = s.focus.starts_with("e:") || s.focus.starts_with("v:");
    if s.menu.is_none() {
        let step = |s: &mut State, by: i64| {
            let n = s.before.len() as i64;
            if n > 0 {
                let at = s.before.iter().position(|x| x.0 == s.focus).map_or(if by > 0 { -1 } else { n }, |i| i as i64);
                s.focus = s.before[(at + by).rem_euclid(n) as usize].0.clone();
                s.follow = true;
            }
        };
        if !writes && s.take(&["tab"]) {
            step(s, 1);
        }
        if !writes && s.take(&["shift+tab"]) {
            step(s, -1);
        }
        // Where the arrows have no other use, they go to the next part.
        if !["i:", "a:", "l:", "t:", "s:", "e:", "v:", "d:"].iter().any(|k| s.focus.starts_with(k)) || s.focus.starts_with("i:") {
            if s.take(&["down"]) {
                step(s, 1);
            }
            if s.take(&["up"]) {
                step(s, -1);
            }
        }
        if !s.started || s.before.iter().any(|x| x.0 == s.focus) {
        } else {
            s.focus.clear();
        }
    }
    s.started = true;
    s.look = None;
    s.prompt = None;
    s.status = None;
    s.cards_now.clear();
    let l = s.look();
    c.fill(0, 0, c.w, c.h, st(l.text, l.page));
    s.head = (s.style("bar", "", "").hidden != Some(true)) as i64;
    let top = 1 + s.head;
    s.boxes = vec![Box_ { kind: Kind::Page, x: 2, y: top, w: (c.w - 4).max(4), at: top, n: 0, wide: vec![], col: 0, high: 0, top, seq: 0, pad: (0, 0), least: 0, gap: (0, 0), floating: false }];
    s.order.clear();
    s.rows_now.clear();
    s.tall_now.clear();
    s.draw_menu = None;
}

fn finish(s: &mut State, c: &mut Screen) {
    let l = s.look();
    while s.boxes.len() > 1 {
        close(s, c);
    }
    let Some(page) = s.boxes.pop() else { return };
    let end = page.at.max(page.high);
    if let Some(m) = s.draw_menu.take() {
        area(s, c, Rect { x: m.r.x, y: m.r.y, w: m.r.w, h: m.r.h }, st(l.text, l.pane));
        for (i, t) in m.items.iter().enumerate() {
            let look = s.style("menu", "", if i == m.at { "chosen" } else { "" });
            let style = Style { bg: look.back.unwrap_or(l.pane), ..ink(&look, &l) };
            let r = Rect { x: m.r.x, y: m.r.y + i as i64, w: m.r.w, h: 1 };
            area(s, c, r, style);
            put(s, c, r.x + 2, r.y, t, r.w - 3, style);
        }
    }
    let bar = s.style("bar", "", "");
    if s.head == 1 {
        let (a, b) = (bar.back.unwrap_or(l.page), bar.back2);
        c.panel((0, 0, c.w, 1), false, 0.0, Some((a, b.unwrap_or(a))), None, 0);
        let t = cut(&s.title, c.w - 34);
        let w = screen::width(&t);
        let x = match bar.align {
            Some(0) => 2,
            _ => (c.w - w) / 2,
        };
        c.text(x, 0, &t, ink(&bar, &l));
        c.text(c.w - 15, 0, "ctrl+q  close", st(l.weak, KEEP));
    }
    foot(s, c, &l);
    if !s.note.is_empty() && c.time() - s.note_at < 3000.0 {
        let t = cut(&s.note, c.w - 10);
        let w = t.width() as i64 + 4;
        let m = s.style("message", "", "");
        let (a, y) = (m.back.unwrap_or(l.accent), c.h - 4 - s.foot);
        c.panel((c.w - w - 2, y, w, 3), true, m.round.unwrap_or(0.0), Some((a, m.back2.unwrap_or(a))), m.border.filter(|b| *b != 0), s.head);
        c.text(c.w - w, y + 1, &t, ink(&m, &l));
    }
    // The page moves with the wheel, with the keys, and to the part that got the focus.
    let view = c.h - s.foot;
    let most = if s.full { 0 } else { (end + 1 - view).max(0) };
    if s.menu.is_none() {
        s.away |= s.wheel < 0 || s.keys.iter().any(|k| k == "pageup");
        s.scroll += s.wheel * 3;
        for (k, by) in [("pagedown", view - 3), ("pageup", 3 - view)] {
            if s.take(&[k]) {
                s.scroll += by;
            }
        }
    }
    if s.follow
        && let Some((_, r)) = s.order.iter().find(|x| x.0 == s.focus)
    {
        s.scroll = s.scroll.min(r.y - 1 - s.head).max(r.y + r.h.min(view - 3) + 1 - view);
    }
    s.follow = false;
    // A talk stays at its end, until somebody goes up to read.
    if s.prompt.is_some() && !s.away {
        s.scroll = most;
    }
    s.scroll = s.scroll.clamp(0, most);
    s.away &= s.scroll < most;
    if most > 0 {
        let bar = s.style("scroll", "", "");
        let high = view - s.head;
        let size = (high * high / (end + 1)).max(1);
        let top = s.head + s.scroll * (high - size) / most;
        for y in 0..size {
            c.put(c.w - 1, top + y, '▐', ink(&bar, &l));
        }
    }
    let scroll = std::mem::take(&mut s.scroll);
    let head = std::mem::take(&mut s.head);
    for f in std::mem::take(&mut s.late).into_iter().chain(std::mem::take(&mut s.over)) {
        f(s, c, &l);
    }
    (s.scroll, s.head) = (scroll, head);
    s.before = std::mem::take(&mut s.order);
    if s.framed != (l.page, l.text) {
        s.framed = (l.page, l.text);
        crate::window::frame(l.page, l.text);
    }
    let border = std::mem::take(&mut s.border);
    if border != s.border_old {
        s.border_old = border;
        crate::window::border_pointer(border);
    }
    s.rows = std::mem::take(&mut s.rows_now);
    s.tall = std::mem::take(&mut s.tall_now);
    s.cards = std::mem::take(&mut s.cards_now);
}

fn close(s: &mut State, c: &mut Screen) {
    let b = s.boxes.pop().unwrap();
    if b.kind == Kind::Split {
        s.split.pop();
        return;
    }
    if b.kind == Kind::Pane {
        let l = s.look();
        return pane_end(s, c, &l, b.at.max(b.high) + b.pad.1);
    }
    if b.kind == Kind::Row {
        s.tall_now[b.n] = b.least > 0;
    }
    let end = match b.kind {
        Kind::Row => b.y + b.high,
        Kind::Card => {
            let high = (b.at.max(b.high) + b.pad.1 - b.top).max(b.least);
            s.cards_now[b.seq] = high;
            if b.floating {
                s.float_now = Some(Rect { x: b.x - b.pad.0, y: b.top - s.scroll, w: b.w + 2 * b.pad.0, h: high });
                s.click = None;
                s.mouse.1 = -1000;
                return;
            }
            // One free line between two of them.
            b.top + high + b.gap.1 + 1
        }
        _ => b.at,
    };
    let p = s.boxes.last_mut().unwrap();
    match (p.kind, b.kind) {
        // A column on the left does not push the rest down.
        (_, Kind::Side) => p.high = p.high.max(end),
        (Kind::Row, _) => p.high = p.high.max(end - p.y),
        _ => p.at = p.at.max(end),
    }
}

pub fn open(title: &str) {
    let mut g = STATE.lock().unwrap();
    *g = Some(State { title: title.into(), ..Default::default() });
    drop(g);
    screen::begin(title);
    ON.store(true, Relaxed);
}
pub fn end_all() {
    ON.store(false, Relaxed);
    *STATE.lock().unwrap() = None;
    screen::restore();
}
/// The same in a window of our own.
pub fn open_window(title: crate::P, w: f64, h: f64) {
    *STATE.lock().unwrap() = Some(State { title: unsafe { crate::st(title) }.into(), ..Default::default() });
    screen::begin_window(title, w, h);
    ON.store(true, Relaxed);
}
/// Shows the frame and starts the next one; false after ctrl+q.
pub fn show() -> bool {
    let mut g = STATE.lock().unwrap();
    let Some(s) = g.as_mut() else { return false };
    let go = screen::with(|c| {
        if !s.boxes.is_empty() {
            finish(s, c);
        }
        use crate::window::{LEAVE, STAY};
        use std::sync::atomic::Ordering::Relaxed;
        let asks = std::mem::take(&mut s.asks);
        STAY.store(asks, Relaxed);
        c.show();
        if asks && (LEAVE.swap(false, Relaxed) || c.keys.iter().any(|k| k == "ctrl+q")) {
            c.keys.retain(|k| k != "ctrl+q");
            s.leaving = true;
        }
        if c.closed {
            return Some(false);
        }
        let writes = s.focus.starts_with("e:") || s.focus.starts_with("v:");
        if !writes && c.keys.iter().any(|k| k == "ctrl+c") {
            return None;
        }
        if c.keys.iter().any(|k| k == "ctrl+q") {
            return Some(false);
        }
        begin(s, c);
        Some(true)
    });
    drop(g);
    match go {
        Some(true) => true,
        Some(false) => {
            end_all();
            false
        }
        None => {
            screen::restore();
            std::process::exit(130)
        }
    }
}

pub fn theme(light: bool) {
    with(|s, _, _| {
        s.light = light;        crate::style::LIGHT_NOW.store(light, std::sync::atomic::Ordering::Relaxed);
        s.look = None;
    });
}
pub fn restyle() {
    if let Some(s) = STATE.lock().unwrap().as_mut() {
        s.look = None;
    }
}
pub fn accent(name: &str) {
    if let Some(v) = crate::draw::rgb_of(name).map(|c| c | 0x100_0000) {
        with(|s, _, _| {
            s.accent = Some(v);
            s.look = None;
        });
    }
}
pub fn title(t: &str) {
    with(|s, c, l| {
        let r = s.room(2, None);
        let x = s.style("title", t, "");
        put(s, c, aligned(&x, r, t), r.y, t, r.w, ink(&x, &l));
    });
}
fn aligned(x: &style::Style, r: Rect, t: &str) -> i64 {
    let free = (r.w - screen::width(t)).max(0);
    r.x + match x.align { Some(1) => free / 2, Some(2) => free, _ => 0 }
}
fn wrap(t: &str, w: i64) -> Vec<String> {
    let mut out = vec![];
    for line in t.split('\n') {
        let mut now = String::new();
        for word in line.split(' ') {
            let need = now.width() + word.width() + !now.is_empty() as usize;
            if !now.is_empty() && need as i64 > w {
                out.push(std::mem::take(&mut now));
            }
            if !now.is_empty() {
                now.push(' ');
            }
            now += word;
        }
        out.push(now);
    }
    out
}
pub fn text(t: &str) {
    with(|s, c, l| {
        let b = s.boxes.last().unwrap();
        let w = if b.kind == Kind::Row { b.column().1 } else { b.w };
        let v = wrap(t, w);
        let r = s.room(v.len() as i64, None);
        let x = s.style("text", t, "");
        for (i, line) in v.iter().enumerate() {
            put(s, c, aligned(&x, r, line), r.y + i as i64, line, r.w, ink(&x, &l));
        }
    });
}
pub fn space(h: f64) {
    with(|s, _, _| {
        let b = s.boxes.last_mut().unwrap();
        if b.kind != Kind::Row {
            b.at += (h / 20.0).ceil().clamp(0.0, 200.0) as i64;
        } else {
            // In a row it pushes what follows to the right.
            b.wide_now(&mut s.rows_now, if h > 0.0 { Some(cells(h, 10.0)) } else { None });
        }
    });
}
pub fn line() {
    with(|s, c, l| {
        let r = s.room(1, None);
        put(s, c, r.x, r.y, &"─".repeat(r.w.max(0) as usize), r.w, ink(&s.style("line", "", ""), &l));
    });
}
pub fn button(t: &str) -> bool {
    with(|s, c, l| {
        let plain = s.style("button", t, "");
        let w = plain.wide.map_or(screen::width(t) + 4, |w| cells(w, 10.0));
        let r = s.room(3, Some(w));
        let f = s.part(format!("b:{t}"), r);
        let hit = s.clicked(r) || f && s.take(&["enter", " "]);
        let x = if f { s.style("button", t, "focus") } else if s.over(r) { s.style("button", t, "over") } else { plain };
        if let (Some(b), Some(0)) = (x.border.filter(|b| *b != 0), x.align) {
            // `left border COLOR`: a line only on the left, as for a chosen page.
            let edge = s.kept.last().filter(|_| s.boxes.last().unwrap().kind == Kind::Pane).map_or(r, |k| Rect { x: k.r.x, w: k.r.w, ..r });
            area(s, c, edge, st(l.text, x.back.unwrap_or(KEEP)));
            (0..r.h).for_each(|y| put(s, c, edge.x, r.y + y, "▎", 1, st(b, KEEP)));
        } else {
            panel(s, c, r, &x, x.border.unwrap_or(0) == 0, "", &l);
        }
        put(s, c, r.x + ((r.w - screen::width(t)) / 2).max(0), r.y + 1, t, r.w - 1, ink(&x, &l));
        hit
    })
}
pub fn link(t: &str) -> bool {
    with(|s, c, l| {
        // With a color behind it, it is a small button of one line.
        let small = s.style("link", t, "over").back.is_some();
        let r = s.room(1, Some(screen::width(t) + 2 * small as i64));
        let f = s.part(format!("k:{t}"), r);
        let hit = s.clicked(r) || f && s.take(&["enter", " "]);
        let on = f || s.over(r);
        let look = s.style("link", t, if on { "over" } else { "" });
        let mut style = ink(&look, &l);
        if let Some(b) = look.back {
            area(s, c, r, st(l.text, b));
        }
        if on && !small {
            style.attr |= screen::UNDER | screen::BOLD;
        }
        put(s, c, r.x + small as i64, r.y, t, r.w - small as i64, style);
        hit
    })
}

/// Changes `t` as the keys say. Returns the place of the cursor.
fn edit(s: &mut State, id: &str, t: &mut Vec<char>, many: bool) -> usize {
    let mut at = s.cursors.get(id).copied().unwrap_or(t.len()).min(t.len());
    let mut rest = vec![];
    for k in std::mem::take(&mut s.keys) {
        let start = |at: usize, t: &[char]| t[..at].iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1);
        let stop = |at: usize, t: &[char]| t[at..].iter().position(|c| *c == '\n').map_or(t.len(), |i| at + i);
        match k.as_str() {
            "left" => at = at.saturating_sub(1),
            "right" => at = (at + 1).min(t.len()),
            "home" => at = start(at, t),
            "end" => at = stop(at, t),
            "up" if many => {
                let a = start(at, t);
                at = if a == 0 { 0 } else { (start(a - 1, t) + at - a).min(a - 1) };
            }
            "down" if many => {
                let (a, b) = (start(at, t), stop(at, t));
                at = if b == t.len() { b } else { (b + 1 + at - a).min(stop(b + 1, t)) };
            }
            "enter" if many => {
                t.insert(at, '\n');
                at += 1;
            }
            "backspace" if at > 0 => {
                at -= 1;
                t.remove(at);
            }
            "delete" if at < t.len() => drop(t.remove(at)),
            "ctrl+backspace" | "ctrl+w" => {
                let mut i = at;
                while i > 0 && t[i - 1] == ' ' {
                    i -= 1;
                }
                while i > 0 && t[i - 1] != ' ' && t[i - 1] != '\n' {
                    i -= 1;
                }
                t.drain(i..at);
                at = i;
            }
            "ctrl+u" => {
                t.drain(..at);
                at = 0;
            }
            _ if k.chars().count() == 1 => {
                t.insert(at, k.chars().next().unwrap());
                at += 1;
            }
            _ => rest.push(k),
        }
    }
    s.keys = rest;
    s.cursors.insert(id.into(), at);
    at
}

/// A line of text with the cursor as an inverted letter; scrolls to keep it visible.
fn typed(s: &State, c: &mut Screen, (x, y, w): (i64, i64, i64), t: &[char], at: Option<usize>, l: &Look) {
    let cell = |c: &char| c.width().unwrap_or(0) as i64;
    let mut from = 0;
    if let Some(at) = at {
        while from < at && t[from..at].iter().map(cell).sum::<i64>() >= w {
            from += 1;
        }
    }
    let mut cx = x;
    for (i, ch) in t.iter().enumerate().skip(from) {
        if cx + cell(ch) > x + w {
            break;
        }
        let style = if at == Some(i) { st(l.page, l.text) } else { st(l.text, l.back) };
        put(s, c, cx, y, &ch.to_string(), 2, style);
        cx += cell(ch);
    }
    if at == Some(t.len()) && cx < x + w {
        put(s, c, cx, y, " ", 1, st(l.page, l.text));
    }
}
pub fn input(label: &str, old: &str) -> String {
    with(|s, c, l| {
        let r = s.room(3, None);
        let id = format!("i:{label}");
        if s.click.is_some_and(|p| r.has(Some(p))) {
            let x = (s.click.unwrap().0 - r.x - 2).max(0) as usize;
            s.cursors.insert(id.clone(), x);
        }
        let f = s.part(id.clone(), r);
        let mut t: Vec<char> = old.chars().collect();
        let at = f.then(|| edit(s, &id, &mut t, false));
        let x = s.style("input", label, if f { "focus" } else { "" });
        panel(s, c, r, &x, false, label, &l);
        typed(s, c, (r.x + 2, r.y + 1, r.w - 4), &t, at, &l);
        t.into_iter().collect()
    })
}
pub fn area_(label: &str, old: &str, lines: i64) -> String {
    with(|s, c, l| {
        let lines = lines.clamp(1, 200);
        let r = s.room(lines + 2, None);
        let id = format!("a:{label}");
        let f = s.part(id.clone(), r);
        let mut t: Vec<char> = old.chars().collect();
        let at = f.then(|| edit(s, &id, &mut t, true));
        let x = s.style("input", label, if f { "focus" } else { "" });
        panel(s, c, r, &x, false, label, &l);
        let rows: Vec<&[char]> = t.split(|c| *c == '\n').collect();
        let (mut row, mut col) = (0, at.unwrap_or(0));
        while row + 1 < rows.len() && col > rows[row].len() {
            col -= rows[row].len() + 1;
            row += 1;
        }
        let top = s.tops.entry(id).or_insert(0);
        if at.is_some() {
            *top = (*top).min(row as i64).max(row as i64 + 1 - lines);
        }
        let top = (*top).max(0) as usize;
        for (i, v) in rows.iter().enumerate().skip(top).take(lines as usize) {
            typed(s, c, (r.x + 2, r.y + 1 + (i - top) as i64, r.w - 4), v, (at.is_some() && i == row).then_some(col), &l);
        }
        t.into_iter().collect()
    })
}
pub fn check(label: &str, on: bool, round: bool) -> bool {
    with(|s, c, l| {
        let r = s.room(1, Some(label.width() as i64 + if round { 7 } else { 6 }));
        let f = s.part(format!("c:{label}"), r);
        let on = on ^ (s.clicked(r) || f && s.take(&["enter", " "]));
        let live = f || s.over(r);
        let look = s.style("check", label, if f { "focus" } else if live { "over" } else { "" });
        let (yes, no) = (look.color.unwrap_or(l.accent), look.back.unwrap_or(l.edge));
        let x = if round {
            put(s, c, r.x, r.y, if on { "━━●" } else { "●━━" }, 3, st(if on { yes } else { no }, KEEP));
            r.x + 5
        } else {
            put(s, c, r.x, r.y, if on { " ✓ " } else { "   " }, 3, if on { bold(style::readable(yes), yes) } else { st(l.text, no) });
            r.x + 4
        };
        put(s, c, x, r.y, label, r.x + r.w - x, if live { bold(yes, KEEP) } else { st(l.text, KEEP) });
        on
    })
}
pub fn slider(label: &str, v: f64, from: f64, to: f64) -> f64 {
    with(|s, c, l| {
        let r = s.room(2, None);
        let id = format!("s:{label}");
        let f = s.part(id, r);
        let (from, to) = if from.is_finite() && to.is_finite() && from < to { (from, to) } else { (0.0, 1.0) };
        let mut v = if v.is_finite() { v.clamp(from, to) } else { from };
        let w = (r.w - 1).max(1);
        if f {
            let step = (to - from) / 50.0;
            v += step * (s.take(&["right"]) as i64 - s.take(&["left"]) as i64) as f64;
            for (k, x) in [("home", from), ("end", to)] {
                if s.take(&[k]) {
                    v = x;
                }
            }
            if s.down && s.mouse.1 >= r.y && s.mouse.1 < r.y + 2 && s.mouse.0 >= r.x - 1 && s.mouse.0 <= r.x + r.w {
                v = from + (to - from) * ((s.mouse.0 - r.x) as f64 / w as f64);
            }
            v = v.clamp(from, to);
        }
        let shown = if to - from > 20.0 { format!("{v:.0}") } else { format!("{v:.2}") };
        let look = s.style("slider", label, if f { "focus" } else if s.over(r) { "over" } else { "" });
        let (yes, no) = (look.color.unwrap_or(l.accent), look.back.unwrap_or(l.edge));
        put(s, c, r.x, r.y, label, r.w - 8, if f { bold(yes, KEEP) } else { st(l.text, KEEP) });
        put(s, c, r.x + r.w - shown.width() as i64, r.y, &shown, 20, st(l.weak, l.back));
        let at = ((v - from) / (to - from) * w as f64).round() as i64;
        put(s, c, r.x, r.y + 1, &"━".repeat(r.w.max(0) as usize), r.w, st(no, KEEP));
        put(s, c, r.x, r.y + 1, &"━".repeat(at.max(0) as usize), at, st(yes, KEEP));
        put(s, c, r.x + at, r.y + 1, "●", 1, bold(yes, KEEP));
        v
    })
}
pub fn choose(label: &str, items: &[String], at: i64) -> i64 {
    with(|s, c, l| {
        let r = s.room(3, None);
        let id = format!("o:{label}");
        let mut at = if items.is_empty() { 0 } else { at.clamp(0, items.len() as i64 - 1) };
        let mut mark = s.menu.as_ref().filter(|m| m.0 == id).map(|m| m.1);
        let list = Rect { x: r.x + 1, y: r.y + 2, w: r.w - 2, h: items.len() as i64 };
        if let Some(m) = &mut mark {
            // While the menu is open it gets all keys and clicks.
            let n = items.len().max(1);
            if list.has(Some(s.mouse)) {
                *m = (s.mouse.1 - list.y) as usize;
            }
            *m = (*m + s.take(&["down"]) as usize + (n - 1) * s.take(&["up"]) as usize) % n;
            let hit = s.click.take();
            if s.take(&["enter", " "]) || list.has(hit) {
                at = *m as i64;
                s.menu = None;
            } else if s.take(&["esc", "tab"]) || hit.is_some() {
                s.menu = None;
            } else {
                s.menu = Some((id.clone(), *m));
                s.draw_menu = Some(Menu { r: list, items: items.to_vec(), at: *m });
            }
        }
        let f = s.part(id.clone(), r);
        if mark.is_none() && s.menu.is_none() && !items.is_empty() && (s.clicked(r) || f && s.take(&["enter", " "])) {
            s.menu = Some((id, at as usize));
        }
        let x = s.style("input", label, if f { "focus" } else { "" });
        panel(s, c, r, &x, false, label, &l);
        put(s, c, r.x + 2, r.y + 1, items.get(at as usize).map_or("", |x| x), r.w - 6, st(l.text, l.back));
        put(s, c, r.x + r.w - 3, r.y + 1, "▾", 1, st(l.weak, l.back));
        at
    })
}
pub fn tabs(names: &[String], at: i64) -> i64 {
    with(|s, c, l| {
        // In a row with other parts it is as low as they are, without a line across.
        let row = s.boxes.last().unwrap();
        let (low, was) = (row.kind == Kind::Row, row.least);
        let r = s.room(if low { 2 } else { 3 }, None);
        if low {
            s.boxes.last_mut().unwrap().least = was;
        }
        let f = s.part(format!("n:{}", names.join("|")), r);
        let n = names.len().max(1) as i64;
        let mut at = at.clamp(0, n - 1);
        if f {
            at = (at + s.take(&["right"]) as i64 + (n - 1) * s.take(&["left"]) as i64) % n;
        }
        if !low {
            put(s, c, r.x, r.y + 1, &"─".repeat(r.w.max(0) as usize), r.w, ink(&s.style("line", "", ""), &l));
        }
        let mut x = r.x;
        let mut under = None;
        for (i, name) in names.iter().enumerate() {
            let w = name.width() as i64 + 4;
            if s.clicked(Rect { x, y: r.y, w, h: 2 }) {
                at = i as i64;
            }
            under = if i as i64 == at { Some((x, w)) } else { under };
            x += w;
        }
        x = r.x;
        for (i, name) in names.iter().enumerate() {
            let over = s.over(Rect { x, y: r.y, w: name.width() as i64 + 4, h: 2 });
            let look = s.style("tabs", name, if i as i64 == at { if f { "focus" } else { "chosen" } } else if over { "over" } else { "" });
            let style = ink(&look, &l);
            put(s, c, x + 2, r.y, name, r.x + r.w - x - 2, style);
            x += name.width() as i64 + 4;
        }
        if let Some((x, w)) = under {
            put(s, c, x, r.y + 1, &"━".repeat(w as usize), r.x + r.w - x, st(l.accent, l.back));
        }
        at
    })
}

/// What a list was told in this frame: a click on a line or enter.
static HIT: AtomicBool = AtomicBool::new(false);
pub fn mark() {
    HIT.store(true, Relaxed);
}
pub fn hit() -> bool {
    HIT.swap(false, Relaxed)
}
fn lines_of(h: f64) -> i64 {
    if h.is_finite() { (h / 20.0).round().clamp(2.0, 500.0) as i64 } else { 10 }
}
fn rows(s: &mut State, c: &mut Screen, l: &Look, id: String, r: Rect, n: i64, at: i64, draw: &dyn Fn(&State, &mut Screen, usize, i64, i64, Style)) -> i64 {
    let f = s.focus == id;
    let id_name = &id[2..].to_string();
    let mut at = if n == 0 { 0 } else { at.clamp(-1, n - 1) };
    let body = Rect { x: r.x + 1, w: r.w - 2, ..r };
    let mut top = s.tops.get(&id).copied().unwrap_or(0);
    let old = at;
    if f && n > 0 {
        at += s.take(&["down"]) as i64 - s.take(&["up"]) as i64;
        at += r.h * (s.take(&["pagedown"]) as i64 - s.take(&["pageup"]) as i64);
        at = if s.take(&["home"]) { 0 } else if s.take(&["end"]) { n - 1 } else { at };
        at = at.clamp(if old < 0 { -1 } else { 0 }, n - 1);
        if s.take(&["enter", " "]) {
            HIT.store(true, Relaxed);
        }
    }
    if s.over(body) && n > r.h {
        top += s.wheel * 3;
        s.wheel = 0;
    }
    top = top.clamp(0, (n - r.h).max(0));
    if at != old || !s.tops.contains_key(&id) {
        top = top.min(at.max(0)).max(at + 1 - r.h);
    }
    if body.has(s.click) && s.menu.is_none() {
        let i = s.click.take().unwrap().1 - r.y + top;
        if i < n {
            at = i;
            HIT.store(true, Relaxed);
        }
    }
    // The right button chooses a line for its menu, without opening it.
    if c.right && s.pop.is_none() && body.has(Some(s.mouse)) && s.mouse.1 - r.y + top < n {
        at = s.mouse.1 - r.y + top;
    }
    s.tops.insert(id, top);
    for y in 0..r.h.min(n - top) {
        let i = top + y;
        let line = Rect { x: r.x + 1, y: r.y + y, w: r.w - 2, h: 1 };
        let state = if i == at { if f { "focus" } else { "chosen" } } else if s.over(line) { "over" } else { "" };
        let x = s.style("list", id_name, state);
        let style = ink(&x, l);
        if !state.is_empty() && let Some(b) = x.back {
            // In a panel without a frame the color goes from edge to edge.
            let full = s.kept.last().is_some_and(|k| k.r.x == r.x && k.r.w == r.w);
            area(s, c, if full { Rect { x: r.x, w: r.w, ..line } } else { line }, st(l.text, b));
        }
        draw(s, c, i as usize, line.x + 1, line.y, style);
    }
    if n > r.h {
        let size = (r.h * r.h / n).max(1);
        let from = top * (r.h - size) / (n - r.h);
        for y in 0..size {
            put(s, c, r.x + r.w - 1, r.y + from + y, "┃", 1, ink(&s.style("scroll", id_name, ""), l));
        }
    }
    at
}
pub fn list(name: &str, items: &[String], at: i64, h: f64) -> i64 {
    with(|s, c, l| {
        let bare = h <= 0.0 && s.boxes.last().unwrap().kind == Kind::Pane;
        let edge = !bare as i64;
        let h = s.lines(c, h, 2 * edge);
        let r = if bare { s.rest(c, 0.0) } else { s.room(h + 2, None) };
        let id = format!("l:{name}");
        let click = s.click;
        s.part(id.clone(), r);
        s.click = click;
        let look = s.style("list", name, "");
        if !bare {
            panel(s, c, r, &look, false, "", &l);
        }
        rows(s, c, &l, id, Rect { y: r.y + edge, h, ..r }, items.len() as i64, at, &|s, c, i, x, y, style| {
            // After a tab: a few letters on the right.
            let (a, b) = items[i].split_once('\t').unwrap_or((&items[i], ""));
            // Fine lines show what belongs to a branch of a tree.
            let lead = a.len() - a.trim_start_matches(' ').len();
            let branch = a[lead..].starts_with(['▸', '▾']);
            let deep = if branch { lead / 2 } else { lead.saturating_sub(2) / 2 } as i64;
            (0..deep).for_each(|k| put(s, c, x + 2 * k, y, "│", 1, Style { bg: KEEP, ..ink(&s.style("split", "", ""), &l) }));
            put(s, c, x + lead as i64, y, &a[lead..], r.w - 4 - lead as i64 - if b.is_empty() { 0 } else { screen::width(b) + 1 }, style);
            put(s, c, r.x + r.w - 2 - screen::width(b), y, b, screen::width(b), st(l.weak, KEEP));
        })
    })
}
pub fn table(name: &str, head: &[String], data: &[Vec<String>], at: i64, h: f64) -> i64 {
    with(|s, c, l| {
        let h = s.lines(c, h, 3);
        let r = s.room(h + 3, None);
        let id = format!("l:{name}");
        s.part(id.clone(), r);
        let cell = |i: usize, k: usize| data[i].get(k).map_or("", |x| x);
        let room = r.w - 4;
        let mut w: Vec<i64> = (0..head.len()).map(|k| (0..data.len().min(500)).map(|i| cell(i, k).width()).max().unwrap_or(0).max(head[k].width()) as i64 + 2).collect();
        // Too wide columns give way first, spare room goes to the widest one.
        while w.iter().sum::<i64>() > room.max(head.len() as i64 * 4) {
            let m = w.iter_mut().max().unwrap();
            *m -= 1;
        }
        let spare = room - w.iter().sum::<i64>();
        if let Some(m) = w.iter_mut().rev().max_by_key(|x| **x) {
            *m += spare.max(0);
        }
        // Numbers stand on the right.
        let right: Vec<bool> = (0..head.len()).map(|k| !data.is_empty() && data.iter().take(500).all(|r| r.get(k).is_none_or(|x| x.is_empty() || x.trim_end_matches('%').parse::<f64>().is_ok()))).collect();
        let look = s.style("list", name, "");
        panel(s, c, r, &look, false, "", &l);
        let line = |s: &State, c: &mut Screen, get: &dyn Fn(usize) -> String, x: i64, y: i64, style: Style| {
            let mut cx = x;
            for k in 0..w.len() {
                let t = cut(&get(k), w[k] - 1);
                let push = if right[k] { w[k] - 2 - t.width() as i64 } else { 0 };
                put(s, c, cx + push.max(0), y, &t, r.x + r.w - 2 - cx, style);
                cx += w[k];
            }
        };
        line(s, c, &|k| head[k].clone(), r.x + 2, r.y + 1, ink(&s.style("head", name, ""), &l));
        rows(s, c, &l, id, Rect { y: r.y + 2, h, ..r }, data.len() as i64, at, &|s, c, i, x, y, style| line(s, c, &|k| cell(i, k).to_string(), x, y, style))
    })
}
pub fn progress(part: f64) {
    with(|s, c, l| {
        let r = s.room(1, None);
        let look = s.style("progress", "", "");
        let (yes, no) = (look.color.unwrap_or(l.accent), look.back.unwrap_or(l.edge));
        let n = (part * r.w.max(0) as f64 * 2.0).round() as i64;
        put(s, c, r.x, r.y, &"━".repeat(r.w.max(0) as usize), r.w, st(no, KEEP));
        put(s, c, r.x, r.y, &"━".repeat((n / 2) as usize), r.w, st(yes, KEEP));
        if n % 2 == 1 {
            put(s, c, r.x + n / 2, r.y, "╸", 1, st(yes, KEEP));
        }
    });
}
/// A line of dots, two across and four down in each cell.
pub fn chart(values: &[f64], h: f64) {
    with(|s, c, l| {
        let h = lines_of(h);
        let r = s.room(h, None);
        let v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
        let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |a, x| (a.0.min(*x), a.1.max(*x)));
        if v.is_empty() {
            return;
        }
        let num = |x: f64| if hi - lo > 20.0 || hi.abs() >= 1000.0 { format!("{x:.0}") } else { format!("{x:.1}") };
        let side = num(hi).width().max(num(lo).width()) as i64 + 1;
        let (w, span) = ((r.w - side).max(1), if hi > lo { hi - lo } else { 1.0 });
        put(s, c, r.x, r.y, &num(hi), side, st(l.weak, l.back));
        put(s, c, r.x, r.y + h - 1, &num(lo), side, st(l.weak, l.back));
        let look = ink(&s.style("chart", "", ""), &l);
        let mut dots = HashSet::new();
        let mut last = None;
        for x in 0..w * 2 {
            let p = x as f64 / (w * 2 - 1).max(1) as f64 * (v.len() - 1) as f64;
            let (a, b) = (v[p as usize], v[(p as usize + 1).min(v.len() - 1)]);
            let y = ((hi - a - (b - a) * p.fract()) / span * (h * 4 - 1) as f64).round() as i64;
            let from = last.unwrap_or(y);
            (from.min(y)..=from.max(y)).for_each(|y| _ = dots.insert((x, y)));
            last = Some(y);
        }
        for y in 0..h {
            for x in 0..w {
                let bits = [(0, 0, 1), (0, 1, 2), (0, 2, 4), (1, 0, 8), (1, 1, 16), (1, 2, 32), (0, 3, 64), (1, 3, 128)];
                let n: u32 = bits.iter().filter(|b| dots.contains(&(x * 2 + b.0, y * 4 + b.1))).map(|b| b.2).sum();
                if n > 0 {
                    put(s, c, r.x + side + x, r.y + y, &char::from_u32(0x2800 + n).unwrap().to_string(), 1, look);
                }
            }
        }
    });
}
pub fn message(t: &str) {
    with(|s, c, _| (s.note, s.note_at) = (t.into(), c.time()));
}
pub fn row() {
    with(|s, _, _| {
        let n = s.rows_now.len();
        s.rows_now.push(vec![]);
        s.tall_now.push(false);
        let wide = s.rows.get(n).cloned().unwrap_or_else(|| vec![None, None]);
        let r = s.room_for_box(None);
        s.boxes.push(Box_ { kind: Kind::Row, x: r.x, y: r.y, w: r.w, at: r.y, n, wide, col: 0, high: 0, top: r.y, seq: 0, pad: (0, 0), least: 0, gap: (0, 0), floating: false });
    });
}
impl State {
    /// Where a box starts; its height is known only at its end.
    fn room_for_box(&mut self, wide: Option<i64>) -> Rect {
        let b = self.boxes.last_mut().unwrap();
        if b.kind == Kind::Row {
            let (x, w) = b.column();
            b.wide_now(&mut self.rows_now, wide);
            b.least = 1;
            Rect { x, y: b.y, w, h: 0 }
        } else {
            Rect { x: b.x, y: b.at, w: b.w, h: 0 }
        }
    }
}
/// A box with a style; `card` is one with the ready look.
pub fn card(own: Option<style::Style>) {
    with(|s, c, l| {
        let x = own.unwrap_or_else(|| s.style("card", "", ""));
        let floating = x.floating == Some(true);
        let gap = x.gap.unwrap_or(0.0);
        let gap = if floating { (0, 0) } else { (cells(gap, 10.0), cells(gap, 20.0)) };
        let seq = s.cards_now.len();
        s.cards_now.push(0);
        let high = s.cards.get(seq).copied().unwrap_or(0);
        let wide = x.wide.map(|w| cells(w, 10.0));
        let r = if floating {
            let w = wide.unwrap_or(50).min(c.w - 4).max(1);
            let x = match x.align { Some(0) => 2, Some(2) => c.w - w - 2, _ => (c.w - w) / 2 };
            let y = s.head + ((c.h - s.head - s.foot - high) / 2).max(0);
            (s.click, s.mouse) = (s.held.0.take(), s.held.1);
            Rect { x, y: y + s.scroll, w, h: 0 }
        } else {
            let mut r = s.room_for_box(wide.map(|w| w + 2 * gap.0));
            r = Rect { x: r.x + gap.0, y: r.y + gap.1, w: (r.w - 2 * gap.0).max(1), h: r.h };
            if let Some(w) = wide {
                let free = (r.w - w).max(0);
                r.w = w.min(r.w);
                r.x += match x.align { Some(1) => free / 2, Some(2) => free, _ => 0 };
            }
            r
        };
        let border = x.border.unwrap_or(0) != 0;
        let pad = x.pad.unwrap_or(0.0);
        let pad = (cells(pad, 10.0).max(border as i64 * 2), cells(pad, 20.0).max(border as i64));
        if high > 0 {
            panel(s, c, Rect { h: high, ..r }, &x, false, "", &l);
        }
        let least = cells(x.high.unwrap_or(0.0), 20.0);
        s.boxes.push(Box_ { kind: Kind::Card, x: r.x + pad.0, y: r.y + pad.1, w: (r.w - 2 * pad.0).max(1), at: r.y + pad.1, n: 0, wide: vec![], col: 0, high: 0, top: r.y, seq, pad, least, gap, floating });
    });
}
pub fn side(w: f64) {
    with(|s, _, _| {
        let b = s.boxes.last_mut().unwrap();
        let w = if w.is_finite() { (w / 9.0).round().clamp(8.0, 200.0) as i64 } else { 20 }.min(b.w / 2);
        let one = Box_ { kind: Kind::Side, x: b.x, y: b.at, w, at: b.at, n: 0, wide: vec![], col: 0, high: 0, top: b.at, seq: 0, pad: (0, 0), least: 0, gap: (0, 0), floating: false };
        b.x += w + 2;
        b.w -= w + 2;
        s.boxes.push(one);
    });
}
pub fn end() {
    with(|s, c, _| {
        if s.boxes.len() > 1 {
            close(s, c);
        }
    });
}

/// Lines of a text with marks.
fn draw_marks(s: &State, c: &mut Screen, l: &Look, (x, y, w): (i64, i64, i64), v: &[marks::Line], base: Style) {
    let code = s.style("code", "", "");
    let (plus, minus) = (s.style("plus", "", "").color, s.style("minus", "", "").color);
    for (i, line) in v.iter().enumerate() {
        let y = y + i as i64;
        // Lines that nobody sees cost nothing.
        if y - s.scroll < s.head || y - s.scroll >= c.h {
            continue;
        }
        if line.block && let Some(b) = code.back {
            area(s, c, Rect { x, y, w, h: 1 }, st(l.text, b));
        }
        let mut at = x + line.inward + line.block as i64;
        for (t, f) in &line.parts {
            let mut k = base;
            if f & (marks::BOLD | marks::HEAD) != 0 {
                k.attr |= screen::BOLD;
            }
            if f & marks::HEAD != 0 {
                k.fg = l.accent;
            }
            if f & marks::WEAK != 0 {
                k.fg = l.weak;
            }
            if f & marks::CODE != 0 {
                k.fg = code.color.unwrap_or(k.fg);
                k.bg = code.back.unwrap_or(KEEP);
            }
            if f & marks::PLUS != 0 {
                k.fg = plus.unwrap_or(k.fg);
            }
            if f & marks::MINUS != 0 {
                k.fg = minus.unwrap_or(k.fg);
            }
            put(s, c, at, y, t, x + w - at, k);
            at += screen::width(t);
        }
    }
}
fn marked(t: &str, w: i64) -> std::rc::Rc<Vec<marks::Line>> {
    marks::lines(t, w.max(4) as f64, 0, &mut |t, _| screen::width(t) as f64)
}
impl State {
    /// How wide the next part will be.
    fn next_wide(&self) -> i64 {
        let b = self.boxes.last().unwrap();
        if b.kind == Kind::Row { b.column().1 } else { b.w }
    }
}
pub fn markdown(t: &str) {
    with(|s, c, l| {
        let v = marked(t, s.next_wide() - 1);
        let r = s.room(v.len() as i64 + 1, None);
        let k = ink(&s.style("text", "", ""), &l);
        draw_marks(s, c, &l, (r.x, r.y, r.w), &v, k);
    });
}
pub fn bubble(who: &str, t: &str) {
    with(|s, c, l| {
        let x = s.style("bubble", who, "");
        let all = s.next_wide();
        let w = x.wide.map_or(all, |w| cells(w, 10.0).min(all));
        let pad = (cells(x.pad.unwrap_or(0.0), 10.0).max(2), cells(x.pad.unwrap_or(0.0), 20.0).max((x.border.unwrap_or(0) != 0) as i64));
        let v = marked(t, w - 2 * pad.0);
        let head = if who.is_empty() { 0 } else { 2 };
        let mut r = s.room(v.len() as i64 + head + 2 * pad.1 + 1, None);
        r.h -= 1;
        let free = (r.w - w).max(0);
        r.x += match x.align { Some(1) => free / 2, Some(2) => free, _ => 0 };
        r.w = w;
        panel(s, c, r, &x, false, "", &l);
        put(s, c, r.x + pad.0, r.y + pad.1, who, r.w - 2 * pad.0, ink(&s.style("name", who, ""), &l));
        draw_marks(s, c, &l, (r.x + pad.0, r.y + pad.1 + head, r.w - 2 * pad.0), &v, ink(&x, &l));
    });
}
/// One line for work that goes on or is done; a click shows the lines under it. Gives whether it is open.
pub fn steps(name: &str, title: &str, lines: &[String], running: bool) -> bool {
    with(|s, c, l| {
        let id = format!("x:{name}");
        let open = s.open.contains(name) && !lines.is_empty();
        let r = s.room(if open { lines.len() as i64 } else { 0 } + 2, None);
        let head = Rect { h: 1, ..r };
        let f = s.part(id, head);
        let over = s.over(head);
        if s.clicked(head) || f && s.take(&["enter", " "]) {
            if !s.open.remove(name) {
                s.open.insert(name.into());
            }
        }
        let (mark, color) = if running {
            (screen::spin(c.time()), l.accent)
        } else if lines.is_empty() {
            ('•', l.weak)
        } else if open {
            ('▾', l.weak)
        } else {
            ('▸', l.weak)
        };
        put(s, c, r.x, r.y, &mark.to_string(), 1, bold(color, KEEP));
        let base = ink(&s.style("steps", name, if over || f { "over" } else { "" }), &l);
        let (plus, minus) = (s.style("plus", "", "").color, s.style("minus", "", "").color);
        let one = marks::Line { parts: marks::counted(title, 0), ..Default::default() };
        draw_marks(s, c, &l, (r.x + 2, r.y, r.w - 2), &[one], base);
        if open {
            for (i, t) in lines.iter().enumerate() {
                let fg = if t.starts_with("+ ") { plus } else if t.starts_with("- ") { minus } else { None }.unwrap_or(l.weak);
                put(s, c, r.x + 2, r.y + 1 + i as i64, "│", 1, st(l.edge, KEEP));
                put(s, c, r.x + 4, r.y + 1 + i as i64, &t.replace('\t', "    "), r.w - 4, st(fg, KEEP));
            }
        }
        open
    })
}
const PROMPT: &str = "a:the prompt";
/// The field at the bottom, which grows with its text. Enter sends it: `sent` tells.
pub fn prompt(hint: &str, old: &str) -> String {
    with(|s, _, _| {
        if s.foot_click || !s.cursors.contains_key(PROMPT) || s.focus.is_empty() {
            s.focus = PROMPT.into();
            s.cursors.entry(PROMPT.into()).or_insert(usize::MAX);
        }
        let f = s.focus == PROMPT;
        s.order.push((PROMPT.into(), Rect { x: 0, y: s.scroll + 2, w: 1, h: 1 }));
        let mut t: Vec<char> = old.chars().collect();
        let mut at = None;
        s.sent = false;
        if f {
            s.sent = s.take(&["enter"]) && !old.trim().is_empty();
            for k in &mut s.keys {
                if ["shift+enter", "alt+enter", "ctrl+j"].contains(&k.as_str()) {
                    *k = "enter".into();
                }
            }
            at = Some(edit(s, PROMPT, &mut t, true));
            if s.sent {
                s.away = false;
            }
        }
        let new: String = t.iter().collect();
        s.prompt = Some((hint.into(), if s.sent { vec![] } else { t }, at));
        new
    })
}
pub fn sent() -> bool {
    STATE.lock().unwrap().as_mut().is_some_and(|s| std::mem::take(&mut s.sent))
}
pub fn status(left: &str, right: &str) {
    with(|s, _, _| s.status = Some((left.into(), right.into())));
}
fn foot(s: &mut State, c: &mut Screen, l: &Look) {
    s.foot = 0;
    if s.prompt.is_none() && s.status.is_none() {
        return;
    }
    let x = s.style("status", "", "");
    let scroll = std::mem::take(&mut s.scroll);
    let (left, right) = s.status.clone().unwrap_or_default();
    let last = !right.is_empty() || s.prompt.is_none();
    let one = |t: &str| marks::one(t, &mut |t, _| screen::width(t) as f64);
    let wide = |m: &marks::Line| m.parts.iter().map(|p| screen::width(&p.0)).sum::<i64>();
    if let Some((hint, t, at)) = s.prompt.clone() {
        let k = s.style("prompt", "", if at.is_some() { "focus" } else { "" });
        let w = c.w - 4;
        let room = (w - 5).max(4) as usize;
        // The letters in rows, and the row with the cursor.
        let (mut rows, mut row): (Vec<Vec<char>>, usize) = (vec![vec![]], 0);
        let mut col = 0;
        for i in 0..=t.len() {
            if at == Some(i) {
                (row, col) = (rows.len() - 1, rows.last().unwrap().len());
            }
            match t.get(i) {
                Some('\n') => rows.push(vec![]),
                Some(ch) => {
                    if screen::width(&rows.last().unwrap().iter().collect::<String>()) >= room as i64 {
                        rows.push(vec![]);
                        if at == Some(i) {
                            (row, col) = (rows.len() - 1, 0);
                        }
                    }
                    rows.last_mut().unwrap().push(*ch);
                }
                None => {}
            }
        }
        let shown = rows.len().min((c.h / 3).clamp(1, 10) as usize);
        let from = (row + 1).saturating_sub(shown).min(rows.len() - shown);
        let high = shown as i64 + 2 + if left.is_empty() { 0 } else { 2 };
        let y = c.h - high - last as i64;
        s.foot = c.h - y + 1;
        c.fill(0, y - 1, c.w, c.h, st(l.text, l.page));
        panel(s, c, Rect { x: 2, y, w, h: high }, &k, false, "", l);
        if t.is_empty() {
            put(s, c, 4, y + 1, &hint, w - 4, st(l.weak, KEEP));
        }
        let first: String = hint.chars().take(1).collect();
        for (i, v) in rows.iter().enumerate().skip(from).take(shown) {
            typed(s, c, (4, y + 1 + (i - from) as i64, w - 3), v, (at.is_some() && i == row).then_some(col), l);
        }
        // The cursor stands on the first letter of the hint.
        if t.is_empty() && at.is_some() {
            put(s, c, 4, y + 1, &first, 2, st(l.page, l.text));
        }
        if !left.is_empty() {
            draw_marks(s, c, l, (4, y + high - 2, w - 4), &[one(&left)], ink(&x, l));
        }
    } else {
        s.foot = 1;
        c.panel((0, c.h - 1, c.w, 1), false, 0.0, Some((x.back.unwrap_or(l.page), x.back2.or(x.back).unwrap_or(l.page))), None, 0);
        draw_marks(s, c, l, (2, c.h - 1, c.w - 4), &[one(&left)], ink(&x, l));
    }
    let m = one(&right);
    draw_marks(s, c, l, (c.w - 2 - wide(&m), c.h - 1, wide(&m)), &[m], ink(&x, l));
    s.scroll = scroll;
}
/// A picture from a file. `wide` in points; 0 is as wide as there is room, but not wider than the picture.
pub fn picture(file: &str, wide: f64) -> bool {
    let Some(i) = crate::image::get(file) else { return false };
    with(|s, c, _| {
        let room = s.next_wide();
        let w = if wide > 0.0 { cells(wide, 10.0) } else { cells(i.w as f64, 10.0) }.clamp(1, room.max(1));
        let h = cells(w as f64 * 10.0 * i.h as f64 / i.w as f64, 20.0).clamp(1, 200);
        let r = s.room(h + 1, Some(w));
        let place = (r.x, r.y - s.scroll, w, h);
        if place.1 >= c.h || place.1 + h <= s.head {
            return;
        }
        let key = (file.to_string(), w, std::rc::Rc::as_ptr(&i) as u64);
        if s.pictures.get(&key).is_some_and(|id| c.again(*id, place, s.head)) {
            return;
        }
        let mut d = crate::draw::Draw::new(w as usize * 10, h as usize * 20, 1.0);
        d.image(0.0, 0.0, w as f64 * 10.0, h as f64 * 20.0, &i);
        let id = screen::show_canvas(c, &d, place, s.head, true);
        if id != 0 {
            s.pictures.insert(key, id);
        }
    });
    true
}
