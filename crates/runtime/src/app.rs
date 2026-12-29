//! Ready-made parts for normal desktop apps, drawn with the window and draw
//! modules. State is kept here by the name of each part.

use crate::draw;
use crate::marks;
use crate::style;
use crate::tui;
use crate::window;
use crate::P;
use std::collections::HashMap;
use std::sync::Mutex;

type Col = [f32; 4];

const FONT: f64 = 14.0;
const TITLE: f64 = 20.0;
const GAP: f64 = 8.0;
const MARGIN: f64 = 16.0;
const BTN_H: f64 = 34.0;
const FIELD_H: f64 = 34.0;
const ROW_H: f64 = 26.0;
const LINE_H: f64 = 20.0;

fn hex(c: Col) -> String {
    let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}{:02x}", f(c[0]), f(c[1]), f(c[2]), f(c[3]))
}
fn rgba(c: Col, a: f32) -> Col {
    [c[0], c[1], c[2], a]
}
fn mix(a: Col, b: Col, t: f32) -> Col {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}
fn parse_color(s: &str) -> Option<Col> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).ok()?;
        let f = |x: u32| (x & 255) as f32 / 255.0;
        return match h.len() {
            6 => Some([f(v >> 16), f(v >> 8), f(v), 1.0]),
            8 => Some([f(v >> 24), f(v >> 16), f(v >> 8), f(v)]),
            _ => None,
        };
    }
    let s = if s == "grey" { "gray" } else { s };
    draw::COLORS.iter().find(|c| c.0 == s).map(|c| {
        let f = |x: u32| (x & 255) as f32 / 255.0;
        [f(c.1 >> 16), f(c.1 >> 8), f(c.1), 1.0]
    })
}
struct Pal {
    bg: Col,
    card: Col,
    field: Col,
    text: Col,
    muted: Col,
    border: Col,
    hover: Col,
}
fn pal(light: bool) -> Pal {
    let of = |p, st| style::of(light, p, "", st);
    let (page, input, list) = (of("page", ""), of("input", ""), of("list", "over"));
    let bg = col(page.back.unwrap());
    let back = |s: style::Style| s.back.map_or(bg, col);
    Pal {
        bg,
        card: back(of("card", "")),
        field: back(input),
        text: col(page.color.unwrap()),
        muted: col(of("weak", "").color.unwrap()),
        border: input.border.filter(|b| *b != 0).map_or([0.4, 0.4, 0.4, 1.0], col),
        hover: back(list),
    }
}
fn default_accent() -> Col {
    col(style::of(false, "page", "", "").accent.unwrap())
}

#[derive(Clone)]
enum Cmd {
    Rect { x: f64, y: f64, w: f64, h: f64, r: f64, color: String },
    Text { x: f64, y: f64, size: f64, text: String, style: String },
    Line { x1: f64, y1: f64, x2: f64, y2: f64, w: f64, color: String },
    Picture { x: f64, y: f64, w: f64, h: f64, file: String },
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Vert,
    Row,
    Card,
    Side,
}
struct Ctr {
    kind: Kind,
    x: f64,
    y: f64,
    w: f64,
    cursor: f64,
    max_bottom: f64,
    guess: usize,
    col: usize,
    maxh: f64,
    row_index: usize,
    card_cmd: usize,
    outer_y: f64,
    pad: f64,
    least: f64,
    gap: f64,
    floating: bool,
}

#[derive(Default)]
struct Field {
    cur: usize,
    anchor: usize,
    scroll_x: f64,
    scroll_y: f64,
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
fn inside(p: (f64, f64), r: Rect) -> bool {
    p.0 >= r.x && p.0 <= r.x + r.w && p.1 >= r.y && p.1 <= r.y + r.h
}

struct AppState {
    light: bool,
    accent: Col,
    fields: HashMap<String, Field>,
    scrolls: HashMap<String, f64>,
    open: HashMap<String, bool>,
    focus: Option<String>,
    prev_order: Vec<String>,
    cur_order: Vec<String>,
    row_prev: Vec<usize>,
    row_cur: Vec<usize>,
    row_seq: usize,
    tabs_seq: usize,
    drag: Option<String>,
    msg_text: String,
    msg_at: f64,
    window_open: bool,
    closed: bool,
    pending: Vec<(u8, Cmd)>,
    active: bool,
    keys: Vec<String>,
    click_used: bool,
    wheel_used: bool,
    mouse: (f64, f64),
    clicked: bool,
    pressed: bool,
    wheel: f64,
    containers: Vec<Ctr>,
    fw: f64,
    fh: f64,
    /// The accent that `app.accent` chose.
    accent_own: Option<u32>,
    /// How far the page is moved up.
    scroll: f64,
    /// Somebody went up to read, so the page does not follow its end.
    away: bool,
    /// Height of what stays at the bottom.
    foot: f64,
    foot_click: bool,
    real_mouse: (f64, f64),
    prompt_y: Option<f64>,
    status: Option<(String, String)>,
    sent: bool,
    plain_field: bool,
    /// The floating box of the last frame, and the click and the mouse that belong to it.
    float: Option<Rect>,
    held: (bool, (f64, f64)),
}
impl AppState {
    fn new() -> Self {
        AppState {
            light: false,
            accent: default_accent(),
            fields: HashMap::new(),
            scrolls: HashMap::new(),
            open: HashMap::new(),
            focus: None,
            prev_order: vec![],
            cur_order: vec![],
            row_prev: vec![],
            row_cur: vec![],
            row_seq: 0,
            tabs_seq: 0,
            drag: None,
            msg_text: String::new(),
            msg_at: -1e12,
            window_open: false,
            closed: false,
            pending: vec![],
            active: false,
            keys: vec![],
            click_used: false,
            wheel_used: false,
            mouse: (-10000.0, -10000.0),
            clicked: false,
            pressed: false,
            wheel: 0.0,
            containers: vec![],
            fw: 800.0,
            fh: 600.0,
            accent_own: None,
            scroll: 0.0,
            away: false,
            foot: 0.0,
            foot_click: false,
            real_mouse: (-10000.0, -10000.0),
            prompt_y: None,
            status: None,
            sent: false,
            plain_field: false,
            float: None,
            held: (false, (-10000.0, -10000.0)),
        }
    }
}
static APP: Mutex<Option<AppState>> = Mutex::new(None);

fn with_app<T>(f: impl FnOnce(&mut AppState) -> T) -> T {
    let mut g = APP.lock().unwrap();
    let st = g.get_or_insert_with(AppState::new);
    if !st.active {
        prepare(st);
    }
    f(st)
}

fn text_of(p: P) -> String {
    unsafe { crate::st(p) }.to_string()
}
fn strings_of(p: P) -> Vec<String> {
    let items = unsafe { crate::items(p) };
    items.iter().map(|v| unsafe { crate::st(*v as P) }.to_string()).collect()
}
fn rows_of(p: P) -> Vec<Vec<String>> {
    let items = unsafe { crate::items(p) };
    items.iter().map(|v| strings_of(*v as P)).collect()
}

fn tw(text: &str, size: f64, bold: bool) -> f64 {
    draw::with(|d| d.ui_text_width(text, size, if bold { "bold" } else { "" }))
}

fn push_rect(st: &mut AppState, layer: u8, x: f64, y: f64, w: f64, h: f64, r: f64, c: Col) {
    if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
        st.pending.push((layer, Cmd::Rect { x, y, w, h, r: r.max(0.0), color: hex(c) }));
    }
}
fn push_text(st: &mut AppState, layer: u8, x: f64, y: f64, text: &str, size: f64, c: Col, bold: bool) {
    if text.is_empty() {
        return;
    }
    let style = if bold { format!("bold {}", hex(c)) } else { hex(c) };
    st.pending.push((layer, Cmd::Text { x, y, size, text: text.to_string(), style }));
}
fn push_line(st: &mut AppState, layer: u8, x1: f64, y1: f64, x2: f64, y2: f64, w: f64, c: Col) {
    st.pending.push((layer, Cmd::Line { x1, y1, x2, y2, w, color: hex(c) }));
}

fn prepare(st: &mut AppState) {
    if st.active {
        finish(st);
    }
    if st.window_open && !st.closed {
        let (w, h) = (window::window_width(), window::window_height());
        st.fw = if w.is_finite() && w > 0.0 { w } else { 800.0 };
        st.fh = if h.is_finite() && h > 0.0 { h } else { 600.0 };
        st.clicked = window::window_clicked() != 0;
        st.pressed = window::window_pressed() != 0;
        st.mouse = (window::window_mouse_x(), window::window_mouse_y());
        st.wheel = window::window_wheel();
        let mut keys = vec![];
        loop {
            let k = window::next_key();
            if k.is_empty() {
                break;
            }
            keys.push(k);
        }
        st.keys = keys;
    } else {
        let (w, h) = draw::with(|d| d.size());
        st.fw = if w.is_finite() && w > 0.0 { w } else { 800.0 };
        st.fh = if h.is_finite() && h > 0.0 { h } else { 600.0 };
        st.clicked = false;
        st.pressed = false;
        st.mouse = (-10000.0, -10000.0);
        st.wheel = 0.0;
        st.keys.clear();
    }
    // Tab changes focus before any widget sees the keys of this frame.
    let keys = std::mem::take(&mut st.keys);
    for k in keys {
        if k == "tab" {
            cycle_focus(st, 1);
        } else if k == "shift+tab" {
            cycle_focus(st, -1);
        } else {
            st.keys.push(k);
        }
    }
    st.click_used = false;
    st.wheel_used = false;
    st.real_mouse = st.mouse;
    // What lies under the part at the bottom gets neither clicks nor the mouse.
    let on_foot = st.foot > 0.0 && st.mouse.1 >= st.fh - st.foot;
    st.foot_click = st.clicked && on_foot;
    if on_foot {
        st.clicked = false;
        st.mouse = (-10000.0, -10000.0);
    }
    st.foot = 0.0;
    st.prompt_y = None;
    // What lies under a floating box gets neither clicks nor the mouse.
    st.held = (false, (-10000.0, -10000.0));
    if let Some(f) = st.float
        && (inside(st.real_mouse, f) || st.open.iter().any(|(k, o)| *o && k.starts_with("choose:")))
    {
        st.held = (st.clicked || st.foot_click, st.real_mouse);
        (st.clicked, st.foot_click) = (false, false);
        st.mouse = (-10000.0, -10000.0);
    }
    st.cur_order.clear();
    st.row_cur.clear();
    st.row_seq = 0;
    st.tabs_seq = 0;
    let p = pal(st.light);
    let mut pending = vec![];
    pending.push((0u8, Cmd::Rect { x: 0.0, y: 0.0, w: st.fw, h: st.fh, r: 0.0, color: hex(p.bg) }));
    st.pending = pending;
    st.containers = vec![Ctr {
        kind: Kind::Vert,
        x: MARGIN,
        y: MARGIN - st.scroll,
        w: (st.fw - 2.0 * MARGIN).max(0.0),
        cursor: MARGIN - st.scroll,
        max_bottom: MARGIN - st.scroll,
        guess: 0,
        col: 0,
        maxh: 0.0,
        row_index: 0,
        card_cmd: 0,
        outer_y: MARGIN - st.scroll,
        pad: 0.0,
        least: 0.0, gap: 0.0, floating: false,
    }];
    st.active = true;
}

