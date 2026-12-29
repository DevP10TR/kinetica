//! Parts for bigger programs, such as an editor: panels with borders that move, a field for code,
//! menus, windows with a search, tabs that close, a terminal.

use super::code::Code;
use super::vt::Vt;
use super::*;
/// Programs with a terminal of their own: `library/process.kin`.
mod pr {
    use crate::{P, mk_str, release_str, st};
    fn with<T>(t: &str, f: impl FnOnce(P) -> T) -> T {
        let p = mk_str(t);
        let r = f(p);
        unsafe { release_str(p) };
        r
    }
    pub fn begin(cmd: &str, cols: i64, rows: i64) -> i64 {
        with(cmd, |c| lib!(process_begin(c => P, cols => i64, rows => i64) -> i64))
    }
    pub fn process_resize(id: i64, cols: i64, rows: i64) {
        lib!(process_resize(id => i64, cols => i64, rows => i64) -> ())
    }
    pub fn process_running(id: i64) -> i64 {
        lib!(process_running(id => i64) -> i64)
    }
    pub fn process_stop(id: i64) {
        lib!(process_stop(id => i64) -> ())
    }
    pub fn text(id: i64) -> String {
        let p = lib!(process_read(id => i64) -> P);
        let t = unsafe { st(p) }.to_string();
        unsafe { release_str(p) };
        t
    }
    pub fn send(id: i64, t: &str) {
        with(t, |t| lib!(process_write(id => i64, t => P) -> ()))
    }
}

/// Something that is open above everything: a menu, a search, a question. It gets all keys and clicks.
#[derive(Default, Clone)]
pub struct Pop {
    name: String,
    text: Vec<char>,
    sel: usize,
    top: usize,
    at: (i64, i64),
    keys: Vec<String>,
    click: Option<(i64, i64)>,
    mouse: (i64, i64),
    moved: bool,
    wheel: i64,
    seen: bool,
    old: bool,
}
pub type Late = Box<dyn FnOnce(&mut State, &mut Screen, &Look) + Send>;
pub struct Split {
    /// Next to each other, or one above another.
    across: bool,
    r: Rect,
    sizes: Vec<i64>,
    at: usize,
}
/// What a panel puts aside until its end.
pub struct Kept {
    id: String,
    pub r: Rect,
    clip: (i64, i64, i64, i64),
    scroll: i64,
    click: Option<(i64, i64)>,
    mouse: (i64, i64),
    wheel: i64,
    order: usize,
}
pub struct Shell {
    /// It has said that the program ended.
    told: bool,
    /// When the last text came.
    heard: std::time::Instant,
    vt: Vt,
    id: i64,
    /// How many lines up somebody reads.
    up: i64,
    from: Option<(i64, i64)>,
    to: (i64, i64),
}

impl State {
    /// Before the keys and clicks of a frame go to the parts.
    pub fn pop_first(&mut self, c: &Screen) {
        if self.pop.as_ref().is_some_and(|p| p.old && !p.seen) {
            self.pop = None;
        }
        if let Some(p) = &mut self.pop {
            p.keys = std::mem::take(&mut self.keys);
            p.click = (c.clicked || c.right).then_some(c.mouse);
            p.moved = p.mouse != c.mouse;
            p.mouse = c.mouse;
            p.wheel = std::mem::take(&mut self.wheel);
            (p.seen, p.old) = (false, true);
            self.click = None;
            self.mouse.1 = -1000;
        }
    }
    fn open(&mut self, name: &str, at: (i64, i64)) {
        self.pop = Some(Pop { name: name.into(), at, seen: true, ..Default::default() });
    }
    fn is_open(&self, name: &str) -> bool {
        self.pop.as_ref().is_some_and(|p| p.name == name)
    }
    /// The open thing with this name, to work with it. It is closed unless it is put back.
    fn popped(&mut self, name: &str) -> Option<Pop> {
        if !self.is_open(name) {
            return None;
        }
        let mut p = self.pop.take()?;
        p.seen = true;
        Some(p)
    }
    /// The bottom of the room for parts here, as a line of the page.
    pub fn bottom(&self, c: &Screen) -> i64 {
        match self.kept.last() {
            Some(k) => k.r.y + k.r.h,
            None => c.h - self.foot - (!self.full) as i64 + if self.full { 0 } else { self.scroll },
        }
    }
    /// Lines for a list: `h` in points, or 0 for all that is left.
    pub fn lines(&self, c: &Screen, h: f64, less: i64) -> i64 {
        if h > 0.0 { lines_of(h) } else { (self.bottom(c) - self.boxes.last().unwrap().at - less).max(2) }
    }
    /// Room for a part that goes to the edges of its panel.
    pub fn rest(&mut self, c: &Screen, h: f64) -> Rect {
        let h = if h > 0.0 { lines_of(h) } else { (self.bottom(c) - self.boxes.last().unwrap().at).max(1) };
        let mut r = self.room(h, None);
        if self.boxes.last().unwrap().kind == Kind::Pane {
            (r.x, r.w) = self.kept.last().map_or((r.x, r.w), |k| (k.r.x, k.r.w));
        }
        self.last = Rect { y: r.y - self.scroll, ..r };
        r
    }
    /// The name of the panel under a part; two panels may have fields with one name.
    fn has_focus(&mut self, id: &str, r: Rect) -> bool {
        let click = self.click;
        let f = self.part(id.into(), r);
        self.click = click;
        f && self.pop.is_none()
    }
}
fn screen_rect(s: &State, r: Rect) -> Rect {
    Rect { y: r.y - s.scroll, ..r }
}

// ---- panels ----