fn finish(st: &mut AppState) {
    while st.containers.len() > 1 {
        close_top(st);
    }
    draw_status(st);
    let c = &st.containers[0];
    let end = c.max_bottom.max(c.cursor - GAP) + st.scroll + MARGIN;
    let view = st.fh - st.foot;
    let most = (end - view).max(0.0);
    if !st.wheel_used && st.wheel != 0.0 {
        st.scroll -= st.wheel * 60.0;
        st.away |= st.wheel > 0.0;
    }
    for (k, by) in [("pagedown", view - 40.0), ("pageup", 40.0 - view)] {
        if st.keys.iter().any(|x| x == k) {
            st.scroll += by;
            st.away |= by < 0.0;
        }
    }
    // A talk stays at its end, until somebody goes up to read.
    if st.prompt_y.is_some() && !st.away {
        st.scroll = most;
    }
    st.scroll = st.scroll.clamp(0.0, most);
    st.away &= st.scroll < most;
    if most > 0.0 {
        let (h, edge) = ((view * view / end).max(30.0), ink(st, &of(st, "scroll", "", "")));
        let (x, y) = (st.fw - 8.0, st.scroll / most * (view - h));
        push_rect(st, 2, x, y, 5.0, h, 2.5, edge);
    }
    st.prev_order = std::mem::take(&mut st.cur_order);
    st.row_prev = std::mem::take(&mut st.row_cur);
    st.keys.clear();
    st.active = false;
}

fn cycle_focus(st: &mut AppState, dir: isize) {
    if st.prev_order.is_empty() {
        return;
    }
    let n = st.prev_order.len() as isize;
    let at = st.focus.as_ref().and_then(|f| st.prev_order.iter().position(|k| k == f));
    let next = match at {
        Some(i) => (i as isize + dir + n) % n,
        None if dir > 0 => 0,
        None => n - 1,
    };
    st.focus = Some(st.prev_order[next as usize].clone());
}

fn flush(st: &mut AppState) {
    let pending = std::mem::take(&mut st.pending);
    if pending.is_empty() {
        return;
    }
    let msg = st.msg_text.clone();
    let age = crate::clock() - st.msg_at;
    let p = pal(st.light);
    let border = st.accent;
    draw::with(|d| {
        for layer in 0..=7 {
            for (l, cmd) in &pending {
                if *l != layer {
                    continue;
                }
                match cmd {
                    Cmd::Rect { x, y, w, h, r, color } => d.ui_rect(*x, *y, *w, *h, *r, color),
                    Cmd::Text { x, y, size, text, style } => d.ui_text(*x, *y, text, *size, style),
                    Cmd::Line { x1, y1, x2, y2, w, color } => d.ui_line(*x1, *y1, *x2, *y2, *w, color),
                    Cmd::Picture { x, y, w, h, file } => {
                        if let Some(i) = crate::image::get(file) {
                            d.image(*x, *y, *w, *h, &i);
                        }
                    }
                }
            }
        }
        if !msg.is_empty() && age >= 0.0 && age < 3000.0 {
            let (w, h) = d.size();
            let tw = d.ui_text_width(&msg, FONT, "");
            let bw = (tw + 32.0).min((w - 32.0).max(40.0));
            let bx = ((w - bw) / 2.0).max(8.0);
            let by = (h - 46.0).max(8.0);
            d.ui_rect(bx, by, bw, 30.0, 6.0, &hex(mix(p.card, border, 0.25)));
            d.ui_text(bx + 16.0, by + 7.0, &msg, FONT, &hex(p.text));
        }
    });
}

fn slot_geom(st: &AppState) -> (f64, f64, f64) {
    let c = st.containers.last().unwrap();
    if c.kind == Kind::Row {
        let n = c.guess.max(1) as f64;
        let colw = ((c.w - GAP * (n - 1.0)) / n).max(0.0);
        (c.x + c.col as f64 * (colw + GAP), c.y, colw)
    } else {
        (c.x, c.cursor, c.w)
    }
}
fn commit_slot(st: &mut AppState, h: f64) -> Rect {
    let h = if h.is_finite() { h.max(0.0) } else { 0.0 };
    let c = st.containers.last_mut().unwrap();
    if c.kind == Kind::Row {
        let n = c.guess.max(1) as f64;
        let colw = ((c.w - GAP * (n - 1.0)) / n).max(0.0);
        let r = Rect { x: c.x + c.col as f64 * (colw + GAP), y: c.y, w: colw, h };
        c.col += 1;
        c.maxh = c.maxh.max(h);
        r
    } else {
        let r = Rect { x: c.x, y: c.cursor, w: c.w, h };
        c.cursor += h + GAP;
        c.max_bottom = c.max_bottom.max(r.y + h);
        r
    }
}

fn close_top(st: &mut AppState) {
    if st.containers.len() <= 1 {
        return;
    }
    let c = st.containers.pop().unwrap();
    match c.kind {
        Kind::Row => {
            if st.row_cur.len() <= c.row_index {
                st.row_cur.resize(c.row_index + 1, 0);
            }
            st.row_cur[c.row_index] = c.col;
            let p = st.containers.last_mut().unwrap();
            if p.kind == Kind::Row {
                p.col += 1;
                p.maxh = p.maxh.max(c.maxh);
            } else {
                p.cursor = c.y + c.maxh + GAP;
                p.max_bottom = p.max_bottom.max(c.y + c.maxh);
            }
        }
        Kind::Card => {
            let last = if c.cursor > c.y { c.cursor - GAP } else { c.y };
            let content_bottom = last.max(c.max_bottom).max(c.y);
            let total_h = (content_bottom - c.y).max(0.0) + 2.0 * c.pad;
            let total_h = total_h.max(c.least);
            // Its border and its color, or only one of them.
            for (i, (_, cmd)) in st.pending[c.card_cmd..c.col].iter_mut().enumerate() {
                if let Cmd::Rect { h, .. } = cmd {
                    *h = total_h - 2.0 * i as f64;
                }
            }
            if c.floating {
                for (layer, _) in &mut st.pending[c.card_cmd..] {
                    *layer += 4;
                }
                st.float = Some(Rect { x: c.x - c.pad, y: c.outer_y, w: c.w + 2.0 * c.pad, h: total_h });
                st.clicked = false;
                st.mouse = (-10000.0, -10000.0);
                return;
            }
            let total_h = total_h + c.gap;
            let p = st.containers.last_mut().unwrap();
            if p.kind == Kind::Row {
                p.maxh = p.maxh.max(total_h);
            } else {
                p.cursor = c.outer_y + total_h + GAP;
                p.max_bottom = p.max_bottom.max(c.outer_y + total_h);
            }
        }
        Kind::Side => {
            let bottom = if c.cursor > c.y { c.cursor - GAP } else { c.y };
            let p = st.containers.last_mut().unwrap();
            p.max_bottom = p.max_bottom.max(bottom);
        }
        Kind::Vert => {}
    }
}

fn focusable(st: &mut AppState, key: &str, r: Rect) -> (bool, bool) {
    st.cur_order.push(key.to_string());
    let mut hit = false;
    if st.clicked && !st.click_used && inside(st.mouse, r) {
        st.click_used = true;
        hit = true;
        st.focus = Some(key.to_string());
    }
    (st.focus.as_deref() == Some(key), hit)
}

fn take_activate(st: &mut AppState) -> bool {
    if let Some(i) = st.keys.iter().position(|k| k == "enter" || k == " " || k == "space") {
        st.keys.remove(i);
        true
    } else {
        false
    }
}

fn wrap_ranges(text: &str, width: f64, size: f64, bold: bool) -> Vec<(usize, usize)> {
    let style = if bold { "bold" } else { "" };
    let width = if width.is_finite() { width.max(1.0) } else { 100.0 };
    draw::with(|d| {
        let mut lines: Vec<(usize, usize)> = vec![];
        let mut line_start = 0usize;
        let mut line_w = 0.0f64;
        for (i, ch) in text.char_indices() {
            if ch == '\n' {
                lines.push((line_start, i));
                line_start = i + 1;
                line_w = 0.0;
                continue;
            }
            let cw = d.ui_char_width(ch, size, style);
            if line_w > 0.0 && line_w + cw > width {
                lines.push((line_start, i));
                line_start = i;
                line_w = 0.0;
            }
            line_w += cw;
        }
        lines.push((line_start, text.len()));
        lines
    })
}

fn clamp_boundary(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}
fn prev_boundary(s: &str, i: usize) -> usize {
    let mut i = clamp_boundary(s, i);
    if i > 0 {
        i -= 1;
        while i > 0 && !s.is_char_boundary(i) {
            i -= 1;
        }
    }
    i
}
fn next_boundary(s: &str, i: usize) -> usize {
    let mut i = clamp_boundary(s, i);
    if i < s.len() {
        i += 1;
        while i < s.len() && !s.is_char_boundary(i) {
            i += 1;
        }
    }
    i
}
fn sel_range(f: &Field) -> Option<(usize, usize)> {
    if f.cur == f.anchor {
        None
    } else if f.cur < f.anchor {
        Some((f.cur, f.anchor))
    } else {
        Some((f.anchor, f.cur))
    }
}
fn delete_sel(s: &mut String, f: &mut Field) -> bool {
    if let Some((a, b)) = sel_range(f) {
        if a < b && b <= s.len() {
            s.replace_range(a..b, "");
            f.cur = a;
            f.anchor = a;
            return true;
        }
    }
    false
}
fn insert_text(s: &mut String, f: &mut Field, t: &str) {
    delete_sel(s, f);
    let at = clamp_boundary(s, f.cur);
    s.insert_str(at, t);
    f.cur = at + t.len();
    f.anchor = f.cur;
}

fn parse_key(k: &str) -> (bool, bool, &str) {
    let (mut ctrl, mut shift) = (false, false);
    let mut b = k;
    loop {
        if let Some(r) = b.strip_prefix("ctrl+") {
            ctrl = true;
            b = r;
        } else if let Some(r) = b.strip_prefix("shift+") {
            shift = true;
            b = r;
        } else if let Some(r) = b.strip_prefix("alt+") {
            b = r;
        } else {
            break;
        }
    }
    (ctrl, shift, b)
}

fn line_start(s: &str, i: usize) -> usize {
    let i = clamp_boundary(s, i);
    s[..i].rfind('\n').map_or(0, |p| p + 1)
}
fn line_end(s: &str, i: usize) -> usize {
    let i = clamp_boundary(s, i);
    s[i..].find('\n').map_or(s.len(), |p| i + p)
}
fn locate_line(lines: &[(usize, usize)], cur: usize) -> usize {
    for (i, (a, b)) in lines.iter().enumerate() {
        if cur <= *b && cur >= *a {
            return i;
        }
    }
    lines.len().saturating_sub(1)
}
fn char_at_x(s: &str, a: usize, b: usize, x: f64, size: f64, bold: bool) -> usize {
    let style = if bold { "bold" } else { "" };
    let a = clamp_boundary(s, a);
    let b = clamp_boundary(s, b);
    draw::with(|d| {
        let mut pos = a;
        let mut w = 0.0;
        for (off, ch) in s[a..b].char_indices() {
            let cw = d.ui_char_width(ch, size, style);
            if x < w + cw / 2.0 {
                return a + off;
            }
            w += cw;
            pos = a + off + ch.len_utf8();
        }
        pos
    })
}
fn cursor_x(s: &str, pos: usize, size: f64, bold: bool) -> f64 {
    let pos = clamp_boundary(s, pos);
    let style = if bold { "bold" } else { "" };
    draw::with(|d| d.ui_text_width(&s[..pos], size, style))
}

fn apply_keys(st: &mut AppState, s: &mut String, f: &mut Field, multiline: bool, wrap_w: f64) {
    let keys = std::mem::take(&mut st.keys);
    let mut lines: Option<Vec<(usize, usize)>> = None;
    for k in keys {
        let (ctrl, shift, base) = parse_key(&k);
        // Modifier names arrive as single characters when no special key is used.
        let single = if !ctrl && !shift && k.chars().count() == 1 && k != "\n" {
            Some(k.chars().next().unwrap())
        } else if k == "space" && !ctrl && !shift {
            Some(' ')
        } else {
            None
        };
        if let Some(ch) = single {
            let mut buf = [0u8; 4];
            insert_text(s, f, ch.encode_utf8(&mut buf));
            continue;
        }
        match base {
            "backspace" => {
                if !delete_sel(s, f) && f.cur > 0 {
                    let p = prev_boundary(s, f.cur);
                    s.replace_range(p..f.cur, "");
                    f.cur = p;
                    f.anchor = p;
                }
            }
            "delete" => {
                if !delete_sel(s, f) && f.cur < s.len() {
                    let n = next_boundary(s, f.cur);
                    s.replace_range(f.cur..n, "");
                }
            }
            "left" => {
                let p = if ctrl {
                    let mut p = prev_boundary(s, f.cur);
                    while p > 0 && s[..p].chars().next_back().is_some_and(|c| c.is_whitespace()) {
                        p = prev_boundary(s, p);
                    }
                    while p > 0 && s[..p].chars().next_back().is_some_and(|c| !c.is_whitespace()) {
                        p = prev_boundary(s, p);
                    }
                    p
                } else {
                    prev_boundary(s, f.cur)
                };
                f.cur = p;
                if !shift {
                    f.anchor = p;
                }
            }
            "right" => {
                let p = if ctrl {
                    let mut p = next_boundary(s, f.cur);
                    while p < s.len() && s[p..].chars().next().is_some_and(|c| !c.is_whitespace()) {
                        p = next_boundary(s, p);
                    }
                    while p < s.len() && s[p..].chars().next().is_some_and(|c| c.is_whitespace()) {
                        p = next_boundary(s, p);
                    }
                    p
                } else {
                    next_boundary(s, f.cur)
                };
                f.cur = p;
                if !shift {
                    f.anchor = p;
                }
            }
            "home" => {
                let p = if !multiline || ctrl { 0 } else { line_start(s, f.cur) };
                f.cur = p;
                if !shift {
                    f.anchor = p;
                }
            }
            "end" => {
                let p = if !multiline || ctrl { s.len() } else { line_end(s, f.cur) };
                f.cur = p;
                if !shift {
                    f.anchor = p;
                }
            }
            "up" | "down" if multiline => {
                let ls = lines.get_or_insert_with(|| wrap_ranges(s, wrap_w, FONT, false));
                let li = locate_line(ls, f.cur);
                let tx = cursor_x(s, f.cur, FONT, false) - cursor_x(s, ls[li].0, FONT, false);
                let ni = if base == "up" {
                    if li == 0 {
                        f.cur = 0;
                        if !shift {
                            f.anchor = 0;
                        }
                        continue;
                    }
                    li - 1
                } else {
                    if li + 1 >= ls.len() {
                        f.cur = s.len();
                        if !shift {
                            f.anchor = s.len();
                        }
                        continue;
                    }
                    li + 1
                };
                let (a, b) = ls[ni];
                f.cur = char_at_x(s, a, b, tx, FONT, false);
                if !shift {
                    f.anchor = f.cur;
                }
            }
            "enter" if multiline => {
                insert_text(s, f, "\n");
            }
            "a" if ctrl => {
                f.anchor = 0;
                f.cur = s.len();
            }
            "c" if ctrl => {
                if let Some((a, b)) = sel_range(f) {
                    if b <= s.len() {
                        window::clipboard_copy(&s[a..b]);
                    }
                }
            }
            "x" if ctrl => {
                if let Some((a, b)) = sel_range(f) {
                    if b <= s.len() {
                        window::clipboard_copy(&s[a..b]);
                        s.replace_range(a..b, "");
                        f.cur = a;
                        f.anchor = a;
                    }
                }
            }
            "v" if ctrl => {
                let mut t = window::clipboard_paste();
                if !multiline {
                    t = t.replace(['\n', '\r'], " ");
                }
                if !t.is_empty() {
                    insert_text(s, f, &t);
                }
            }
            _ => {}
        }
    }
    f.cur = clamp_boundary(s, f.cur);
    f.anchor = clamp_boundary(s, f.anchor);
    st.keys.clear();
}

fn trim_to(text: &str, width: f64, size: f64, bold: bool) -> String {
    if width <= 0.0 {
        return String::new();
    }
    if tw(text, size, bold) <= width {
        return text.to_string();
    }
    let style = if bold { "bold" } else { "" };
    let mut out = String::new();
    let mut w = 0.0;
    let dots = tw("...", size, bold).min(width);
    let limit = (width - dots).max(0.0);
    draw::with(|d| {
        for ch in text.chars() {
            let cw = d.ui_char_width(ch, size, style);
            if w + cw > limit {
                break;
            }
            out.push(ch);
            w += cw;
        }
    });
    if dots > 0.0 && width > dots {
        out.push_str("...");
    }
    out
}

fn visible_slice(text: &str, scroll: f64, width: f64, size: f64, bold: bool) -> (usize, usize, f64) {
    let style = if bold { "bold" } else { "" };
    let width = if width.is_finite() { width.max(0.0) } else { 0.0 };
    let scroll = if scroll.is_finite() { scroll.max(0.0) } else { 0.0 };
    draw::with(|d| {
        let mut x = 0.0;
        let mut start = text.len();
        let mut end = text.len();
        let mut start_x = 0.0;
        for (i, ch) in text.char_indices() {
            let cw = d.ui_char_width(ch, size, style);
            let next = x + cw;
            if start == text.len() && next > scroll {
                start = i;
                start_x = x;
            }
            if next > scroll && x < scroll + width {
                end = i + ch.len_utf8();
            }
            x = next;
        }
        if start == text.len() {
            (text.len(), text.len(), 0.0)
        } else {
            (start, end.max(start), start_x - scroll)
        }
    })
}

fn draw_field_box(st: &mut AppState, r: Rect, focused: bool) {
    if !st.plain_field {
        let s = of(st, "input", "", if focused { "focus" } else { "" });
        push_panel(st, 1, r, &s);
    }
}

fn input_widget(st: &mut AppState, label: &str, text: &str) -> String {
    let key = format!("input:{}", label);
    let r = commit_slot(st, FIELD_H);
    let (focused, hit) = focusable(st, &key, r);
    let mut txt = text.to_string();
    let mut f = st.fields.remove(&key).unwrap_or_default();
    f.cur = clamp_boundary(&txt, f.cur);
    f.anchor = clamp_boundary(&txt, f.anchor);
    let inner_x = r.x + 10.0;
    let inner_w = (r.w - 20.0).max(0.0);
    if hit {
        let mx = st.mouse.0 - inner_x + f.scroll_x;
        f.cur = char_at_x(&txt, 0, txt.len(), mx, FONT, false);
        f.anchor = f.cur;
    }
    if focused {
        apply_keys(st, &mut txt, &mut f, false, inner_w);
    }
    // Keep the caret inside the visible part of the field.
    let total = tw(&txt, FONT, false);
    if f.scroll_x.is_nan() || f.scroll_x < 0.0 {
        f.scroll_x = 0.0;
    }
    let max_scroll = (total - inner_w).max(0.0);
    let caret = cursor_x(&txt, f.cur, FONT, false);
    if caret - f.scroll_x < 0.0 {
        f.scroll_x = caret;
    }
    if caret - f.scroll_x > inner_w {
        f.scroll_x = caret - inner_w;
    }
    f.scroll_x = f.scroll_x.clamp(0.0, max_scroll);
    draw_field_box(st, r, focused);
    let p = pal(st.light);
    let accent = st.accent;
    let ty = r.y + (r.h - 18.0) / 2.0;
    if txt.is_empty() {
        push_text(st, 1, inner_x, ty, label, FONT, p.muted, false);
    } else {
        if let Some((a, b)) = sel_range(&f) {
            let xa = (inner_x + cursor_x(&txt, a, FONT, false) - f.scroll_x).max(inner_x);
            let xb = (inner_x + cursor_x(&txt, b, FONT, false) - f.scroll_x).min(inner_x + inner_w);
            if xb > xa {
                push_rect(st, 1, xa, r.y + 5.0, xb - xa, r.h - 10.0, 2.0, rgba(accent, 0.35));
            }
        }
        let (a, b, rel) = visible_slice(&txt, f.scroll_x, inner_w, FONT, false);
        if b > a {
            push_text(st, 1, inner_x + rel, ty, &txt[a..b], FONT, p.text, false);
        }
    }
    if focused {
        let cx = inner_x + caret - f.scroll_x;
        push_rect(st, 1, cx, r.y + 7.0, 1.5, r.h - 14.0, 0.0, p.text);
    }
    st.fields.insert(key, f);
    txt
}

fn area_widget(st: &mut AppState, label: &str, text: &str, lines: i64) -> String {
    let key = format!("area:{}", label);
    let count = lines.clamp(1, 60) as f64;
    let h = count * LINE_H + 16.0;
    let r = commit_slot(st, h);
    let (focused, hit) = focusable(st, &key, r);
    let mut txt = text.to_string();
    let mut f = st.fields.remove(&key).unwrap_or_default();
    f.cur = clamp_boundary(&txt, f.cur);
    f.anchor = clamp_boundary(&txt, f.anchor);
    let inner_x = r.x + 8.0;
    let inner_y = r.y + 8.0;
    let inner_w = (r.w - 16.0).max(1.0);
    let inner_h = count * LINE_H;
    let mut ls = wrap_ranges(&txt, inner_w, FONT, false);
    if hit {
        let my = st.mouse.1 - inner_y + f.scroll_y;
        let li = ((my / LINE_H).floor() as isize).clamp(0, ls.len() as isize - 1) as usize;
        let (a, b) = ls[li];
        let mx = st.mouse.0 - inner_x;
        f.cur = char_at_x(&txt, a, b, mx, FONT, false);
        f.anchor = f.cur;
    }
    if focused {
        apply_keys(st, &mut txt, &mut f, true, inner_w);
        ls = wrap_ranges(&txt, inner_w, FONT, false);
    }
    if !st.wheel_used && st.wheel != 0.0 && inside(st.mouse, r) {
        f.scroll_y -= st.wheel * LINE_H * 2.0;
        st.wheel_used = true;
    }
    let max_scroll = ((ls.len() as f64 - count).max(0.0)) * LINE_H;
    let li = locate_line(&ls, f.cur);
    let top = li as f64 * LINE_H;
    if top < f.scroll_y {
        f.scroll_y = top;
    }
    if top + LINE_H > f.scroll_y + inner_h {
        f.scroll_y = top + LINE_H - inner_h;
    }
    if !f.scroll_y.is_finite() {
        f.scroll_y = 0.0;
    }
    f.scroll_y = (f.scroll_y.clamp(0.0, max_scroll) / LINE_H).round() * LINE_H;
    draw_field_box(st, r, focused);
    let p = pal(st.light);
    let accent = st.accent;
    let sel = sel_range(&f);
    for (i, (a, b)) in ls.iter().enumerate() {
        let ly = inner_y + i as f64 * LINE_H - f.scroll_y;
        if ly < inner_y - 1.0 || ly + LINE_H > inner_y + inner_h + 1.0 {
            continue;
        }
        if let Some((sa, sb)) = sel {
            let lo = sa.max(*a);
            let hi = sb.min(*b);
            if hi > lo && (sa <= *b && sb >= *a) {
                let xa = inner_x + cursor_x(&txt, lo, FONT, false) - cursor_x(&txt, *a, FONT, false);
                let xb = inner_x + cursor_x(&txt, hi, FONT, false) - cursor_x(&txt, *a, FONT, false);
                push_rect(st, 1, xa, ly + 1.0, (xb - xa).max(0.0), LINE_H - 2.0, 2.0, rgba(accent, 0.35));
            } else if *a == *b && sa <= *a && sb >= *b && sb > sa {
                push_rect(st, 1, inner_x, ly + 1.0, 1.5, LINE_H - 2.0, 0.0, rgba(accent, 0.35));
            }
        }
        if b > a {
            push_text(st, 1, inner_x, ly + 1.0, &txt[*a..*b], FONT, p.text, false);
        }
    }
    if focused {
        let (a, _) = ls[li];
        let cx = inner_x + cursor_x(&txt, f.cur, FONT, false) - cursor_x(&txt, a, FONT, false);
        let cy = inner_y + li as f64 * LINE_H - f.scroll_y + 2.0;
        if cy >= inner_y && cy + LINE_H - 4.0 <= inner_y + inner_h + 1.0 {
            push_rect(st, 1, cx, cy, 1.5, LINE_H - 4.0, 0.0, p.text);
        }
    }
    st.fields.insert(key, f);
    txt
}