impl Split {
    /// The room for the next panel, and its number.
    fn next(&mut self) -> (Rect, usize) {
        let i = self.at.min(self.sizes.len() - 1);
        self.at += 1;
        let from = self.sizes[..i].iter().sum::<i64>() + i as i64;
        (if self.across { Rect { x: self.r.x + from, w: self.sizes[i], ..self.r } } else { Rect { y: self.r.y + from, h: self.sizes[i], ..self.r } }, i)
    }
}
pub fn split(name: &str, sizes: &[f64], across: bool) {
    with(|s, c, l| {
        let n = sizes.len().max(1);
        let b = s.boxes.last().unwrap();
        let r = match (b.kind, s.kept.last()) {
            (Kind::Page, _) => {
                let y = if b.at == b.top { s.head } else { b.at };
                s.full = true;
                // `pad` of the page is empty room around all panels.
                let pad = s.style("page", "", "").pad.unwrap_or(0.0);
                let (px, py) = (cells(pad, 10.0), cells(pad, 20.0));
                Rect { x: px, y: y + py, w: c.w - 2 * px, h: c.h - (s.foot - (s.foot > 1) as i64).max(0) - y - py }
            }
            // Panels inside of panels, without a panel around them.
            (Kind::Split, _) if !s.split.is_empty() => s.split.last_mut().unwrap().next().0,
            (Kind::Pane, Some(k)) => Rect { x: k.r.x, y: b.at, w: k.r.w, h: k.r.y + k.r.h - b.at },
            _ => Rect { x: b.x, y: b.at, w: b.w, h: s.bottom(c) - b.at },
        };
        let r = Rect { w: r.w.max(1), h: r.h.max(1), ..r };
        let one = if across { 10.0 } else { 20.0 };
        let id = format!("{name}/{n}");
        let mine = s.splits.entry(id.clone()).or_insert_with(|| sizes.iter().map(|x| cells(x.abs(), one)).collect()).clone();
        let mut mine = if mine.len() == n { mine } else { vec![0; n] };
        let total = (if across { r.w } else { r.h } - n as i64 + 1).max(n as i64);
        let solve = |mine: &[i64]| -> Vec<i64> {
            let free = mine.iter().filter(|x| **x == 0).count() as i64;
            let mut v: Vec<i64> = mine.to_vec();
            // Panels with a size give way before those without one vanish.
            let need = free * 4.min(total / n as i64);
            while v.iter().sum::<i64>() > (total - need).max(n as i64) {
                let m = v.iter_mut().max().unwrap();
                *m -= 1;
            }
            let mut left = total - v.iter().sum::<i64>();
            let mut k = free;
            for (x, m) in v.iter_mut().zip(mine) {
                if *m == 0 {
                    *x = left / k;
                    left -= *x;
                    k -= 1;
                }
            }
            if free == 0 {
                *v.last_mut().unwrap() += left;
            }
            v
        };
        let mut v = solve(&mine);
        // The borders: a click takes one of them, and it goes with the mouse.
        let (lo, mouse) = if across { (r.x, s.mouse.0) } else { (r.y, s.mouse.1) };
        let mut at = lo;
        let mut over = usize::MAX;
        for i in 0..n - 1 {
            at += v[i];
            let line = if across { Rect { x: at, w: 1, ..r } } else { Rect { y: at, h: 1, ..r } };
            at += 1;
            // A panel with a size below 0 keeps it.
            if sizes[i] < 0.0 {
                continue;
            }
            if s.clicked(line) {
                s.drag = Some((id.clone(), i));
            }
            if s.over(line) || s.drag.as_ref().is_some_and(|d| d.0 == id && d.1 == i) {
                over = i;
                s.border = if across { 1 } else { 2 };
            }
        }
        if !s.down {
            s.drag = None;
        }
        if let Some((d, i)) = s.drag.clone()
            && d == id
            && s.mouse.1 > -900
        {
            let start = lo + v[..i].iter().sum::<i64>() + i as i64;
            let both = v[i] + v[i + 1];
            let one = (mouse - start).clamp(1, (both - 1).max(1));
            if mine[i] != 0 {
                mine[i] = one;
            }
            if mine[i + 1] != 0 {
                mine[i + 1] = both - one;
            }
            if mine[i] == 0 && mine[i + 1] == 0 {
                mine[i] = one;
            }
            v = solve(&mine);
        }
        s.splits.insert(id, mine);
        let mut at = lo;
        for i in 0..n - 1 {
            at += v[i];
            let look = s.style("split", name, if over == i { "over" } else { "" });
            let k = ink(&look, &l);
            // A hidden border is an empty gap until the mouse is on it.
            if look.hidden == Some(true) && over != i {
            } else if let Some(b) = look.back {
                // A fine line at the edge; the rest of the gap belongs to the panels.
                let line = if across { Rect { x: at, w: 1, ..r } } else { Rect { y: at, h: 1, ..r } };
                area(s, c, line, st(l.text, b));
                if across {
                    (0..r.h).for_each(|y| put(s, c, at, r.y + y, if over == i { "▐" } else { "▕" }, 1, k));
                } else {
                    put(s, c, r.x, at, &(if over == i { "▀" } else { "▔" }).repeat(r.w as usize), r.w, k);
                }
            } else if across {
                (0..r.h).for_each(|y| put(s, c, at, r.y + y, "│", 1, k));
            } else {
                put(s, c, r.x, at, &"─".repeat(r.w as usize), r.w, k);
            }
            at += 1;
        }
        let b = s.boxes.last_mut().unwrap();
        b.at = r.y + r.h;
        let one = Box_ { kind: Kind::Split, x: r.x, y: r.y, w: r.w, at: r.y + r.h, n: 0, wide: vec![], col: 0, high: 0, top: r.y, seq: 0, pad: (0, 0), least: 0, gap: (0, 0), floating: false };
        s.boxes.push(one);
        s.split.push(Split { across, r, sizes: v, at: 0 });
    });
}
pub fn pane(title: &str) {
    with(|s, c, l| {
        let in_split = s.boxes.last().unwrap().kind == Kind::Split;
        let (r, n) = match s.split.last_mut().filter(|_| in_split) {
            Some(p) => p.next(),
            None => {
                let b = s.boxes.last().unwrap();
                let r = Rect { x: b.x, y: b.at, w: b.w, h: (s.bottom(c) - b.at).max(1) };
                s.boxes.last_mut().unwrap().at = r.y + r.h;
                (r, 0)
            }
        };
        let r = screen_rect(s, r);
        let id = format!("{}/{}/{n}/{title}", s.kept.last().map_or("", |k| &k.id), s.split.len());
        let look = s.style("pane", title, "");
        let raw = |p: (i64, i64)| (p.0, p.1 - s.scroll);
        let (click, mouse) = (s.click.map(raw), raw(s.mouse));
        let old = c.clip;
        let mut kept = Kept { id, r, clip: old, scroll: s.scroll, click: s.click, mouse: s.mouse, wheel: s.wheel, order: s.order.len() };
        c.clip = (old.0.max(r.x), old.1.max(r.y), old.2.min(r.x + r.w), old.3.min(r.y + r.h));
        s.scroll = 0;
        if look.back.is_some() || look.border.is_some_and(|b| b != 0) {
            panel(s, c, r, &look, false, "", &l);
        }
        let edge = look.border.is_some_and(|b| b != 0) as i64;
        let mut inner = Rect { x: r.x + edge, y: r.y + edge, w: (r.w - 2 * edge).max(1), h: (r.h - 2 * edge).max(1) };
        // Empty room inside of the panel, also around its title and its tabs.
        if let Some(p) = look.pad {
            let (x, y) = (cells(p, 10.0).min((inner.w - 1) / 2), cells(p, 20.0).min((inner.h - 1) / 2));
            inner = Rect { x: inner.x + x, y: inner.y + y, w: inner.w - 2 * x, h: inner.h - 2 * y };
            c.clip = (c.clip.0.max(inner.x), c.clip.1.max(inner.y), c.clip.2.min(inner.x + inner.w), c.clip.3.min(inner.y + inner.h));
        }
        if !title.is_empty() {
            let k = s.style("pane", title, "head");
            if let Some(b) = k.back {
                area(s, c, Rect { h: 1, ..inner }, st(l.text, b));
            }
            let one = look.pad.is_none() as i64;
            put(s, c, inner.x + one, inner.y, title, inner.w - 2 * one, ink(&k, &l));
            inner.y += 1;
            inner.h = (inner.h - 1).max(1);
            c.clip.1 = c.clip.1.max(inner.y);
        }
        // Only what is in the panel gets clicks, the mouse and the wheel.
        let within = |p: (i64, i64)| inner.has(Some(p));
        s.scroll = s.pane_scroll.get(&kept.id).copied().unwrap_or(0);
        s.click = click.filter(|p| within(*p)).map(|p| (p.0, p.1 + s.scroll));
        if click.is_some_and(|p| r.has(Some(p))) {
            kept.click = None;
        }
        s.mouse = if within(mouse) { (mouse.0, mouse.1 + s.scroll) } else { (mouse.0, -1000) };
        if !within(mouse) {
            s.wheel = 0;
        } else {
            kept.wheel = 0;
        }
        kept.r = inner;
        s.kept.push(kept);
        let pad = if look.pad.is_some() { (0, 0) } else { (1, 0) };
        s.boxes.push(Box_ { kind: Kind::Pane, x: inner.x + pad.0, y: inner.y + pad.1, w: (inner.w - 2 * pad.0).max(1), at: inner.y + pad.1, n: 0, wide: vec![], col: 0, high: 0, top: inner.y, seq: 0, pad, least: 0, gap: (0, 0), floating: false });
    });
}
/// The end of a panel: it scrolls when there is more in it than it can show.
pub fn pane_end(s: &mut State, c: &mut Screen, l: &Look, end: i64) {
    let Some(k) = s.kept.pop() else { return };
    let high = end - k.r.y;
    let most = (high - k.r.h).max(0);
    s.scroll += s.wheel * 3;
    if s.follow
        && let Some((_, r)) = s.order[k.order.min(s.order.len())..].iter().find(|x| x.0 == s.focus)
    {
        s.scroll = s.scroll.min(r.y - k.r.y).max(r.y + r.h.min(k.r.h) - k.r.y - k.r.h);
        s.follow = false;
    }
    s.scroll = s.scroll.clamp(0, most);
    if most > 0 {
        let size = (k.r.h * k.r.h / high).max(1);
        let top = k.r.y + s.scroll * (k.r.h - size) / most;
        let look = ink(&s.style("scroll", "", ""), l);
        for y in 0..size {
            c.put(k.r.x + k.r.w - 1, top + y, '▐', look);
        }
    }
    s.pane_scroll.insert(k.id, s.scroll);
    c.clip = k.clip;
    (s.scroll, s.click, s.mouse, s.wheel) = (k.scroll, k.click, k.mouse, k.wheel);
}