fn label_widget(st: &mut AppState, text: &str) {
    let (_, _, w) = slot_geom(st);
    let lines = wrap_ranges(text, w, FONT, false);
    let h = lines.len() as f64 * (FONT * 1.4);
    let r = commit_slot(st, h);
    let s = of(st, "text", text, "");
    let c = ink(st, &s);
    for (i, (a, b)) in lines.iter().enumerate() {
        if b > a {
            let free = (r.w - tw(&text[*a..*b], FONT, s.bold == Some(true))).max(0.0);
            let x = r.x + match s.align { Some(1) => free / 2.0, Some(2) => free, _ => 0.0 };
            push_text(st, 1, x, r.y + i as f64 * FONT * 1.4 + 1.0, &text[*a..*b], FONT, c, s.bold == Some(true));
        }
    }
}

fn title_widget(st: &mut AppState, text: &str) {
    let s = of(st, "title", text, "");
    let c = ink(st, &s);
    let lines = wrap_ranges(text, 100000.0, TITLE, true);
    let h = lines.len() as f64 * 28.0;
    let r = commit_slot(st, h);
    for (i, (a, b)) in lines.iter().enumerate() {
        if b > a {
            let free = (r.w - tw(&text[*a..*b], TITLE, s.bold == Some(true))).max(0.0);
            let x = r.x + match s.align { Some(1) => free / 2.0, Some(2) => free, _ => 0.0 };
            push_text(st, 1, x, r.y + i as f64 * 28.0, &text[*a..*b], TITLE, c, s.bold == Some(true));
        }
    }
}

fn button_widget(st: &mut AppState, label: &str) -> bool {
    let key = format!("button:{}", label);
    let r = commit_slot(st, BTN_H);
    let (focused, hit) = focusable(st, &key, r);
    let active = focused && take_activate(st);
    let clicked = hit || active;
    let s = of(st, "button", label, if focused { "focus" } else if inside(st.mouse, r) { "over" } else { "" });
    push_panel(st, 1, r, &s);
    let txt = trim_to(label, (r.w - 16.0).max(0.0), FONT, s.bold == Some(true));
    let text_w = tw(&txt, FONT, s.bold == Some(true));
    let c = ink(st, &s);
    push_text(st, 1, r.x + ((r.w - text_w) / 2.0).max(8.0), r.y + 8.0, &txt, FONT, c, s.bold == Some(true));
    clicked
}

fn link_widget(st: &mut AppState, label: &str) -> bool {
    let key = format!("link:{}", label);
    let r = commit_slot(st, 24.0);
    let (focused, hit) = focusable(st, &key, r);
    let active = focused && take_activate(st);
    let hover = inside(st.mouse, r);
    let look = of(st, "link", label, if focused || hover { "over" } else { "" });
    let c = ink(st, &look);
    let heavy = look.bold == Some(true);
    let txt = trim_to(label, r.w.max(0.0), FONT, heavy);
    let w = tw(&txt, FONT, heavy);
    push_text(st, 1, r.x, r.y + 2.0, &txt, FONT, c, heavy);
    push_line(st, 1, r.x, r.y + 20.0, r.x + w, r.y + 20.0, 1.5, c);
    hit || active
}

fn check_widget(st: &mut AppState, label: &str, on: bool) -> bool {
    let key = format!("check:{}", label);
    let r = commit_slot(st, 26.0);
    let (focused, hit) = focusable(st, &key, r);
    let active = focused && take_activate(st);
    let mut val = on;
    if hit || active {
        val = !val;
    }
    let p = pal(st.light);
    let look = of(st, "check", label, if focused { "focus" } else if inside(st.mouse, r) { "over" } else { "" });
    let accent = look.color.map_or(st.accent, col);
    let off = look.back.map_or(p.border, col);
    let tick = readable(accent);
    let bx = r.x;
    let by = r.y + 4.0;
    if focused {
        push_rect(st, 1, bx - 2.0, by - 2.0, 22.0, 22.0, 5.0, rgba(accent, 0.45));
    }
    push_rect(st, 1, bx, by, 18.0, 18.0, 3.0, if val { accent } else { off });
    if !val {
        push_rect(st, 1, bx + 1.0, by + 1.0, 16.0, 16.0, 2.5, p.field);
    } else {
        push_line(st, 1, bx + 4.0, by + 9.0, bx + 8.0, by + 13.0, 2.0, tick);
        push_line(st, 1, bx + 8.0, by + 13.0, bx + 14.0, by + 5.0, 2.0, tick);
    }
    let txt = trim_to(label, (r.w - 28.0).max(0.0), FONT, false);
    push_text(st, 1, r.x + 28.0, r.y + 4.0, &txt, FONT, p.text, false);
    val
}

fn toggle_widget(st: &mut AppState, label: &str, on: bool) -> bool {
    let key = format!("toggle:{}", label);
    let r = commit_slot(st, 26.0);
    let (focused, hit) = focusable(st, &key, r);
    let active = focused && take_activate(st);
    let mut val = on;
    if hit || active {
        val = !val;
    }
    let p = pal(st.light);
    let look = of(st, "check", label, if focused { "focus" } else if inside(st.mouse, r) { "over" } else { "" });
    let accent = look.color.map_or(st.accent, col);
    let off = look.back.map_or(p.border, col);
    let tx = r.x;
    let ty = r.y + 3.0;
    if focused {
        push_rect(st, 1, tx - 2.0, ty - 2.0, 42.0, 24.0, 12.0, rgba(accent, 0.45));
    }
    push_rect(st, 1, tx, ty, 38.0, 20.0, 10.0, if val { accent } else { off });
    let kx = if val { tx + 27.0 } else { tx + 11.0 };
    push_rect(st, 1, kx - 7.0, ty + 3.0, 14.0, 14.0, 7.0, [1.0, 1.0, 1.0, 1.0]);
    let txt = trim_to(label, (r.w - 48.0).max(0.0), FONT, false);
    push_text(st, 1, r.x + 48.0, r.y + 4.0, &txt, FONT, p.text, false);
    val
}

fn slider_widget(st: &mut AppState, label: &str, value: f64, from: f64, to: f64) -> f64 {
    let key = format!("slider:{}", label);
    let r = commit_slot(st, BTN_H);
    let (focused, hit) = focusable(st, &key, r);
    let (mut lo, mut hi) = if from.is_finite() && to.is_finite() { (from, to) } else { (0.0, 1.0) };
    if lo > hi {
        std::mem::swap(&mut lo, &mut hi);
    }
    let span = hi - lo;
    let mut v = if value.is_finite() { value.clamp(lo, hi) } else { lo };
    let label_w = (r.w * 0.35).clamp(0.0, 160.0);
    let tx = r.x + label_w + 12.0;
    let tw_ = (r.w - label_w - 24.0).max(1.0);
    if span > 0.0 {
        if (st.pressed || st.clicked) && (hit || st.drag.as_deref() == Some(key.as_str())) {
            if hit {
                st.drag = Some(key.clone());
            }
            let f = ((st.mouse.0 - tx) / tw_).clamp(0.0, 1.0);
            v = lo + f * span;
        } else if st.drag.as_deref() == Some(key.as_str()) {
            st.drag = None;
        }
        if focused {
            let step = span / 100.0;
            for k in &st.keys {
                if k == "left" {
                    v -= step;
                } else if k == "right" {
                    v += step;
                }
            }
            v = v.clamp(lo, hi);
        }
    } else {
        v = lo;
    }
    let p = pal(st.light);
    let look = of(st, "slider", label, if focused { "focus" } else if inside(st.mouse, r) { "over" } else { "" });
    let accent = look.color.map_or(st.accent, col);
    let off = look.back.map_or(p.border, col);
    let txt = trim_to(label, label_w, FONT, false);
    push_text(st, 1, r.x, r.y + 8.0, &txt, FONT, p.text, false);
    let ty = r.y + 15.0;
    push_rect(st, 1, tx, ty, tw_, 4.0, 2.0, off);
    let frac = if span > 0.0 { ((v - lo) / span).clamp(0.0, 1.0) } else { 0.0 };
    if frac > 0.0 {
        push_rect(st, 1, tx, ty, tw_ * frac, 4.0, 2.0, accent);
    }
    let kx = tx + tw_ * frac;
    push_rect(st, 1, kx - 8.0, r.y + 9.0, 16.0, 16.0, 8.0, if focused { accent } else { mix(accent, p.text, 0.15) });
    push_rect(st, 1, kx - 5.0, r.y + 12.0, 10.0, 10.0, 5.0, p.card);
    v
}

fn choose_widget(st: &mut AppState, label: &str, options: &[String], selected: i64) -> i64 {
    let key = format!("choose:{}", label);
    let r = commit_slot(st, FIELD_H);
    let (focused, hit) = focusable(st, &key, r);
    let mut open = st.open.get(&key).copied().unwrap_or(false);
    let mut sel = selected;
    if hit {
        open = !open;
    }
    let active = focused && take_activate(st);
    if active {
        open = !open;
    }
    if st.clicked && st.click_used && !hit && open {
        // A click was taken by another part: close this list.
        if !inside(st.mouse, r) {
            open = false;
        }
    }
    let field_open = open;
    let popup_y = r.y + r.h + 2.0;
    let visible = options.len().min(((st.fh - popup_y - 16.0).max(ROW_H) / ROW_H).ceil() as usize);
    if open {
        let popup_h = visible as f64 * ROW_H + 4.0;
        let pr = Rect { x: r.x, y: popup_y, w: r.w, h: popup_h };
        if st.clicked && !st.click_used && inside(st.mouse, pr) {
            st.click_used = true;
            let i = ((st.mouse.1 - popup_y - 2.0) / ROW_H).floor() as isize;
            if i >= 0 && (i as usize) < visible {
                sel = i as i64;
                open = false;
            }
        } else if st.clicked && !st.click_used && !inside(st.mouse, r) {
            open = false;
        }
    }
    draw_field_box(st, r, focused || field_open);
    let p = pal(st.light);
    let valid = selected >= 0 && (selected as usize) < options.len();
    let shown = if valid { options[selected as usize].as_str() } else { label };
    let txt = trim_to(shown, (r.w - 40.0).max(0.0), FONT, false);
    push_text(st, 1, r.x + 10.0, r.y + 8.0, &txt, FONT, if valid { p.text } else { p.muted }, false);
    let ax = r.x + r.w - 20.0;
    let ay = r.y + 15.0;
    push_line(st, 1, ax - 4.0, ay - 2.0, ax, ay + 2.0, 1.5, p.muted);
    push_line(st, 1, ax, ay + 2.0, ax + 4.0, ay - 2.0, 1.5, p.muted);
    if field_open && visible > 0 {
        push_rect(st, 2, r.x, popup_y, r.w, visible as f64 * ROW_H + 4.0, 6.0, p.border);
        push_rect(st, 2, r.x + 1.0, popup_y + 1.0, (r.w - 2.0).max(0.0), (visible as f64 * ROW_H + 2.0).max(0.0), 5.0, col(of(st, "menu", "", "").back.unwrap_or(0)));
        for i in 0..visible {
            let ry = popup_y + 2.0 + i as f64 * ROW_H;
            if selected == i as i64 {
                push_rect(st, 2, r.x + 3.0, ry, (r.w - 6.0).max(0.0), ROW_H - 2.0, 4.0, col(of(st, "menu", "", "chosen").back.unwrap_or(0)));
            } else if inside(st.mouse, Rect { x: r.x, y: ry, w: r.w, h: ROW_H }) {
                push_rect(st, 2, r.x + 3.0, ry, (r.w - 6.0).max(0.0), ROW_H - 2.0, 4.0, p.hover);
            }
            let t = trim_to(&options[i], (r.w - 20.0).max(0.0), FONT, false);
            let c = ink(st, &of(st, "menu", "", if selected == i as i64 { "chosen" } else { "" }));
            push_text(st, 2, r.x + 10.0, ry + 4.0, &t, FONT, c, false);
        }
    }
    st.open.insert(key, open);
    sel
}

fn tabs_widget(st: &mut AppState, names: &[String], selected: i64) -> i64 {
    let id = st.tabs_seq;
    st.tabs_seq += 1;
    let key = format!("tabs:{}", id);
    let r = commit_slot(st, 34.0);
    let (focused, hit) = focusable(st, &key, r);
    let mut sel = selected;
    let p = pal(st.light);
    let accent = st.accent;
    let line = ink(st, &of(st, "line", "", ""));
    push_line(st, 1, r.x, r.y + r.h - 1.0, r.x + r.w, r.y + r.h - 1.0, 1.0, line);
    let mut x = r.x;
    for (i, name) in names.iter().enumerate() {
        let w = (tw(name, FONT, false) + 28.0).min((r.x + r.w - x).max(0.0));
        let tr = Rect { x, y: r.y, w, h: r.h };
        let is_sel = i as i64 == selected;
        let hover = inside(st.mouse, tr);
        if is_sel {
            push_rect(st, 1, x, r.y + r.h - 3.0, w, 3.0, 1.5, accent);
        } else if hover {
            push_rect(st, 1, x + 2.0, r.y + 2.0, (w - 4.0).max(0.0), r.h - 6.0, 4.0, p.hover);
        }
        let look = of(st, "tabs", name, if is_sel { if focused { "focus" } else { "chosen" } } else if hover { "over" } else { "" });
        let c = ink(st, &look);
        let txt = trim_to(name, (w - 12.0).max(0.0), FONT, false);
        push_text(st, 1, x + 14.0, r.y + 8.0, &txt, FONT, c, look.bold == Some(true));
        if hit && inside(st.mouse, tr) {
            sel = i as i64;
        }
        x += w;
        if x >= r.x + r.w {
            break;
        }
    }
    if focused {
        for k in &st.keys {
            if k == "left" && sel > 0 {
                sel -= 1;
            } else if k == "right" && sel + 1 < names.len() as i64 {
                sel += 1;
            }
        }
    }
    sel
}

fn draw_scroll_box(st: &mut AppState, r: Rect, focused: bool) {
    let mut s = of(st, "list", "", "");
    if focused {
        s.border = s.accent;
    }
    push_panel(st, 1, r, &s);
}

fn list_widget(st: &mut AppState, name: &str, items: &[String], selected: i64, h: f64) -> i64 {
    let key = format!("list:{}", name);
    let h = if h.is_finite() { h.clamp(20.0, 10000.0) } else { 120.0 };
    let r = commit_slot(st, h);
    let (focused, hit) = focusable(st, &key, r);
    let mut sel = selected;
    let p = pal(st.light);
    let inner_h = (r.h - 4.0).max(0.0);
    let max_scroll = (items.len() as f64 * ROW_H - inner_h).max(0.0);
    let mut scroll = st.scrolls.get(&key).copied().unwrap_or(0.0);
    if scroll.is_nan() {
        scroll = 0.0;
    }
    if !st.wheel_used && st.wheel != 0.0 && inside(st.mouse, r) {
        scroll -= st.wheel * ROW_H * 2.0;
        st.wheel_used = true;
    }
    if focused {
        for k in &st.keys {
            if k == "up" {
                sel -= 1;
            } else if k == "down" {
                sel += 1;
            }
        }
        if sel < -1 {
            sel = -1;
        }
        let max_i = items.len() as i64 - 1;
        if sel > max_i {
            sel = max_i;
        }
        if sel >= 0 {
            let top = sel as f64 * ROW_H;
            if top < scroll {
                scroll = top;
            }
            if top + ROW_H > scroll + inner_h {
                scroll = top + ROW_H - inner_h;
            }
        }
    }
    scroll = (scroll.clamp(0.0, max_scroll) / ROW_H).round() * ROW_H;
    if hit && inside(st.mouse, r) {
        let i = ((st.mouse.1 - r.y - 2.0 + scroll) / ROW_H).floor() as isize;
        if i >= 0 && (i as usize) < items.len() {
            sel = i as i64;
            tui::mark();
        }
    }
    draw_scroll_box(st, r, focused);
    let start = ((scroll / ROW_H).floor().max(0.0) as usize).min(items.len());
    let mut y = r.y + 2.0;
    let mut i = start;
    while i < items.len() && y + ROW_H <= r.y + r.h - 1.0 {
        let rr = Rect { x: r.x + 2.0, y, w: (r.w - 4.0).max(0.0), h: ROW_H };
        let state = if selected_valid(selected, items.len()) && i as i64 == selected { if focused { "focus" } else { "chosen" } } else if inside(st.mouse, rr) { "over" } else { "" };
        let look = of(st, "list", name, state);
        if let (false, Some(b)) = (state.is_empty(), look.back) {
            push_rect(st, 1, rr.x, y, rr.w, ROW_H - 1.0, 4.0, col(b));
        }
        let c1 = ink(st, &look);
        let heavy = look.bold == Some(true);
        let t = trim_to(&items[i], (r.w - 20.0).max(0.0), FONT, false);
        push_text(st, 1, r.x + 10.0, y + 4.0, &t, FONT, c1, heavy);
        y += ROW_H;
        i += 1;
    }
    if items.is_empty() {
        push_text(st, 1, r.x + 10.0, r.y + 8.0, "No items", FONT, p.muted, false);
    }
    st.scrolls.insert(key, scroll);
    sel
}
fn selected_valid(sel: i64, len: usize) -> bool {
    sel >= 0 && (sel as usize) < len
}

fn table_widget(st: &mut AppState, name: &str, headers: &[String], rows: &[Vec<String>], selected: i64, h: f64) -> i64 {
    let key = format!("table:{}", name);
    let h = if h.is_finite() { h.clamp(40.0, 10000.0) } else { 160.0 };
    let r = commit_slot(st, h);
    let (focused, hit) = focusable(st, &key, r);
    let mut sel = selected;
    let p = pal(st.light);
    let head_h = 28.0;
    let cols = headers.iter().map(|_| 1).max().unwrap_or(0).max(rows.iter().map(|r| r.len()).max().unwrap_or(0)).clamp(1, 20);
    let colw = ((r.w - 4.0) / cols as f64).max(1.0);
    let inner_h = (r.h - head_h - 2.0).max(0.0);
    let max_scroll = (rows.len() as f64 * ROW_H - inner_h).max(0.0);
    let mut scroll = st.scrolls.get(&key).copied().unwrap_or(0.0);
    if scroll.is_nan() {
        scroll = 0.0;
    }
    if !st.wheel_used && st.wheel != 0.0 && inside(st.mouse, r) {
        scroll -= st.wheel * ROW_H * 2.0;
        st.wheel_used = true;
    }
    if focused {
        for k in &st.keys {
            if k == "up" {
                sel -= 1;
            } else if k == "down" {
                sel += 1;
            }
        }
        let max_i = rows.len() as i64 - 1;
        if sel > max_i {
            sel = max_i;
        }
        if sel < -1 {
            sel = -1;
        }
        if sel >= 0 {
            let top = sel as f64 * ROW_H;
            if top < scroll {
                scroll = top;
            }
            if top + ROW_H > scroll + inner_h {
                scroll = top + ROW_H - inner_h;
            }
        }
    }
    scroll = (scroll.clamp(0.0, max_scroll) / ROW_H).round() * ROW_H;
    if hit && inside(st.mouse, r) && st.mouse.1 > r.y + head_h {
        let i = ((st.mouse.1 - r.y - head_h - 1.0 + scroll) / ROW_H).floor() as isize;
        if i >= 0 && (i as usize) < rows.len() {
            sel = i as i64;
        }
    }
    draw_scroll_box(st, r, focused);
    let head = ink(st, &of(st, "head", name, ""));
    push_rect(st, 1, r.x + 1.0, r.y + 1.0, (r.w - 2.0).max(0.0), head_h, 4.0, p.card);
    for c in 0..headers.len() {
        let cx = r.x + 8.0 + c as f64 * colw;
        let t = trim_to(&headers[c], (colw - 12.0).max(0.0), FONT, true);
        push_text(st, 1, cx, r.y + 5.0, &t, FONT, head, true);
    }
    push_line(st, 1, r.x + 1.0, r.y + head_h, r.x + r.w - 1.0, r.y + head_h, 1.0, p.border);
    let start = ((scroll / ROW_H).floor().max(0.0) as usize).min(rows.len());
    let mut y = r.y + head_h + 2.0;
    let mut i = start;
    while i < rows.len() && y + ROW_H <= r.y + r.h - 1.0 {
        let rr = Rect { x: r.x + 2.0, y, w: (r.w - 4.0).max(0.0), h: ROW_H };
        let state = if selected_valid(selected, rows.len()) && i as i64 == selected { if focused { "focus" } else { "chosen" } } else if inside(st.mouse, rr) { "over" } else { "" };
        let look = of(st, "list", name, state);
        if let (false, Some(b)) = (state.is_empty(), look.back) {
            push_rect(st, 1, rr.x, y, rr.w, ROW_H - 1.0, 4.0, col(b));
        }
        let c1 = ink(st, &look);
        let heavy = look.bold == Some(true);
        for c in 0..cols {
            let t = rows[i].get(c).map(|s| trim_to(s, (colw - 12.0).max(0.0), FONT, false)).unwrap_or_default();
            if !t.is_empty() {
                push_text(st, 1, r.x + 8.0 + c as f64 * colw, y + 4.0, &t, FONT, c1, heavy);
            }
        }
        y += ROW_H;
        i += 1;
    }
    if rows.is_empty() {
        push_text(st, 1, r.x + 10.0, r.y + head_h + 8.0, "No rows", FONT, p.muted, false);
    }
    st.scrolls.insert(key, scroll);
    sel
}

pub extern "C" fn app_open(title: P, w: f64, h: f64) {
    let mut g = APP.lock().unwrap();
    let st = g.get_or_insert_with(AppState::new);
    window::window_open(title, w, h);
    *st = AppState::new();
    st.window_open = true;
    st.closed = false;
}

pub extern "C" fn app_close() {
    if tui::on() {
        return tui::end_all();
    }
    if crate::screen::on() {
        return crate::screen::screen_close();
    }
    let mut g = APP.lock().unwrap();
    let st = g.get_or_insert_with(AppState::new);
    if st.window_open && !st.closed {
        window::window_close();
    }
    st.closed = true;
    st.active = false;
    st.pending.clear();
}

pub extern "C" fn app_show() -> i64 {
    if tui::on() {
        return tui::show() as i64;
    }
    if crate::screen::on() {
        crate::screen::screen_show();
        return 1;
    }
    let mut g = APP.lock().unwrap();
    let st = g.get_or_insert_with(AppState::new);
    if st.closed && !st.window_open {
        return 0;
    }
    if st.active {
        finish(st);
    }
    if st.window_open {
        if st.closed {
            return 0;
        }
        flush(st);
        let ok = window::window_show();
        if ok == 0 {
            st.closed = true;
            st.window_open = false;
            return 0;
        }
        prepare(st);
        1
    } else {
        flush(st);
        prepare(st);
        1
    }
}