// ---- menus, searches and questions ----

/// `Save  ctrl+s` is a name and its keys.
fn halves(t: &str) -> (&str, &str) {
    t.split_once("  ").map_or((t, ""), |(a, b)| (a, b.trim()))
}
fn is_key(k: &str) -> bool {
    k.contains('+') || k.starts_with('f') && k.len() < 4 && k[1..].parse::<u8>().is_ok()
}
/// An open list with its corner at a place. Gives the number of the chosen line, or -1.
fn drop_list(s: &mut State, c: &Screen, name: &str, items: &[String], at: (i64, i64)) -> i64 {
    let Some(mut p) = s.popped(name) else { return -1 };
    let n = items.len();
    let left = items.iter().map(|t| screen::width(halves(t).0)).max().unwrap_or(0);
    let right = items.iter().map(|t| screen::width(halves(t).1)).max().unwrap_or(0);
    let w = (left + right + if right > 0 { 7 } else { 4 }).min(c.w);
    let r = Rect { x: at.0.min(c.w - w).max(0), y: at.1.min(c.h - n as i64).max(0), w, h: n as i64 };
    let line = |i: usize| items.get(i).is_some_and(|t| t == "-");
    if line(p.sel) {
        p.sel += 1;
    }
    if p.moved && r.has(Some(p.mouse)) && !line((p.mouse.1 - r.y) as usize) {
        p.sel = (p.mouse.1 - r.y) as usize;
    }
    let mut hit = -1;
    let mut stay = n > 0;
    for k in std::mem::take(&mut p.keys) {
        match k.as_str() {
            "down" | "up" if n > 0 => loop {
                p.sel = (p.sel + if k == "down" { 1 } else { n - 1 }) % n;
                if !line(p.sel) || items.iter().all(|t| t == "-") {
                    break;
                }
            },
            "enter" | " " => hit = p.sel as i64,
            "esc" => stay = false,
            "left" | "right" if name.starts_with("menu:") && !s.menus.is_empty() => {
                let n = s.menus.len();
                let i = s.menus.iter().position(|m| m == name).unwrap_or(0);
                let to = s.menus[(i + if k == "right" { 1 } else { n - 1 }) % n].clone();
                s.open(&to, (0, 0));
                return -1;
            }
            _ => {}
        }
    }
    if let Some(q) = p.click {
        if !r.has(Some(q)) {
            stay = false;
        } else if !line((q.1 - r.y) as usize) {
            hit = q.1 - r.y;
        }
    }
    if hit >= 0 || !stay {
        return hit;
    }
    let (items, sel) = (items.to_vec(), p.sel);
    s.pop = Some(p);
    s.over.push(Box::new(move |s, c, l| {
        let look = s.style("menu", "", "");
        c.fill(r.x, r.y, r.w, r.h, st(l.text, look.back.unwrap_or(l.pane)));
        for (i, t) in items.iter().enumerate() {
            let y = r.y + i as i64;
            if t == "-" {
                c.text(r.x, y, &"─".repeat(r.w as usize), ink(&s.style("line", "", ""), l));
                continue;
            }
            let x = s.style("menu", "", if i == sel { "chosen" } else { "" });
            if i == sel {
                c.fill(r.x, y, r.w, 1, st(l.text, x.back.unwrap_or(l.pane)));
            }
            let (a, b) = halves(t);
            let k = ink(&x, l);
            c.text(r.x + 2, y, &cut(a, r.w - 3), k);
            c.text(r.x + r.w - 2 - screen::width(b), y, b, if i == sel { k } else { st(l.weak, KEEP) });
        }
    }));
    -1
}
/// The line whose keys were pressed, as in `Save  ctrl+s`.
fn by_keys(s: &mut State, items: &[String]) -> Option<i64> {
    if s.pop.is_some() {
        return None;
    }
    items.iter().position(|t| {
        let k = halves(t).1.to_lowercase();
        is_key(&k) && s.take(&[&k])
    }).map(|i| i as i64)
}
/// A button that opens a list under it.
pub fn menu(label: &str, items: &[String]) -> i64 {
    with(|s, c, l| {
        let id = format!("menu:{label}");
        let t = format!("{label} ▾");
        let r = s.room(1, Some(screen::width(&t) + 2));
        s.menus_now.push(id.clone());
        if let Some(i) = by_keys(s, items) {
            return i;
        }
        let here = s.last;
        let over = here.has(Some(c.mouse));
        let was = s.is_open(&id);
        let other = s.pop.as_ref().is_some_and(|p| p.name.starts_with("menu:"));
        let hit = s.clicked(r);
        if over && c.clicked && was {
            s.pop = None;
        } else if hit && s.pop.is_none() || over && !was && other {
            s.open(&id, (0, 0));
        }
        let open = s.is_open(&id);
        let x = s.style("menu", label, if open || over { "chosen" } else { "" });
        if open || over {
            area(s, c, r, st(l.text, x.back.unwrap_or(l.pane)));
        }
        put(s, c, r.x + 1, r.y, &t, r.w - 1, ink(&x, &l));
        drop_list(s, c, &id, items, (here.x, here.y + 1))
    })
}
/// All that a program can do: the keys of the lines work, and ctrl+k opens a search in them.
pub fn commands(items: &[String]) -> i64 {
    let hit = with(|s, _, _| {
        if s.pop.is_none() && s.take(&["ctrl+k"]) {
            s.open("commands", (0, 0));
        }
        by_keys(s, items)
    });
    hit.unwrap_or_else(|| palette("commands", "What to do?", items, true))
}
/// A menu for the part before it, after a click with the right button.
pub fn context(name: &str, items: &[String]) -> i64 {
    with(|s, c, _| {
        let id = format!("context:{name}");
        if c.right && s.last.has(Some(c.mouse)) && s.pop.is_none() {
            s.open(&id, c.mouse);
        }
        let at = s.pop.as_ref().map_or((0, 0), |p| p.at);
        drop_list(s, c, &id, items, at)
    })
}
/// A few words about the part before it, when the mouse rests there.
pub fn tip(t: &str) {
    with(|s, c, _| {
        if !s.last.has(Some(c.mouse)) || s.pop.is_some() {
            if s.tip.0 == s.last {
                s.tip.1 = c.time();
            }
            return;
        }
        if s.tip.0 != s.last || c.clicked {
            s.tip = (s.last, c.time());
        }
        if c.time() - s.tip.1 < 400.0 {
            return;
        }
        let v = wrap(t, 50.min(c.w - 4));
        let w = v.iter().map(|x| screen::width(x)).max().unwrap_or(0) + 2;
        let (x, h) = (c.mouse.0.min(c.w - w).max(0), v.len() as i64);
        let y = if c.mouse.1 + 1 + h > c.h { c.mouse.1 - h } else { c.mouse.1 + 1 };
        s.over.push(Box::new(move |s, c, l| {
            let k = s.style("tip", "", "");
            c.fill(x, y, w, h, st(l.text, k.back.unwrap_or(l.pane)));
            v.iter().enumerate().for_each(|(i, t)| c.text(x + 1, y + i as i64, t, ink(&k, l)));
        }));
    });
}
pub fn key(name: &str) -> bool {
    with(|s, _, _| s.pop.is_none() && s.take(&[&name.to_lowercase()]))
}
pub fn pop(name: &str) {
    with(|s, _, _| s.open(name, (0, 0)));
}
pub fn is_open(name: &str) -> bool {
    with(|s, _, _| s.is_open(name))
}
pub fn typed_in(name: &str) -> String {
    with(|s, _, _| s.pop.as_ref().filter(|p| p.name == name).map_or(String::new(), |p| p.text.iter().collect()))
}
pub fn focus(name: &str) {
    with(|s, _, _| {
        match s.before.iter().chain(&s.order).find(|x| x.0[2..] == *name) {
            Some(x) => {
                s.focus = x.0.clone();
                s.want.clear();
            }
            None => s.want = name.into(),
        }
        s.follow = true;
    });
}

/// How well `q` fits in `t`; the letters have to come in this order.
fn fits(q: &[char], t: &str) -> Option<i64> {
    let l: Vec<char> = t.chars().map(|c| c.to_lowercase().next().unwrap()).collect();
    if q.is_empty() {
        return Some(0);
    }
    // A whole piece is better than single letters.
    let sum = |at: usize| 200 - (at.min(100) as i64) - (l.len().min(200) / 4) as i64;
    if let Some(i) = l.windows(q.len()).position(|w| w == q) {
        let edge = i == 0 || !l[i - 1].is_alphanumeric();
        return Some(sum(i) + 300 + 200 * edge as i64);
    }
    let (mut i, mut last, mut points) = (0, usize::MAX, 0);
    for (k, c) in l.iter().enumerate() {
        if i < q.len() && *c == q[i] {
            points += if last.wrapping_add(1) == k { 15 } else if k == 0 || !l[k - 1].is_alphanumeric() { 12 } else { 0 };
            last = k;
            i += 1;
        }
    }
    (i == q.len()).then(|| points + sum(0))
}
/// The lines that fit, best first.
fn filter(q: &str, items: &[String]) -> Vec<usize> {
    let words: Vec<Vec<char>> = q.to_lowercase().split_whitespace().map(|w| w.chars().collect()).collect();
    let mut v: Vec<(i64, usize)> = items.iter().enumerate().filter_map(|(i, t)| Some((words.iter().map(|w| fits(w, t)).sum::<Option<i64>>()?, i))).collect();
    v.sort_by_key(|x| (-x.0, x.1));
    v.into_iter().map(|x| x.1).collect()
}
/// A window with a field and a list. Gives the number of the chosen line, else -1.
pub fn palette(name: &str, hint: &str, items: &[String], search: bool) -> i64 {
    with(|s, c, _| {
        let Some(mut p) = s.popped(name) else { return -1 };
        let id = format!("p:{name}");
        let old = p.text.clone();
        if p.text.is_empty() {
            s.cursors.remove(&id);
        }
        s.keys = std::mem::take(&mut p.keys);
        let at = edit(s, &id, &mut p.text, false);
        let keys = std::mem::take(&mut s.keys);
        if p.text != old {
            (p.sel, p.top) = (0, 0);
        }
        let q: String = p.text.iter().collect();
        let list = if search { filter(&q, items) } else { (0..items.len()).collect() };
        let n = list.len();
        let rows = n.min(14).min((c.h - 7).max(1) as usize);
        let w = 80.min(c.w - 4);
        let r = Rect { x: (c.w - w) / 2, y: 2.min(c.h / 6), w, h: rows.max(1) as i64 + 4 };
        let body = Rect { y: r.y + 3, h: rows as i64, ..r };
        p.sel = p.sel.min(n.max(1) - 1);
        let mut stay = true;
        let mut hit = false;
        for k in keys {
            match k.as_str() {
                "down" if n > 0 => p.sel = (p.sel + 1) % n,
                "up" if n > 0 => p.sel = (p.sel + n - 1) % n,
                "pagedown" => p.sel = (p.sel + rows).min(n.max(1) - 1),
                "pageup" => p.sel = p.sel.saturating_sub(rows),
                "enter" => hit = n > 0,
                "esc" => stay = false,
                _ => {}
            }
        }
        if p.wheel != 0 {
            p.top = (p.top as i64 + p.wheel * 3).clamp(0, (n - rows) as i64) as usize;
            p.sel = p.sel.clamp(p.top, p.top + rows.max(1) - 1);
        }
        p.top = p.top.min(p.sel).max((p.sel + 1).saturating_sub(rows));
        if p.moved && body.has(Some(p.mouse)) {
            p.sel = p.top + (p.mouse.1 - body.y) as usize;
        }
        if let Some(q) = p.click {
            if body.has(Some(q)) {
                p.sel = p.top + (q.1 - body.y) as usize;
                hit = true;
            } else if !r.has(Some(q)) {
                stay = false;
            }
        }
        if hit || !stay {
            return if hit { list[p.sel] as i64 } else { -1 };
        }
        let shown: Vec<(bool, String)> = (p.top..p.top + rows).map(|i| (i == p.sel, items[list[i]].clone())).collect();
        let (text, hint) = (p.text.clone(), hint.to_string());
        let count = if n > rows { format!("{} of {n}", p.sel + 1) } else { String::new() };
        s.pop = Some(p);
        s.over.push(Box::new(move |s, c, l| {
            let look = s.style("palette", "", "");
            panel(s, c, r, &look, false, "", l);
            put(s, c, r.x + r.w - 2 - screen::width(&count), r.y + 1, &count, 20, st(l.weak, KEEP));
            if text.is_empty() {
                put(s, c, r.x + 2, r.y + 1, &hint, r.w - 4, st(l.weak, KEEP));
                let first: String = hint.chars().next().unwrap_or(' ').to_string();
                put(s, c, r.x + 2, r.y + 1, &first, 2, st(l.page, l.text));
            } else {
                typed(s, c, (r.x + 2, r.y + 1, r.w - 16), &text, Some(at), l);
            }
            put(s, c, r.x + 1, r.y + 2, &"─".repeat(r.w as usize - 2), r.w, ink(&s.style("line", "", ""), l));
            if shown.is_empty() {
                put(s, c, r.x + 2, r.y + 3, "nothing found", r.w - 4, st(l.weak, KEEP));
            }
            for (i, (chosen, t)) in shown.iter().enumerate() {
                let y = body.y + i as i64;
                let x = s.style("menu", "", if *chosen { "chosen" } else { "" });
                if *chosen {
                    area(s, c, Rect { x: r.x + 1, y, w: r.w - 2, h: 1 }, st(l.text, x.back.unwrap_or(l.pane)));
                }
                let (a, b) = halves(t);
                let k = ink(&x, l);
                // A short text on the right is always whole.
                let right = Some(screen::width(b) + 2).filter(|w| *w > 2 && *w <= r.w / 2).unwrap_or(0);
                put(s, c, r.x + 2, y, a, r.w - 4 - right, k);
                let room = (r.w - 6 - screen::width(a)).max(right - 2);
                if room > 3 && !b.is_empty() {
                    let b = cut(b, room);
                    put(s, c, r.x + r.w - 2 - screen::width(&b), y, &b, room, if *chosen { k } else { st(l.weak, KEEP) });
                }
            }
        }));
        -1
    })
}
/// A question with buttons, or with a field when there are none. Gives the button, or the text after enter.
pub fn question(name: &str, t: &str, buttons: &[String], start: Option<&str>) -> (i64, Option<String>) {
    with(|s, c, _| {
        let Some(mut p) = s.popped(name) else { return (-1, None) };
        let id = format!("p:{name}");
        let w = 60.min(c.w - 4);
        let v = wrap(t, w - 6);
        let r = Rect { x: (c.w - w) / 2, y: ((c.h - v.len() as i64 - 5) / 3).max(0), w, h: v.len() as i64 + 5 };
        let line = r.y + r.h - 2;
        let mut stay = !p.click.is_some_and(|q| !r.has(Some(q)));
        let mut done = false;
        let mut at = 0;
        let mut spots = vec![];
        if let Some(start) = start {
            if p.keys.is_empty() && !s.cursors.contains_key(&id) || p.text.is_empty() && !p.moved && p.top == 0 {
                p.text = start.chars().collect();
                s.cursors.insert(id.clone(), usize::MAX);
            }
            p.top = 1;
            s.keys = std::mem::take(&mut p.keys);
            at = edit(s, &id, &mut p.text, false);
            for k in std::mem::take(&mut s.keys) {
                done |= k == "enter";
                stay &= k != "esc";
            }
        } else {
            let n = buttons.len().max(1);
            let mut x = r.x + r.w - 2 - buttons.iter().map(|b| screen::width(b) + 5).sum::<i64>();
            for b in buttons {
                spots.push(Rect { x, y: line, w: screen::width(b) + 4, h: 1 });
                x += screen::width(b) + 5;
            }
            for k in std::mem::take(&mut p.keys) {
                match k.as_str() {
                    "left" | "shift+tab" => p.sel = (p.sel + n - 1) % n,
                    "right" | "tab" => p.sel = (p.sel + 1) % n,
                    "enter" | " " => done = true,
                    "esc" => stay = false,
                    _ => {}
                }
            }
            if let Some(i) = spots.iter().position(|r| r.has(Some(p.mouse))).filter(|_| p.moved || p.click.is_some()) {
                p.sel = i;
                done |= p.click.is_some();
            }
        }
        let text: String = p.text.iter().collect();
        if done || !stay {
            s.cursors.remove(&id);
            return if done { (p.sel as i64, Some(text)) } else { (-1, None) };
        }
        let (letters, sel, buttons) = (p.text.clone(), p.sel, buttons.to_vec());
        let field = start.is_some();
        s.pop = Some(p);
        s.over.push(Box::new(move |s, c, l| {
            panel(s, c, r, &s.style("palette", "", ""), false, "", l);
            v.iter().enumerate().for_each(|(i, t)| put(s, c, r.x + 3, r.y + 1 + i as i64, t, r.w - 6, st(l.text, KEEP)));
            if field {
                let x = s.style("input", "", "focus");
                area(s, c, Rect { x: r.x + 3, y: line, w: r.w - 6, h: 1 }, st(l.text, x.back.unwrap_or(l.page)));
                typed(s, c, (r.x + 4, line, r.w - 8), &letters, Some(at), l);
            }
            for (i, (b, r)) in buttons.iter().zip(&spots).enumerate() {
                let x = s.style("button", b, if i == sel { "focus" } else { "" });
                area(s, c, *r, st(l.text, x.back.unwrap_or(l.pane)));
                put(s, c, r.x + 2, r.y, b, r.w, ink(&x, l));
            }
        }));
        (-1, None)
    })
}