pub extern "C" fn app_theme(name: P) {
    if tui::on() {
        return tui::theme(text_of(name) == "light");
    }
    let s = text_of(name);
    with_app(|st| {
        if s == "light" {
            st.light = true;            crate::style::LIGHT_NOW.store(true, std::sync::atomic::Ordering::Relaxed);
        } else if s == "dark" {
            st.light = false;            crate::style::LIGHT_NOW.store(false, std::sync::atomic::Ordering::Relaxed);
        }
    });
}

pub extern "C" fn app_accent(color: P) {
    if tui::on() {
        return tui::accent(&text_of(color));
    }
    let s = text_of(color);
    if let Some(c) = parse_color(&s) {
        with_app(|st| {
            st.accent = c;
            st.accent_own = draw::rgb_of(s.trim()).map(|c| c | 0x100_0000);
        });
    }
}

pub extern "C" fn app_title(text: P) {
    if tui::on() {
        return tui::title(&text_of(text));
    }
    let s = text_of(text);
    with_app(|st| title_widget(st, &s));
}

pub extern "C" fn app_text(text: P) {
    if tui::on() {
        return tui::text(&text_of(text));
    }
    let s = text_of(text);
    with_app(|st| label_widget(st, &s));
}

pub extern "C" fn app_space(h: f64) {
    if tui::on() {
        return tui::space(h);
    }
    let h = if h.is_finite() { h.clamp(0.0, 5000.0) } else { 0.0 };
    with_app(|st| {
        if let Some(c) = st.containers.last_mut() {
            if c.kind != Kind::Row {
                c.cursor += h;
            }
        }
    });
}

pub extern "C" fn app_line() {
    if tui::on() {
        return tui::line();
    }
    with_app(|st| {
        let r = commit_slot(st, 17.0);
        let c = ink(st, &of(st, "line", "", ""));
        push_line(st, 1, r.x, r.y + 8.0, r.x + r.w, r.y + 8.0, 1.0, c);
    });
}

pub extern "C" fn app_button(label: P) -> i64 {
    if tui::on() {
        return tui::button(&text_of(label)) as i64;
    }
    let s = text_of(label);
    with_app(|st| button_widget(st, &s) as i64)
}
pub extern "C" fn app_link(label: P) -> i64 {
    if tui::on() {
        return tui::link(&text_of(label)) as i64;
    }
    let s = text_of(label);
    with_app(|st| link_widget(st, &s) as i64)
}
pub extern "C" fn app_input(label: P, text: P) -> P {
    if tui::on() {
        return crate::mk_str(&tui::input(&text_of(label), &text_of(text)));
    }
    let l = text_of(label);
    let t = text_of(text);
    let out = with_app(|st| input_widget(st, &l, &t));
    crate::mk_str(&out)
}
pub extern "C" fn app_area(label: P, text: P, lines: i64) -> P {
    if tui::on() {
        return crate::mk_str(&tui::area_(&text_of(label), &text_of(text), lines));
    }
    let l = text_of(label);
    let t = text_of(text);
    let out = with_app(|st| area_widget(st, &l, &t, lines));
    crate::mk_str(&out)
}
pub extern "C" fn app_check(label: P, on: i64) -> i64 {
    if tui::on() {
        return tui::check(&text_of(label), on != 0, false) as i64;
    }
    let s = text_of(label);
    with_app(|st| check_widget(st, &s, on != 0) as i64)
}
pub extern "C" fn app_toggle(label: P, on: i64) -> i64 {
    if tui::on() {
        return tui::check(&text_of(label), on != 0, true) as i64;
    }
    let s = text_of(label);
    with_app(|st| toggle_widget(st, &s, on != 0) as i64)
}
pub extern "C" fn app_slider(label: P, value: f64, from: f64, to: f64) -> f64 {
    if tui::on() {
        return tui::slider(&text_of(label), value, from, to);
    }
    let s = text_of(label);
    with_app(|st| slider_widget(st, &s, value, from, to))
}
pub extern "C" fn app_choose(label: P, options: P, selected: i64) -> i64 {
    if tui::on() {
        return tui::choose(&text_of(label), &strings_of(options), selected);
    }
    let l = text_of(label);
    let opts = strings_of(options);
    with_app(|st| choose_widget(st, &l, &opts, selected))
}
pub extern "C" fn app_tabs(names: P, selected: i64) -> i64 {
    if tui::on() {
        return tui::tabs(&strings_of(names), selected);
    }
    let names = strings_of(names);
    with_app(|st| tabs_widget(st, &names, selected))
}
pub extern "C" fn app_list(name: P, items: P, selected: i64, h: f64) -> i64 {
    if tui::on() {
        return tui::list(&text_of(name), &strings_of(items), selected, h);
    }
    let n = text_of(name);
    let items = strings_of(items);
    with_app(|st| list_widget(st, &n, &items, selected, h))
}
pub extern "C" fn app_table(name: P, headers: P, rows: P, selected: i64, h: f64) -> i64 {
    if tui::on() {
        return tui::table(&text_of(name), &strings_of(headers), &rows_of(rows), selected, h);
    }
    let n = text_of(name);
    let headers = strings_of(headers);
    let rows = rows_of(rows);
    with_app(|st| table_widget(st, &n, &headers, &rows, selected, h))
}
pub extern "C" fn app_progress(part: f64) {
    if tui::on() {
        return tui::progress(if part.is_finite() { part.clamp(0.0, 1.0) } else { 0.0 });
    }
    let part = if part.is_finite() { part.clamp(0.0, 1.0) } else { 0.0 };
    with_app(|st| {
        let r = commit_slot(st, 12.0);
        let look = of(st, "progress", "", "");
        let accent = look.color.map_or(st.accent, col);
        let off = look.back.map_or(pal(st.light).border, col);
        push_rect(st, 1, r.x, r.y, r.w, 12.0, 6.0, off);
        if part > 0.0 {
            push_rect(st, 1, r.x, r.y, (r.w * part).max(2.0), 12.0, 6.0, accent);
        }
    });
}
pub extern "C" fn app_message(text: P) {
    if tui::on() {
        return tui::message(&text_of(text));
    }
    let s = text_of(text);
    with_app(|st| {
        st.msg_text = s;
        st.msg_at = crate::clock();
    });
}
pub extern "C" fn app_row() {
    if tui::on() {
        return tui::row();
    }
    with_app(|st| {
        let idx = st.row_seq;
        st.row_seq += 1;
        let guess = st.row_prev.get(idx).copied().unwrap_or(2).max(1);
        let (x, y, w) = slot_geom(st);
        let mut row = Ctr {
            kind: Kind::Row,
            x,
            y,
            w,
            cursor: y,
            max_bottom: y,
            guess,
            col: 0,
            maxh: 0.0,
            row_index: idx,
            card_cmd: 0,
            outer_y: y,
            pad: 0.0,
            least: 0.0, gap: 0.0, floating: false,
        };
        if let Some(c) = st.containers.last_mut() {
            if c.kind == Kind::Row {
                // A row inside a row gets the next column like any other part.
                let n = c.guess.max(1) as f64;
                let colw = ((c.w - GAP * (n - 1.0)) / n).max(0.0);
                row.x = c.x + c.col as f64 * (colw + GAP);
                row.w = colw;
            }
        }
        st.containers.push(row);
    });
}
pub fn has_window() -> bool {
    APP.lock().unwrap().as_ref().is_some_and(|s| s.window_open && !s.closed)
}
/// `app.style("button", "white on blue round 10")`: for all of a kind, or `button Save` for one.
pub extern "C" fn app_style(part: P, look: P, pos: i64) {
    let (part, look) = (text_of(part), text_of(look));
    if let Some(e) = style::bad_part(&part) {
        crate::fail("R09", pos, &e);
    }
    match style::parse(&look) {
        Ok(s) => style::set(&part, s),
        Err(e) => crate::fail("R09", pos, &e),
    }
    tui::restyle();
}
pub extern "C" fn app_box(look: P, pos: i64) {
    match style::parse(&text_of(look)) {
        Ok(s) if tui::on() => tui::card(Some(s)),
        Ok(s) => with_app(|st| card_with(st, s)),
        Err(e) => crate::fail("R09", pos, &e),
    }
}
/// The colors of a style for a window. Its own accent wins, as with `app.accent`.
fn of(st: &AppState, part: &str, label: &str, state: &str) -> style::Style {
    let mut s = style::of(st.light, part, label, state);
    if let Some(new) = st.accent_own {
        let old = s.accent;
        for c in [&mut s.back, &mut s.back2, &mut s.border, &mut s.color] {
            if *c == old {
                *c = Some(new);
            }
        }
    }
    s
}
fn col(c: u32) -> Col {
    let f = |k: u32| (c >> k & 255) as f32 / 255.0;
    [f(16), f(8), f(0), 1.0]
}
fn readable(c: Col) -> Col {
    let f = |v: f32| (v * 255.0) as u32;
    col(style::readable(f(c[0]) << 16 | f(c[1]) << 8 | f(c[2])))
}
fn fill_text(s: &style::Style) -> Option<String> {
    let one = |c: u32| format!("#{:06x}", c & 0xff_ffff);
    s.back.map(|a| s.back2.map_or(one(a), |b| format!("{} {} across", one(a), one(b))))
}
fn push_panel(st: &mut AppState, layer: u8, r: Rect, s: &style::Style) {
    let round = s.round.unwrap_or(0.0);
    let border = s.border.filter(|b| *b != 0);
    if let Some(b) = border {
        st.pending.push((layer, Cmd::Rect { x: r.x, y: r.y, w: r.w, h: r.h, r: round, color: hex(col(b)) }));
    }
    let i = border.is_some() as i32 as f64;
    let color = fill_text(s).or(border.map(|_| hex(pal(st.light).bg)));
    if let Some(color) = color {
        st.pending.push((layer, Cmd::Rect { x: r.x + i, y: r.y + i, w: (r.w - 2.0 * i).max(0.0), h: (r.h - 2.0 * i).max(0.0), r: (round - i).max(0.0), color }));
    }
}
fn marked(t: &str, w: f64) -> std::rc::Rc<Vec<marks::Line>> {
    marks::lines(t, w, 1, &mut |t, f| tw_in(t, f))
}
fn face_of(f: u8) -> &'static str {
    if f & marks::CODE != 0 { "mono" } else if f & (marks::BOLD | marks::HEAD) != 0 { "bold" } else { "" }
}
fn tw_in(t: &str, f: u8) -> f64 {
    let size = if f & marks::CODE != 0 { FONT - 1.0 } else { FONT };
    draw::with(|d| d.ui_text_width(t, size, face_of(f)))
}
const MARK_H: f64 = 21.0;
fn push_marks(st: &mut AppState, layer: u8, (x, y, w): (f64, f64, f64), v: &[marks::Line], base: Col) {
    let (p, code) = (pal(st.light), of(st, "code", "", ""));
    for (i, line) in v.iter().enumerate() {
        let y = y + i as f64 * MARK_H;
        if y < -MARK_H || y > st.fh {
            continue;
        }
        if line.block && let Some(b) = code.back {
            push_rect(st, layer, x, y, w, MARK_H, 0.0, col(b));
        }
        let mut at = x + line.inward as f64 * 7.0 + line.block as i32 as f64 * 8.0;
        for (t, f) in &line.parts {
            let wide = tw_in(t, *f);
            let mut c = base;
            if f & marks::HEAD != 0 {
                c = st.accent;
            }
            if f & marks::WEAK != 0 {
                c = p.muted;
            }
            if f & marks::CODE != 0 {
                c = code.color.map_or(c, col);
                if let Some(b) = code.back.filter(|_| !line.block) {
                    push_rect(st, layer, at - 2.0, y + 1.0, wide + 4.0, MARK_H - 3.0, 4.0, col(b));
                }
            }
            if f & marks::PLUS != 0 {
                c = of(st, "plus", "", "").color.map_or(c, col);
            }
            if f & marks::MINUS != 0 {
                c = of(st, "minus", "", "").color.map_or(c, col);
            }
            let size = if f & marks::CODE != 0 { FONT - 1.0 } else { FONT };
            st.pending.push((layer, Cmd::Text { x: at, y: y + 1.0, size, text: t.clone(), style: format!("{} {}", face_of(*f), hex(c)) }));
            at += wide;
        }
    }
}
fn ink(st: &AppState, s: &style::Style) -> Col {
    s.color.map_or(pal(st.light).text, col)
}
pub extern "C" fn app_markdown(t: P) {
    let t = text_of(t);
    if tui::on() {
        return tui::markdown(&t);
    }
    with_app(|st| {
        let v = marked(&t, slot_geom(st).2);
        let r = commit_slot(st, v.len() as f64 * MARK_H);
        let c = ink(st, &of(st, "text", "", ""));
        push_marks(st, 1, (r.x, r.y, r.w), &v, c);
    });
}
pub extern "C" fn app_bubble(who: P, t: P) {
    let (who, t) = (text_of(who), text_of(t));
    if tui::on() {
        return tui::bubble(&who, &t);
    }
    with_app(|st| {
        let s = of(st, "bubble", &who, "");
        let all = slot_geom(st).2;
        let w = s.wide.map_or(all, |w| w.min(all));
        let pad = s.pad.unwrap_or(0.0).max(8.0).min(w / 3.0);
        let v = marked(&t, w - 2.0 * pad);
        let head = if who.is_empty() { 0.0 } else { MARK_H + 4.0 };
        let mut r = commit_slot(st, v.len() as f64 * MARK_H + head + 2.0 * pad);
        r.x += match s.align { Some(1) => (r.w - w) / 2.0, Some(2) => r.w - w, _ => 0.0 };
        r.w = w;
        push_panel(st, 1, r, &s);
        let c = ink(st, &of(st, "name", &who, ""));
        push_text(st, 1, r.x + pad, r.y + pad, &who, FONT, c, true);
        let c = ink(st, &s);
        push_marks(st, 1, (r.x + pad, r.y + pad + head, w - 2.0 * pad), &v, c);
    });
}
pub extern "C" fn app_steps(name: P, title: P, lines: P, running: i64) -> i64 {
    let (name, title, lines, running) = (text_of(name), text_of(title), strings_of(lines), running != 0);
    if tui::on() {
        return tui::steps(&name, &title, &lines, running) as i64;
    }
    with_app(|st| {
        let key = format!("steps:{name}");
        let mut open = st.open.get(&key).copied().unwrap_or(false);
        let shown = open && !lines.is_empty();
        let r = commit_slot(st, MARK_H * (1 + if shown { lines.len() } else { 0 }) as f64);
        let head = Rect { h: MARK_H, ..r };
        let (f, hit) = focusable(st, &key, head);
        if hit || f && take_activate(st) {
            open = !open;
        }
        let (p, accent) = (pal(st.light), st.accent);
        let mark = if running { crate::screen::spin(crate::clock()).to_string() } else if lines.is_empty() { "•".into() } else if shown { "▾".into() } else { "▸".into() };
        push_text(st, 1, r.x, r.y + 1.0, &mark, FONT, if running { accent } else { p.muted }, true);
        let base = ink(st, &of(st, "steps", &name, if f || inside(st.mouse, head) { "over" } else { "" }));
        let one = marks::Line { parts: marks::counted(&title, 0), ..Default::default() };
        push_marks(st, 1, (r.x + 20.0, r.y, r.w), &[one], base);
        if shown {
            push_rect(st, 1, r.x + 6.0, r.y + MARK_H + 2.0, 1.0, r.h - MARK_H - 4.0, 0.0, p.border);
            let v: Vec<_> = lines.iter().map(|t| marks::Line { parts: vec![(t.clone(), if t.starts_with("+ ") { marks::PLUS } else if t.starts_with("- ") { marks::MINUS } else { marks::WEAK })], ..Default::default() }).collect();
            push_marks(st, 1, (r.x + 20.0, r.y + MARK_H, r.w), &v, p.muted);
        }
        st.open.insert(key, open);
        shown
    }) as i64
}
pub extern "C" fn app_prompt(hint: P, text: P) -> P {
    let (hint, text) = (text_of(hint), text_of(text));
    if tui::on() {
        return crate::mk_str(&tui::prompt(&hint, &text));
    }
    let t = with_app(|st| {
        let key = "area:the prompt".to_string();
        if st.foot_click || !st.fields.contains_key(&key) {
            st.focus = Some(key.clone());
        }
        st.sent = false;
        if st.focus.as_ref() == Some(&key)
            && let Some(i) = st.keys.iter().position(|k| k == "enter")
        {
            st.keys.remove(i);
            st.sent = !text.trim().is_empty();
            st.away = false;
        }
        for k in &mut st.keys {
            if ["shift+enter", "alt+enter", "ctrl+j"].contains(&k.as_str()) {
                *k = "enter".into();
            }
        }
        let w = st.fw - 2.0 * MARGIN;
        let lines = wrap_ranges(&text, w - 16.0, FONT, false).len().clamp(1, 10);
        let h = lines as f64 * LINE_H + 16.0 + 26.0;
        let y = st.fh - h - 34.0;
        let s = of(st, "prompt", "", "focus");
        let bg = pal(st.light).bg;
        push_rect(st, 2, 0.0, y - 10.0, st.fw, st.fh, 0.0, bg);
        push_panel(st, 2, Rect { x: MARGIN, y, w, h }, &s);
        // The usual field, but at the bottom and above everything.
        let mark = st.pending.len();
        let old = std::mem::replace(&mut st.containers, vec![Ctr { kind: Kind::Vert, x: MARGIN, y, w, cursor: y, max_bottom: y, guess: 0, col: 0, maxh: 0.0, row_index: 0, card_cmd: 0, outer_y: y, pad: 0.0, least: 0.0, gap: 0.0, floating: false }]);
        let (clicked, mouse) = (st.clicked, st.mouse);
        st.clicked = st.foot_click;
        st.mouse = st.real_mouse;
        st.plain_field = true;
        let new = area_widget(st, "the prompt", &text, lines as i64);
        st.plain_field = false;
        (st.clicked, st.mouse) = (clicked, mouse);
        st.containers = old;
        for c in &mut st.pending[mark..] {
            c.0 = 2;
        }
        if text.is_empty() {
            let c = pal(st.light).muted;
            push_text(st, 2, MARGIN + 10.0, y + 9.0, &hint, FONT, c, false);
        }
        st.foot = st.fh - y + 10.0;
        st.prompt_y = Some(y + h - 26.0);
        new
    });
    crate::mk_str(&t)
}
pub extern "C" fn app_sent() -> i64 {
    if tui::on() {
        return tui::sent() as i64;
    }
    with_app(|st| std::mem::take(&mut st.sent)) as i64
}
pub extern "C" fn app_status(left: P, right: P) {
    let (left, right) = (text_of(left), text_of(right));
    if tui::on() {
        return tui::status(&left, &right);
    }
    with_app(|st| st.status = Some((left, right)));
}
fn draw_status(st: &mut AppState) {
    let Some((left, right)) = st.status.take() else { return };
    let s = of(st, "status", "", "");
    let c = ink(st, &s);
    let one = |t: &str| marks::one(t, &mut |t, f| tw_in(t, f));
    let y = st.fh - 27.0;
    if st.prompt_y.is_none() {
        let b = s.back.map_or(pal(st.light).bg, col);
        push_rect(st, 2, 0.0, st.fh - 32.0, st.fw, 32.0, 0.0, b);
        st.foot = 32.0;
    }
    let ly = st.prompt_y.unwrap_or(y);
    push_marks(st, 2, (MARGIN + 10.0, ly, st.fw), &[one(&left)], c);
    let r = one(&right);
    let w: f64 = r.parts.iter().map(|p| tw_in(&p.0, p.1)).sum();
    push_marks(st, 2, (st.fw - MARGIN - w, y, w), &[r], c);
}
pub extern "C" fn app_picture(file: P, wide: f64) -> i64 {
    let file = text_of(file);
    if tui::on() {
        return tui::picture(&file, wide) as i64;
    }
    let Some(i) = crate::image::get(&file) else { return 0 };
    with_app(|st| {
        let room = slot_geom(st).2;
        let w = if wide > 0.0 { wide } else { i.w as f64 }.min(room);
        let h = w * i.h as f64 / i.w as f64;
        let r = commit_slot(st, h);
        st.pending.push((1, Cmd::Picture { x: r.x, y: r.y, w, h, file }));
    });
    1
}
pub extern "C" fn app_card() {
    if tui::on() {
        return tui::card(None);
    }
    with_app(|st| {
        let s = of(st, "card", "", "");
        card_with(st, s);
    });
}
fn card_with(st: &mut AppState, s: style::Style) {
    let floating = s.floating == Some(true);
    let gap = if floating { 0.0 } else { s.gap.unwrap_or(0.0) };
    let (sx, sy, sw) = slot_geom(st);
    let mut x = (sx + gap, (sw - 2.0 * gap).max(0.0));
    let mut y = sy + gap;
    if floating {
        let w = s.wide.unwrap_or(500.0).min(st.fw - 2.0 * MARGIN).max(0.0);
        let high = st.float.take().map_or(0.0, |f| f.h);
        x = (match s.align { Some(0) => MARGIN, Some(2) => st.fw - w - MARGIN, _ => (st.fw - w) / 2.0 }, w);
        y = ((st.fh - high) / 2.0).max(0.0);
        (st.clicked, st.mouse) = st.held;
        st.click_used = false;
    } else {
        let c = st.containers.last_mut().unwrap();
        if c.kind == Kind::Row {
            c.col += 1;
        }
        if let Some(w) = s.wide {
            x.0 += match s.align { Some(1) => (x.1 - w).max(0.0) / 2.0, Some(2) => (x.1 - w).max(0.0), _ => 0.0 };
            x.1 = w.min(x.1);
        }
    }
    let pad = s.pad.unwrap_or(0.0).max(if s.border.unwrap_or(0) != 0 { 8.0 } else { 0.0 }).min(x.1 / 3.0);
    let idx = st.pending.len();
    // The height comes at the end.
    push_panel(st, 0, Rect { x: x.0, y, w: x.1, h: 0.0 }, &s);
    st.containers.push(Ctr { kind: Kind::Card, x: x.0 + pad, y: y + pad, w: (x.1 - 2.0 * pad).max(0.0), cursor: y + pad, max_bottom: y + pad, guess: idx, col: st.pending.len(), maxh: 0.0, row_index: 0, card_cmd: idx, outer_y: y, pad, least: s.high.unwrap_or(0.0), gap, floating });
}
pub extern "C" fn app_side(w: f64) {
    if tui::on() {
        return tui::side(w);
    }
    let w = if w.is_finite() { w.clamp(0.0, 10000.0) } else { 200.0 };
    with_app(|st| {
        let (px, py, pw) = slot_geom(st);
        let sw = w.min(pw.max(0.0));
        let gap = if pw - sw >= 12.0 { 12.0 } else { 0.0 };
        let side = Ctr {
            kind: Kind::Side,
            x: px,
            y: py,
            w: sw,
            cursor: py,
            max_bottom: py,
            guess: 0,
            col: 0,
            maxh: 0.0,
            row_index: 0,
            card_cmd: 0,
            outer_y: py,
            pad: 0.0,
            least: 0.0, gap: 0.0, floating: false,
        };
        if let Some(c) = st.containers.last_mut() {
            c.x = px + sw + gap;
            c.w = (pw - sw - gap).max(0.0);
        }
        st.containers.push(side);
    });
}
pub extern "C" fn app_end() {
    if tui::on() {
        return tui::end();
    }
    with_app(|st| {
        if st.containers.len() > 1 {
            close_top(st);
        }
    });
}