// ---- tabs that close ----

pub fn files(names: &[String], at: i64) -> i64 {
    with(|s, c, l| {
        s.closed = -1;
        // Round tabs are as high as buttons, with a gap between them; flat ones with `high 40` as well.
        let look = s.style("tab", "", "");
        let round = look.round.is_some_and(|r| r >= 1.0);
        let flat = !round && look.high.is_some_and(|h| h >= 40.0);
        let (low, gap) = ((round || flat) as i64, round as i64);
        let mut r = s.room(1 + 2 * low, None);
        if s.boxes.last().unwrap().kind == Kind::Pane {
            (r.x, r.w) = s.kept.last().map_or((r.x, r.w), |k| (k.r.x, k.r.w));
        }
        let mut whole = r;
        if flat && let Some(k) = s.kept.last() {
            // The strip goes over the whole panel, also behind what follows in the row.
            whole = Rect { x: k.r.x, w: k.r.w, ..r };
            (r.x, r.w) = (whole.x, r.w + r.x - whole.x);
        }
        s.last = screen_rect(s, r);
        let n = names.len() as i64;
        let mut at = if n == 0 { 0 } else { at.clamp(0, n - 1) };
        let back = s.style("tabs", "", "").back;
        let line = s.style("split", "", "").color.unwrap_or(l.edge);
        let page = s.style("tab", "", "chosen").back.unwrap_or(l.page);
        if flat {
            let strip = back.unwrap_or(l.page);
            area(s, c, Rect { h: 2, ..whole }, st(l.text, strip));
            area(s, c, Rect { y: r.y + 2, h: 1, ..whole }, st(l.text, page));
            c.bands((whole.x, r.y + 2 - s.scroll, whole.w), &[(9, Some(strip)), (1, Some(line))], None, ('▀', strip));
        } else {
            area(s, c, r, st(l.text, back.unwrap_or(KEEP)));
        }
        if n > 1 {
            at = (at + s.take(&["ctrl+pagedown", "ctrl+tab"]) as i64 + (n - 1) * s.take(&["ctrl+pageup", "ctrl+shift+tab"]) as i64) % n;
        }
        // A dot at the end: this file is not saved.
        let bare = |t: &String| t.strip_suffix(" •").map(String::from).unwrap_or(t.clone());
        let wide: Vec<i64> = names.iter().map(|t| screen::width(&bare(t)) + 5 + low).collect();
        // The chosen one is always in sight.
        let end: i64 = wide[..(at + 1).min(n) as usize].iter().sum();
        let mut x = r.x - (end - r.w).max(0);
        for (i, name) in names.iter().enumerate() {
            let one = Rect { x: x.max(r.x), w: (wide[i] - gap - (r.x - x).max(0)).min(r.x + r.w - x.max(r.x)), ..r };
            let cross = Rect { x: x + wide[i] - 3 - gap, w: 3, ..r };
            if one.w <= 0 {
                x += wide[i];
                continue;
            }
            let over = s.over(one);
            if s.over(cross) && s.clicked(cross) {
                s.closed = i as i64;
            } else if s.clicked(one) {
                at = i as i64;
            }
            let (t, chosen) = (bare(name), i as i64 == at);
            let look = s.style("tab", &t, if chosen { "chosen" } else if over { "over" } else { "" });
            if round {
                panel(s, c, one, &look, true, "", &l);
            } else if let (true, Some(b)) = (flat, look.back) {
                let y = r.y - s.scroll;
                let top = look.border.filter(|b| *b != 0).filter(|_| chosen).unwrap_or(b);
                area(s, c, Rect { y: r.y + 1, h: 1, ..one }, st(l.text, b));
                c.bands((one.x, y, one.w), &[(10, None), (2, Some(top)), (8, Some(b))], Some((line, 10, 20)), ('▄', b));
                put(s, c, one.x + one.w - 1, r.y + 1, "▕", 1, st(line, KEEP));
                // The chosen one has no line under it: it goes over into the page.
                area(s, c, Rect { y: r.y + 2, h: 1, ..one }, st(l.text, page));
                let under = if chosen { b } else { line };
                c.bands((one.x, y + 2, one.w), &[(9, Some(b)), (1, Some(under))], Some((line, 0, 10)), ('▀', b));
            } else if let Some(b) = look.back {
                area(s, c, one, st(l.text, b));
            }
            if x >= r.x {
                put(s, c, x + 1, r.y + low, &t, (r.x + r.w - x - 1).max(0), ink(&look, &l));
            }
            if cross.x + 2 < r.x + r.w && cross.x >= r.x {
                let on = s.over(cross);
                let k = ink(&look, &l);
                // A plain letter is one cell wide and stands in the middle; a picture has two.
                let at = |t: &str| cross.x + t.starts_with(['●', '×']) as i64;
                if t != *name && !over {
                    let dot = crate::icon_text("M12 9a3 3 0 1 0 .01 0z|M12 11a1 1 0 1 0 .01 0z", "●", 1);
                    put(s, c, at(&dot), r.y + low, &dot, 2, k);
                } else if over || chosen {
                    if on {
                        let page = look.back.filter(|b| *b != KEEP).unwrap_or(l.page) & 0xff_ffff;
                        area(s, c, Rect { x: cross.x, y: r.y + low, w: 2, h: 1 }, st(l.text, 0x100_0000 | style::mix(page, l.text & 0xff_ffff, 0.18)));
                    }
                    let x = crate::icon_text("M7 7l10 10|M17 7l-10 10", "×", 1);
                    put(s, c, at(&x), r.y + low, &x, 2, if on { st(l.text, KEEP) } else { Style { attr: 0, ..k } });
                }
            }
            x += wide[i];
        }
        at
    })
}
pub fn closed() -> i64 {
    with(|s, _, _| std::mem::replace(&mut s.closed, -1))
}

/// Whether the person wants to close the app. A program that asks for it closes itself.
pub fn quit() -> bool {
    with(|s, _, _| {
        s.asks = true;
        std::mem::take(&mut s.leaving)
    })
}

// ---- code ----