/// The same parts in the terminal instead of a window.
pub extern "C" fn app_terminal(title: P) {
    tui::open(&text_of(title));
}
/// The look of a terminal in a window of its own.
pub extern "C" fn app_window(title: P, w: f64, h: f64) {
    tui::open_window(title, w, h);
}
/// These parts are made of cells.
fn need(name: &str, pos: i64) {
    if !tui::on() {
        crate::fail("R11", pos, &format!("`kui.{name}` works after `kui.terminal` or `kui.window`, not after `kui.open`"));
    }
}
fn nums(p: P) -> Vec<f64> {
    unsafe { crate::items(p) }.iter().map(|x| f64::from_bits(*x as u64)).collect()
}
fn t<'a>(p: P) -> &'a str {
    unsafe { crate::st(p) }
}
pub extern "C" fn app_columns(name: P, sizes: P, pos: i64) {
    need("columns", pos);
    tui::split(t(name), &nums(sizes), true);
}
pub extern "C" fn app_stack(name: P, sizes: P, pos: i64) {
    need("stack", pos);
    tui::split(t(name), &nums(sizes), false);
}
pub extern "C" fn app_pane(title: P, pos: i64) {
    need("pane", pos);
    tui::pane(t(title));
}
pub extern "C" fn app_menu(label: P, items: P, pos: i64) -> i64 {
    need("menu", pos);
    tui::menu(t(label), &strings_of(items))
}
pub extern "C" fn app_commands(items: P, pos: i64) -> i64 {
    need("commands", pos);
    tui::commands(&strings_of(items))
}
pub extern "C" fn app_context(name: P, items: P, pos: i64) -> i64 {
    need("context", pos);
    tui::context(t(name), &strings_of(items))
}
pub extern "C" fn app_tip(text: P, pos: i64) {
    need("tip", pos);
    tui::tip(t(text));
}
pub extern "C" fn app_key(name: P, pos: i64) -> i64 {
    need("key", pos);
    tui::key(t(name)) as i64
}
pub extern "C" fn app_focus(name: P, pos: i64) {
    need("focus", pos);
    tui::focus(t(name));
}
pub extern "C" fn app_pop(name: P, pos: i64) {
    need("pop", pos);
    tui::pop(t(name));
}
pub extern "C" fn app_palette(name: P, hint: P, items: P, pos: i64) -> i64 {
    need("palette", pos);
    // A closed one costs nothing, however long the list is.
    if tui::is_open(t(name)) { tui::palette(t(name), t(hint), &strings_of(items), true) } else { -1 }
}
pub extern "C" fn app_results(name: P, hint: P, items: P, pos: i64) -> i64 {
    need("results", pos);
    if tui::is_open(t(name)) { tui::palette(t(name), t(hint), &strings_of(items), false) } else { -1 }
}
pub extern "C" fn app_typed(name: P, pos: i64) -> P {
    need("typed", pos);
    crate::mk_str(&tui::typed_in(t(name)))
}
pub extern "C" fn app_confirm(name: P, text: P, buttons: P, pos: i64) -> i64 {
    need("confirm", pos);
    tui::question(t(name), t(text), &strings_of(buttons), None).0
}
pub extern "C" fn app_question(name: P, text: P, start: P, pos: i64) -> P {
    need("question", pos);
    tui::question(t(name), t(text), &[], Some(t(start))).1.map_or(std::ptr::null_mut(), |s| crate::mk_str(&s))
}
pub extern "C" fn app_files(names: P, at: i64, pos: i64) -> i64 {
    need("files", pos);
    tui::files(&strings_of(names), at)
}
pub extern "C" fn app_closed(pos: i64) -> i64 {
    need("closed", pos);
    tui::closed()
}
pub extern "C" fn app_quit(pos: i64) -> i64 {
    need("quit", pos);
    tui::quit() as i64
}
pub extern "C" fn app_code(name: P, text: P, lang: P, h: f64, pos: i64) -> P {
    need("code", pos);
    match tui::code(t(name), t(text), t(lang), h) {
        Some(s) => crate::mk_str(&s),
        None => {
            unsafe { crate::retain(text as i64) };
            text
        }
    }
}
pub extern "C" fn app_mark(name: P, line: i64, text: P, pos: i64) {
    need("mark", pos);
    let m = (line.max(0) as usize, t(text).to_string());
    tui::code_do(t(name), |c| c.marks.push(m));
}
pub extern "C" fn app_suggest(name: P, items: P, pos: i64) {
    need("suggest", pos);
    let v = strings_of(items);
    tui::code_do(t(name), |c| c.given = v);
}
pub extern "C" fn app_word(name: P, pos: i64) -> P {
    need("word", pos);
    crate::mk_str(&tui::code_do(t(name), |c| c.before()))
}
pub extern "C" fn app_picked(name: P, pos: i64) -> P {
    need("picked", pos);
    crate::mk_str(&tui::code_do(t(name), |c| {
        let (a, b) = c.range();
        c.between(a, b)
    }))
}
pub extern "C" fn app_insert(name: P, text: P, pos: i64) {
    need("insert", pos);
    tui::code_do(t(name), |c| {
        c.insert(t(text), false);
        c.changed = true;
    });
}
pub extern "C" fn app_line_at(name: P, pos: i64) -> i64 {
    need("line_at", pos);
    tui::code_do(t(name), |c| c.cur.0 as i64 + 1)
}
pub extern "C" fn app_gutter(name: P, pos: i64) -> i64 {
    need("gutter", pos);
    tui::code_do(t(name), |c| {
        c.edge_used = true;
        std::mem::take(&mut c.edge)
    })
}
pub extern "C" fn app_column_at(name: P, pos: i64) -> i64 {
    need("column_at", pos);
    tui::code_do(t(name), |c| c.cur.1 as i64 + 1)
}
pub extern "C" fn app_go(name: P, line: i64, column: i64, pos: i64) {
    need("go", pos);
    tui::code_do(t(name), |c| c.jump(((line - 1).max(0) as usize, (column - 1).max(0) as usize)));
}
pub extern "C" fn app_changes(name: P, old: P, new: P, lang: P, h: f64, pos: i64) {
    need("changes", pos);
    let lines = lib!(diff(old => P, new => P) -> P);
    let d: Vec<String> = unsafe { crate::items(lines) }.iter().map(|l| t(*l as P).to_string()).collect();
    crate::release_texts(lines);
    tui::changes(t(name), &d, t(lang), h);
}
pub extern "C" fn app_shell(name: P, cmd: P, h: f64, pos: i64) -> i64 {
    need("shell", pos);
    tui::shell(t(name), t(cmd), h) as i64
}
pub extern "C" fn app_stop(name: P, pos: i64) {
    need("stop", pos);
    tui::shell_stop(t(name));
}
pub extern "C" fn app_ready(name: P, pos: i64) -> i64 {
    need("ready", pos);
    tui::shell_ready(t(name)) as i64
}
pub extern "C" fn app_send(name: P, text: P, pos: i64) {
    need("send", pos);
    tui::shell_send(t(name), t(text));
}

/// A line through the values, with the largest and the smallest on the left.
pub extern "C" fn app_chart(values: P, h: f64) {
    let v: Vec<f64> = unsafe { crate::items(values) }.iter().map(|x| f64::from_bits(*x as u64)).collect();
    if tui::on() {
        return tui::chart(&v, h);
    }
    let v: Vec<f64> = v.into_iter().filter(|x| x.is_finite()).collect();
    with_app(|st| {
        let h = if h.is_finite() { h.clamp(20.0, 4000.0) } else { 100.0 };
        let r = commit_slot(st, h);
        let (p, accent) = (pal(st.light), ink(st, &of(st, "chart", "", "")));
        push_rect(st, 1, r.x, r.y, r.w, h, 6.0, p.card);
        if v.is_empty() {
            return;
        }
        let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |a, x| (a.0.min(*x), a.1.max(*x)));
        let num = |x: f64| if hi - lo > 20.0 || hi.abs() >= 1000.0 { format!("{x:.0}") } else { format!("{x:.1}") };
        let left = tw(&num(hi), 11.0, false).max(tw(&num(lo), 11.0, false)) + 18.0;
        push_text(st, 1, r.x + 8.0, r.y + 6.0, &num(hi), 11.0, p.muted, false);
        push_text(st, 1, r.x + 8.0, r.y + h - 22.0, &num(lo), 11.0, p.muted, false);
        let span = if hi > lo { hi - lo } else { 1.0 };
        let step = (r.w - left - 12.0).max(1.0) / (v.len().max(2) - 1) as f64;
        let y = |x: f64| r.y + 12.0 + (hi - x) / span * (h - 24.0);
        for (i, w) in v.windows(2).enumerate() {
            push_line(st, 1, r.x + left + i as f64 * step, y(w[0]), r.x + left + (i + 1) as f64 * step, y(w[1]), 2.0, accent);
        }
    });
}

/// Which branches are closed, by the name of the tree and the path of the branch.
static CLOSED: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

/// A list whose lines start with two spaces for every step inward. A click on a line that has
/// others under it closes or opens it.
pub extern "C" fn app_tree(name: P, lines: P, chosen: i64, h: f64) -> i64 {
    let (n, all) = (text_of(name), strings_of(lines));
    let deep: Vec<usize> = all.iter().map(|l| (l.len() - l.trim_start_matches(' ').len()) / 2).collect();
    // `+ ` before a name: a branch that is closed until somebody opens it.
    let bare = |i: usize| all[i].trim().strip_prefix("+ ").unwrap_or(all[i].trim());
    let mut path: Vec<&str> = vec![];
    let ids: Vec<String> = (0..all.len())
        .map(|i| {
            path.truncate(deep[i]);
            path.push(bare(i).split('\t').next().unwrap_or(""));
            format!("{n}\t{}", path.join("\t"))
        })
        .collect();
    let mut g = CLOSED.lock().unwrap();
    let closed = g.get_or_insert_default();
    for i in (0..all.len()).filter(|i| all[*i].trim_start().starts_with("+ ")) {
        // Its number in the set tells that it was seen before.
        if closed.insert(format!("+{}", ids[i])) {
            closed.insert(ids[i].clone());
        }
    }
    // When another line is chosen, the branches around it open.
    let now = usize::try_from(chosen).ok().and_then(|i| ids.get(i)).map_or("", |x| x);
    let mark = format!("={n}\t");
    if !closed.contains(&format!("{mark}{now}")) {
        closed.retain(|x| !x.starts_with(&mark));
        closed.insert(format!("{mark}{now}"));
        let around: Vec<String> = now.match_indices('\t').skip(1).map(|(i, _)| now[..i].to_string()).collect();
        around.iter().for_each(|x| _ = closed.remove(x));
    }
    let parent = |i: usize| deep.get(i + 1).is_some_and(|d| *d > deep[i]);
    let (mut seen, mut items, mut skip) = (vec![], vec![], usize::MAX);
    for i in 0..all.len() {
        if deep[i] > skip {
            continue;
        }
        let shut = parent(i) && closed.contains(&ids[i]);
        skip = if shut { deep[i] } else { usize::MAX };
        items.push(format!("{}{} {}", "  ".repeat(deep[i]), if !parent(i) { " " } else if shut { "▸" } else { "▾" }, bare(i)));
        seen.push(i);
    }
    // A chosen line in a closed branch gives its place to the branch.
    let at = seen.iter().rposition(|i| *i as i64 <= chosen).map_or(-1, |i| i as i64);
    tui::hit();
    let new = if tui::on() { tui::list(&n, &items, at, h) } else { with_app(|st| list_widget(st, &n, &items, at, h)) };
    let Some(i) = usize::try_from(new).ok().and_then(|i| seen.get(i).copied()) else { return chosen };
    if tui::hit() && parent(i) && !closed.remove(&ids[i]) {
        closed.insert(ids[i].clone());
    }
    if new == at { chosen } else { i as i64 }
}