/// Works with the code of a name between the frames.
pub fn code_do<T>(name: &str, f: impl FnOnce(&mut Code) -> T) -> T {
    with(|s, _, _| {
        let k = s.codes.entry(name.into()).or_default();
        if k.lines.is_empty() {
            k.lines.push(String::new());
        }
        f(k)
    })
}
/// A field for code. Gives the new text, or none when it did not change.
pub fn code(name: &str, text: &str, lang: &str, h: f64) -> Option<String> {
    with(|s, c, l| {
        let r = s.rest(c, h);
        let id = format!("e:{name}");
        let f = s.has_focus(&id, r);
        let mut k = s.codes.remove(name).unwrap_or_default();
        let before = k.version();
        k.set(text);
        // `insert` works between the frames, so its text is newer than that of the program.
        let before = if std::mem::take(&mut k.changed) { before.wrapping_sub(1) } else { k.version() };
        let page = r.h.max(1) as usize;
        if f {
            let mut rest = vec![];
            for x in std::mem::take(&mut s.keys) {
                if !k.key(&x, lang, page) {
                    rest.push(x);
                }
            }
            s.keys = rest;
        }
        let digits = (k.lines.len().to_string().len() as i64).max(3);
        let tx = r.x + digits + 3;
        let w = (r.w - digits - 4).max(1);
        // From a place on the screen to a letter, with tabs and wide letters.
        let wide = |ch: char, x: i64| if ch == '\t' { 4 - x % 4 } else { ch.width().unwrap_or(0) as i64 };
        let place = |k: &Code, m: (i64, i64)| {
            let y = (m.1 - r.y + k.top).clamp(0, k.lines.len() as i64 - 1) as usize;
            let (mut x, want) = (0, m.0 - tx + k.left);
            let mut n = 0;
            for ch in k.lines[y].chars() {
                let one = wide(ch, x);
                if x + (one + 1) / 2 > want {
                    break;
                }
                x += one;
                n += 1;
            }
            (y, n)
        };
        let find = k.find.as_ref().map(|f| Rect { x: r.x + (r.w - 47).max(0), y: r.y, w: 46.min(r.w), h: 1 + f.replace as i64 });
        if let Some(m) = s.click.filter(|m| r.has(Some(*m)) && s.menu.is_none()) {
            s.click = None;
            let to = place(&k, m);
            if let Some(b) = find.filter(|b| b.has(Some(m))) {
                k.find.as_mut().unwrap().field = (m.1 - b.y) as usize;
            } else if m.0 < tx - 1 && k.edge_used {
                k.edge = to.0 as i64 + 1;
            } else if m.0 < tx - 1 {
                k.select_line(to.0);
            } else {
                let now = c.time();
                let n = if now - k.click.0 < 400.0 && k.click.1 == to { k.click.2 % 3 + 1 } else { 1 };
                k.click = (now, to, n);
                (k.cur, k.pop) = (to, false);
                match n {
                    2 => k.select_word(to),
                    3 => k.select_line(to.0),
                    _ => (k.anchor, k.drag) = (to, true),
                }
            }
        }
        k.drag &= s.down;
        if k.drag {
            let m = (c.mouse.0, c.mouse.1 + s.scroll);
            if m.1 < r.y || m.1 >= r.y + r.h {
                k.top += (m.1 - r.y).signum();
            }
            k.cur = place(&k, m);
        }
        if s.over(r) {
            k.top += s.wheel * 3;
            s.wheel = 0;
        }
        let changed = k.save(before);
        let column = |t: &str, n: usize| t.chars().take(n).fold(0, |x, ch| x + wide(ch, x));
        if std::mem::take(&mut k.follow) {
            let (y, x) = (k.cur.0 as i64, column(&k.lines[k.cur.0], k.cur.1));
            k.top = k.top.min(y - 2).max(y + 3 - r.h);
            k.left = k.left.min(x - 4).max(x + 5 - w);
        }
        k.top = k.top.clamp(0, (k.lines.len() as i64 - r.h / 2).max(0)).min(k.lines.len() as i64 - 1);
        k.left = k.left.max(0);

        let look = s.style("editor", name, "");
        let line = s.style("editor", name, "chosen").back;
        area(s, c, r, st(l.text, look.back.unwrap_or(KEEP)));
        let base = ink(&look, &l);
        let part = |p: &str| s.style(p, "", "");
        let kinds = ["editor", "keyword", "string", "comment", "digit", "function", "type", "plus", "minus"].map(|p| ink(&part(p), &l));
        let (select, found, number) = (part("select").back, part("found").back, ink(&part("number"), &l));
        let (a, b) = k.range();
        let pair = if f { k.pair() } else { None };
        let hits = k.find.as_ref().map_or(vec![], |f| f.hits.clone());
        let bad = part("minus").color.unwrap_or(l.accent);
        // How far the lines of this text go inward at each step, for the lines that show it.
        let inward = |t: &String| if t.trim().is_empty() { 0 } else { t.len() - t.trim_start_matches(' ').len() };
        let step = k.lines.iter().take(300).map(inward).filter(|n| *n > 0).min().unwrap_or(0) as i64;
        let guide = ink(&s.style("split", "", ""), &l);
        for i in 0..r.h {
            let n = (k.top + i) as usize;
            if n >= k.lines.len() {
                break;
            }
            let y = r.y + i;
            let now = n == k.cur.0;
            if now && f && a == b && let Some(b) = line {
                area(s, c, Rect { x: tx - 1, y, w: r.x + r.w - tx + 1, h: 1 }, st(l.text, b));
            }
            let has = |t: &str| k.marks.iter().any(|m| m.0 == n + 1 && m.1 == t);
            let wrong = k.marks.iter().any(|m| m.0 == n + 1 && !["+", "~", "-", "stop", "now"].contains(&m.1.as_str()));
            let stops = has("stop");
            if has("now") {
                let back = look.back.filter(|b| *b != KEEP).unwrap_or(l.page);
                area(s, c, Rect { y, h: 1, ..r }, st(l.text, style::mix(back & 0xff_ffff, found.unwrap_or(l.accent) & 0xff_ffff, 0.45)));
            }
            let t = (n + 1).to_string();
            put(s, c, r.x + 1 + digits - t.len() as i64, y, &t, digits, if wrong { st(bad, KEEP) } else if now { base } else { number });
            if step > 1 {
                (1..inward(&k.lines[n]) as i64 / step + 1).map(|i| (i - 1) * step - k.left).filter(|x| *x >= 0 && *x < w).for_each(|x| put(s, c, tx + x, y, "│", 1, guide));
            }
            let marks = k.colors(n, lang);
            let mut run = (String::new(), 0, base);
            let mut x = 0;
            let mine: Vec<_> = hits.iter().filter(|h| h.0 == n).collect();
            for (col, ch) in k.lines[n].chars().enumerate() {
                let one = wide(ch, x);
                if x + one > k.left && x - k.left < w {
                    let p = (n, col);
                    let mut look = kinds[marks[col] as usize];
                    if p >= a && p < b {
                        look.bg = select.unwrap_or(l.accent);
                    } else if mine.iter().any(|h| col >= h.1 && col < h.1 + h.2) {
                        look.bg = found.unwrap_or(l.edge);
                    } else if pair.is_some_and(|q| q.0 == p || q.1 == p) {
                        look.attr |= screen::BOLD | screen::UNDER;
                    }
                    let sx = tx + x - k.left;
                    // The room before a line stays as it is, with its guides.
                    if step > 1 && ch == ' ' && look.bg == KEEP && look.attr == 0 && (col as i64) < inward(&k.lines[n]) as i64 {
                        x += one;
                        continue;
                    }
                    if look != run.2 || run.0.is_empty() {
                        put(s, c, run.1, y, &run.0, 1 << 20, run.2);
                        run = (String::new(), sx, look);
                    }
                    if ch == '\t' { run.0 += &" ".repeat((x + one - k.left.max(x)) as usize) } else { run.0.push(if one == 0 { '·' } else { ch }) }
                }
                x += one;
            }
            put(s, c, run.1, y, &run.0, 1 << 20, run.2);
            // The end of a line is selected too.
            if n >= a.0 && n < b.0 && x >= k.left && x - k.left < w {
                put(s, c, tx + x - k.left, y, " ", 1, Style { bg: select.unwrap_or(l.accent), ..base });
            }
            for (_, t) in k.marks.iter().filter(|m| m.0 == n + 1) {
                match t.as_str() {
                    "+" => put(s, c, tx - 2, y, "┃", 1, kinds[7]),
                    "~" => put(s, c, tx - 2, y, "┃", 1, st(l.accent, KEEP)),
                    "-" => put(s, c, tx - 2, y, "▁", 1, kinds[8]),
                    "stop" => put(s, c, r.x, y, "●", 1, st(bad, KEEP)),
                    "now" => put(s, c, r.x, y, if stops { "◆" } else { "▸" }, 1, st(found.map_or(l.accent, |f| style::mix(f & 0xff_ffff, 0xff_ffff, 0.4)), KEEP)),
                    t => {
                        put(s, c, tx + (x - k.left).max(0) + 2, y, t.lines().next().unwrap_or(""), (r.x + r.w - tx - x + k.left - 3).max(0), st(bad, KEEP));
                    }
                }
            }
        }
        k.marks.clear();
        let (cy, cx) = (r.y + k.cur.0 as i64 - k.top, tx + column(&k.lines[k.cur.0], k.cur.1) - k.left);
        let shown = cy >= r.y && cy < r.y + r.h && cx >= tx && cx < r.x + r.w;
        if f && shown && k.find.is_none() {
            let under = k.lines[k.cur.0].chars().nth(k.cur.1).filter(|c| *c != '\t').unwrap_or(' ');
            put(s, c, cx, cy, &under.to_string(), 2, st(look.back.filter(|b| *b != KEEP).unwrap_or(l.page), l.text));
        }
        let n = k.lines.len() as i64;
        if n > r.h {
            let size = (r.h * r.h / n).max(1);
            let top = r.y + (k.top * (r.h - size) / (n - r.h).max(1)).min(r.h - size);
            let bar = ink(&s.style("scroll", "", ""), &l);
            hits.iter().take(2000).for_each(|h| put(s, c, r.x + r.w - 1, r.y + h.0 as i64 * r.h / n, "▐", 1, Style { fg: found.unwrap_or(l.accent), ..bar }));
            (0..size).for_each(|y| put(s, c, r.x + r.w - 1, top + y, "▐", 1, bar));
        }
        if let (Some(b), Some(g)) = (find, &k.find) {
            let count = if g.text.is_empty() { String::new() } else { format!("{}/{}", k.hit_at(), g.hits.len()) };
            let back = part("menu").back.unwrap_or(l.pane);
            area(s, c, b, st(l.text, back));
            for (i, (t, hint)) in [(&g.text, "find: enter, shift+enter, esc"), (&g.with, "put in its place: ctrl+enter for all")].into_iter().take(b.h as usize).enumerate() {
                let y = b.y + i as i64;
                put(s, c, b.x + 1, y, if i == 0 { "⌕" } else { "→" }, 1, st(l.accent, KEEP));
                if t.is_empty() {
                    put(s, c, b.x + 4, y, hint, b.w - 5, st(l.weak, KEEP));
                }
                let t: Vec<char> = t.chars().collect();
                let at = (f && g.field == i).then_some(t.len());
                typed(s, c, (b.x + 3, y, b.w - 14), &t, at, &l);
            }
            put(s, c, b.x + b.w - 1 - screen::width(&count), b.y, &count, 10, st(l.weak, KEEP));
        } else if f && k.pop && shown && s.pop.is_none() {
            let v = k.fitting(lang);
            if !v.is_empty() {
                let sel = k.pick.min(v.len() - 1);
                let rows = v.len().min(8);
                let from = (sel + 1).saturating_sub(rows);
                let v: Vec<(bool, String)> = v.into_iter().enumerate().skip(from).take(rows).map(|(i, t)| (i == sel, t)).collect();
                let w = v.iter().map(|t| screen::width(&t.1)).max().unwrap_or(0) + 3;
                let x = (cx - screen::width(&k.before()) - 1).min(c.w - w).max(0);
                let y = cy - s.scroll;
                let y = if y + 1 + rows as i64 > c.h { y - rows as i64 } else { y + 1 };
                s.over.push(Box::new(move |s, c, l| {
                    for (i, (on, t)) in v.iter().enumerate() {
                        let look = s.style("menu", "", if *on { "chosen" } else { "" });
                        c.fill(x, y + i as i64, w, 1, st(l.text, look.back.unwrap_or(l.pane)));
                        let (a, b) = halves(t);
                        let k = ink(&look, l);
                        c.text(x + 1, y + i as i64, a, k);
                        c.text(x + 3 + screen::width(a), y + i as i64, b, if *on { k } else { st(l.weak, KEEP) });
                    }
                }));
            }
        }
        let out = changed.then(|| k.src.clone());
        s.codes.insert(name.into(), k);
        out
    })
}
/// The changes between two texts, with some lines around each of them.
pub fn changes(name: &str, lines: &[String], lang: &str, h: f64) {
    with(|s, c, l| {
        let r = s.rest(c, h);
        let id = format!("d:{name}");
        let f = s.has_focus(&id, r);
        // The numbers of a line in both texts; equal lines far from a change are left out.
        let near = |i: usize| lines[i.saturating_sub(3)..(i + 4).min(lines.len())].iter().any(|t| !t.starts_with(' '));
        let (mut a, mut b, mut gap) = (0, 0, 0);
        let mut v: Vec<(usize, usize, usize)> = vec![];
        for (i, t) in lines.iter().enumerate() {
            a += !t.starts_with('+') as usize;
            b += !t.starts_with('-') as usize;
            if near(i) {
                if gap > 0 {
                    v.push((usize::MAX, gap, 0));
                }
                gap = 0;
                v.push((i, a, b));
            } else {
                gap += 1;
            }
        }
        if gap > 0 {
            v.push((usize::MAX, gap, 0));
        }
        let n = v.len() as i64;
        let mut top = s.tops.get(&id).copied().unwrap_or(0);
        if f {
            top += s.take(&["down"]) as i64 - s.take(&["up"]) as i64 + (r.h - 1) * (s.take(&["pagedown"]) as i64 - s.take(&["pageup"]) as i64);
            top = if s.take(&["home"]) { 0 } else if s.take(&["end"]) { n } else { top };
        }
        if s.over(r) {
            top += s.wheel * 3;
            s.wheel = 0;
        }
        if r.has(s.click) {
            s.click = None;
        }
        top = top.clamp(0, (n - r.h).max(0));
        s.tops.insert(id, top);
        let look = s.style("editor", name, "");
        let back = look.back.unwrap_or(l.page);
        area(s, c, r, st(l.text, back));
        let base = ink(&look, &l);
        let kinds = ["editor", "keyword", "string", "comment", "digit", "function", "type", "plus", "minus"].map(|p| ink(&s.style(p, "", ""), &l));
        for (y, (i, a, b)) in v.iter().enumerate().skip(top as usize).take(r.h as usize) {
            let y = r.y + y as i64 - top;
            let Some(t) = lines.get(*i) else {
                let t = if *a == 1 { "1 equal line".into() } else { format!("{a} equal lines") };
                put(s, c, r.x + 14, y, &format!("⋯ {t}"), r.w - 14, st(l.weak, KEEP));
                continue;
            };
            let mark = t.chars().next().unwrap_or(' ');
            if let Some(k) = match mark { '+' => Some(kinds[7]), '-' => Some(kinds[8]), _ => None } {
                area(s, c, Rect { y, h: 1, ..r }, st(l.text, style::mix(back & 0xff_ffff, k.fg & 0xff_ffff, 0.16)));
                put(s, c, r.x + 12, y, &mark.to_string(), 1, k);
            }
            if mark != '+' {
                put(s, c, r.x, y, &format!("{a:>5}"), 5, st(l.weak, KEEP));
            }
            if mark != '-' {
                put(s, c, r.x + 6, y, &format!("{b:>5}"), 5, st(l.weak, KEEP));
            }
            let code: Vec<char> = t.chars().skip(2).flat_map(|c| if c == '\t' { "    ".chars().collect() } else { vec![c] }).collect();
            let colors = super::colors::line(&code, 0, lang).0;
            let mut x = r.x + 14;
            for g in code.iter().zip(&colors).collect::<Vec<_>>().chunk_by(|a, b| a.1 == b.1) {
                let t: String = g.iter().map(|x| x.0).collect();
                put(s, c, x, y, &t, r.x + r.w - x, if *g[0].1 == 0 { base } else { kinds[*g[0].1 as usize] });
                x += screen::width(&t);
            }
        }
    });
}

// ---- a terminal ----

/// The shell of Kinetica: the kin.exe that runs now, or the one in PATH. Without any, the shell of Windows.
fn own_shell() -> String {
    let me = std::env::current_exe().ok().filter(|p| p.file_stem().is_some_and(|n| n.eq_ignore_ascii_case("kin")));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let kin = me.or_else(|| std::env::split_paths(&path).map(|d| d.join("kin.exe")).find(|p| p.is_file()));
    kin.map_or_else(|| std::env::var("COMSPEC").unwrap_or("cmd".into()), |p| format!("\"{}\"", p.display()))
}
/// Runs a command in a panel; true while it runs. Enter starts it again after its end.
pub fn shell(name: &str, cmd: &str, h: f64) -> bool {
    with(|s, c, l| {
        let mut r = s.rest(c, h);
        if s.kept.last().is_some_and(|k| k.r.x == r.x) && s.style("shell", name, "").pad.is_some() {
            (r.x, r.w) = (r.x + 1, (r.w - 1).max(1));
        }
        let id = format!("v:{name}");
        let f = s.has_focus(&id, r);
        let (w, high) = ((r.w - 1).max(2) as usize, r.h.max(2) as usize);
        let cmd = if cmd.is_empty() { own_shell() } else { cmd.into() };
        let begin = || Shell { vt: Vt::new(w, high), id: pr::begin(&cmd, w as i64, high as i64), up: 0, from: None, to: (0, 0), told: false, heard: std::time::Instant::now() };
        let mut v = s.shells.remove(name).unwrap_or_else(begin);
        if (v.vt.w, v.vt.h) != (w, high) {
            v.vt.resize(w, high);
            pr::process_resize(v.id, w as i64, high as i64);
        }
        let run = pr::process_running(v.id) != 0;
        let new = pr::text(v.id);
        if run || !new.is_empty() {
            v.heard = std::time::Instant::now();
        }
        v.vt.feed(&new);
        let answer = std::mem::take(&mut v.vt.answer);
        pr::send(v.id, &answer);
        let past = v.vt.past.len() as i64;
        // A letter by the number of its line, counted from the first that is known.
        let at = |v: &Shell, m: (i64, i64)| ((past - v.up + m.1 - r.y).clamp(0, past + high as i64 - 1), (m.0 - r.x).clamp(0, w as i64));
        if let Some(m) = s.click.filter(|m| r.has(Some(*m)) && s.menu.is_none()) {
            s.click = None;
            v.from = Some(at(&v, m));
            v.to = v.from.unwrap();
            s.drag_in = name.into();
        }
        if s.down && s.drag_in == name && v.from.is_some() {
            v.to = at(&v, (c.mouse.0, c.mouse.1 + s.scroll));
        } else if s.drag_in == name {
            s.drag_in.clear();
        }
        if s.over(r) {
            v.up = (v.up - s.wheel * 3).clamp(0, past);
            s.wheel = 0;
        }
        let some = v.from.filter(|a| *a != v.to).map(|a| (a.min(v.to), a.max(v.to)));
        if f {
            for k in std::mem::take(&mut s.keys) {
                match k.as_str() {
                    "ctrl+c" if some.is_some() => {
                        let (a, b) = some.unwrap();
                        let text: Vec<String> = (a.0..=b.0)
                            .map(|n| {
                                let l = if n < past { &v.vt.past[n as usize] } else { &v.vt.lines[(n - past) as usize] };
                                let (x, y) = (if n == a.0 { a.1 } else { 0 }, if n == b.0 { b.1 } else { l.len() as i64 });
                                l.iter().enumerate().filter(|(i, c)| *i as i64 >= x && (*i as i64) < y && c.0 != '\0').map(|c| c.1.0).collect::<String>().trim_end().to_string()
                            })
                            .collect();
                        crate::window::clipboard_copy(&text.join("\n"));
                    }
                    "ctrl+v" | "ctrl+shift+v" => {
                        let t = crate::window::clipboard_paste().replace("\r\n", "\r").replace('\n', "\r");
                        pr::send(v.id, &if v.vt.paste { format!("\x1b[200~{t}\x1b[201~") } else { t });
                    }
                    "shift+pageup" => v.up = (v.up + high as i64 - 1).min(past),
                    "shift+pagedown" => v.up = (v.up - high as i64 + 1).max(0),
                    "enter" if !run => {
                        pr::process_stop(v.id);
                        v = begin();
                    }
                    k => {
                        pr::send(v.id, &v.vt.key(k));
                        v.up = 0;
                    }
                }
                v.from = None;
            }
        }
        let look = s.style("shell", name, "");
        area(s, c, r, st(l.text, look.back.unwrap_or(KEEP)));
        let base = ink(&look, &l);
        let select = s.style("select", "", "").back.unwrap_or(l.accent);
        let past = v.vt.past.len() as i64;
        for i in 0..high as i64 {
            let n = past - v.up + i;
            let Some(row) = (if n < past { v.vt.past.get(n as usize) } else { v.vt.lines.get((n - past) as usize) }) else { break };
            let styled = |x: usize, k: Style| {
                let mut o = Style { fg: if k.fg == 0 { base.fg } else { k.fg }, bg: if k.bg == 0 { KEEP } else { k.bg }, attr: k.attr & !screen::REV };
                if k.attr & screen::REV != 0 {
                    (o.fg, o.bg) = (if k.bg == 0 { look.back.filter(|b| *b != KEEP).unwrap_or(l.page) } else { k.bg }, o.fg);
                }
                if some.is_some_and(|(a, b)| (n, x as i64) >= a && (n, x as i64) < b) {
                    o.bg = select;
                }
                o
            };
            let cells: Vec<(char, Style)> = row.iter().enumerate().take(w).map(|(x, c)| (c.0, styled(x, c.1))).collect();
            let mut x = r.x;
            for g in cells.chunk_by(|a, b| a.1 == b.1) {
                let t: String = g.iter().map(|c| c.0).filter(|c| *c != '\0').collect();
                put(s, c, x, r.y + i, &t, 1 << 20, g[0].1);
                x += g.len() as i64;
            }
        }
        if !run && new.is_empty() {
            // Under the text of the program, not over it.
            // The last lines can come a little after the end.
            if !v.told && v.heard.elapsed().as_millis() > 300 {
                v.told = true;
                let line = if v.vt.x > 0 { "\r\n" } else { "" };
                v.vt.feed(&format!("{line}\r\n\x1b[0;90mended; enter starts it again\x1b[0m"));
            }
        } else if f && v.vt.cursor && v.up == 0 {
            let x = v.vt.x.min(w - 1);
            let under = v.vt.lines[v.vt.y][x].0;
            put(s, c, r.x + x as i64, r.y + v.vt.y as i64, &if under == '\0' { ' ' } else { under }.to_string(), 2, st(l.page, base.fg));
        }
        if past > 0 {
            let all = past + high as i64;
            let size = (r.h * r.h / all).max(1);
            let top = (past - v.up) * (r.h - size) / past;
            let bar = ink(&s.style("scroll", "", ""), &l);
            (0..size).for_each(|y| put(s, c, r.x + r.w - 1, r.y + top + y, "▐", 1, bar));
        }
        s.shells.insert(name.into(), v);
        run
    })
}
/// Ends a terminal and forgets it.
pub fn shell_stop(name: &str) {
    let old = with(|s, _, _| s.shells.remove(name));
    drop(old);
}
/// The shell in this terminal waits for a command; true also for one that is not in sight.
pub fn shell_ready(name: &str) -> bool {
    with(|s, _, _| {
        s.shells.get_mut(name).is_some_and(|v| {
            v.vt.feed(&pr::text(v.id));
            let answer = std::mem::take(&mut v.vt.answer);
            pr::send(v.id, &answer);
            v.vt.ready && pr::process_running(v.id) != 0
        })
    })
}
pub fn shell_send(name: &str, t: &str) {
    with(|s, _, _| {
        if let Some(v) = s.shells.get_mut(name) {
            v.up = 0;
            v.vt.ready = false;
            pr::send(v.id, &t.replace("\r\n", "\r").replace('\n', "\r"));
        }
    });
}
impl Drop for Shell {
    fn drop(&mut self) {
        pr::process_stop(self.id);
    }
}
