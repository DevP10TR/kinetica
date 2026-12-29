//! Drawing with smooth edges: shapes, curves and text, on a window or on a
//! picture in memory that can be saved as SVG or PNG.
//!
//! Every shape becomes a path, every path is filled by one routine, so all of
//! them can be moved, turned and scaled, and the SVG has the same shapes.

use crate::{P, mk_str, st};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Mutex;

type Pt = (f64, f64);
#[derive(Clone, Copy)]
pub enum Seg {
    M(Pt),
    L(Pt),
    C(Pt, Pt, Pt),
    Z,
}

/// x' = a x + c y + e, y' = b x + d y + f
#[derive(Clone, Copy, PartialEq)]
struct Mat([f64; 6]);
impl Mat {
    fn at(&self, (x, y): Pt) -> Pt {
        let m = &self.0;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }
    fn then(&self, n: [f64; 6]) -> Mat {
        let m = &self.0;
        Mat([
            m[0] * n[0] + m[2] * n[1],
            m[1] * n[0] + m[3] * n[1],
            m[0] * n[2] + m[2] * n[3],
            m[1] * n[2] + m[3] * n[3],
            m[0] * n[4] + m[2] * n[5] + m[4],
            m[1] * n[4] + m[3] * n[5] + m[5],
        ])
    }
    /// How much lengths grow.
    fn size(&self) -> f64 {
        (self.0[0] * self.0[3] - self.0[1] * self.0[2]).abs().sqrt()
    }
    fn straight(&self) -> bool {
        self.0[1] == 0.0 && self.0[2] == 0.0
    }
    fn seg(&self, s: Seg) -> Seg {
        match s {
            Seg::M(a) => Seg::M(self.at(a)),
            Seg::L(a) => Seg::L(self.at(a)),
            Seg::C(a, b, c) => Seg::C(self.at(a), self.at(b), self.at(c)),
            Seg::Z => Seg::Z,
        }
    }
}

type Rgba = [f32; 4];
/// One color, or two for a change from top to bottom.
#[derive(Clone, Copy)]
struct Paint {
    a: Rgba,
    b: Option<Rgba>,
    /// From left to right instead.
    across: bool,
}

/// 0xRRGGBB of a name or `#rrggbb`.
pub fn rgb_of(n: &str) -> Option<u32> {
    if let Some(h) = n.strip_prefix('#') {
        return if h.len() == 6 { u32::from_str_radix(h, 16).ok() } else { None };
    }
    let n = if n == "grey" { "gray" } else { n };
    COLORS.iter().find(|c| c.0 == n).map(|c| c.1)
}
pub const COLORS: &[(&str, u32)] = &[
    ("black", 0x000000), ("red", 0xe5484d), ("green", 0x30a46c), ("yellow", 0xf5d90a), ("blue", 0x3b82f6), ("magenta", 0xc850c0),
    ("cyan", 0x22b8cf), ("white", 0xffffff), ("gray", 0x8b8d98), ("orange", 0xf76b15), ("pink", 0xf472b6), ("purple", 0x8e4ec6),
    ("brown", 0x92613a), ("bright_red", 0xff6369), ("bright_green", 0x4cc38a), ("bright_yellow", 0xffef5c), ("bright_blue", 0x70b8ff),
    ("bright_magenta", 0xe879f9), ("bright_cyan", 0x67e8f9), ("bright_white", 0xffffff), ("bright_black", 0x60646c),
];
pub fn color(w: &str) -> Option<Rgba> {
    let w = crate::style::now(w);
    let f = |v: u32, a: f32| [(v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, a];
    if let Some(h) = w.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).ok()?;
        return match h.len() {
            6 => Some(f(v, 1.0)),
            8 => Some(f(v >> 8, (v & 255) as f32 / 255.0)),
            _ => None,
        };
    }
    if w == "none" {
        return Some([0.0; 4]);
    }
    let w = if w == "grey" { "gray" } else { w };
    COLORS.iter().find(|c| c.0 == w).map(|c| f(c.1, 1.0))
}
/// The first word of a style that means nothing, for the checker.
pub fn bad_word(s: &str) -> Option<&str> {
    if let Some((a, b)) = s.split_once('|') {
        return bad_word(a).or_else(|| bad_word(b));
    }
    s.split_whitespace().find(|w| !["bold", "italic", "mono", "to"].contains(w) && color(w).is_none())
}
fn paint(s: &str) -> Paint {
    let mut c = s.split_whitespace().filter_map(color);
    Paint { a: c.next().unwrap_or([1.0; 4]), b: c.next(), across: s.ends_with(" across") }
}

/// Coverage of the pixels in a rectangle.
struct Mask {
    x: i64,
    y: i64,
    w: usize,
    h: usize,
    v: Vec<f32>,
}

fn flatten(segs: &[Seg]) -> Vec<Vec<Pt>> {
    let mut out: Vec<Vec<Pt>> = vec![];
    for s in segs {
        match *s {
            Seg::M(p) => out.push(vec![p]),
            Seg::L(p) => {
                if let Some(l) = out.last_mut() {
                    l.push(p)
                }
            }
            Seg::C(a, b, c) => {
                let Some(l) = out.last_mut() else { continue };
                let p = *l.last().unwrap();
                let d = |a: Pt, b: Pt| (a.0 - b.0).hypot(a.1 - b.1);
                let n = ((d(p, a) + d(a, b) + d(b, c)).sqrt() * 1.2).clamp(3.0, 60.0) as usize;
                for i in 1..=n {
                    let t = i as f64 / n as f64;
                    let u = 1.0 - t;
                    let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                    l.push((k[0] * p.0 + k[1] * a.0 + k[2] * b.0 + k[3] * c.0, k[0] * p.1 + k[1] * a.1 + k[2] * b.1 + k[3] * c.1));
                }
            }
            Seg::Z => {
                if let Some(l) = out.last_mut() {
                    let p = l[0];
                    l.push(p);
                    out.push(vec![p]);
                }
            }
        }
    }
    out.retain(|l| l.len() > 1);
    out
}

/// Exact area coverage: every edge adds the change that it makes to its row,
/// and a running sum over the row gives the coverage.
fn cover(lines: &[Vec<Pt>], (cw, ch): (usize, usize)) -> Option<Mask> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in lines.iter().flatten() {
        if !p.0.is_finite() || !p.1.is_finite() {
            return None;
        }
        (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
    }
    let (x0, y0) = (x0.floor().max(0.0), y0.floor().max(0.0));
    let (x1, y1) = (x1.ceil().min(cw as f64), y1.ceil().min(ch as f64));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let step = w + 2;
    let mut v = vec![0f32; step * h];
    let mut edge = |a: Pt, b: Pt| {
        let (dir, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
        if a.1 == b.1 || b.1 <= 0.0 || a.1 >= h as f64 {
            return;
        }
        let dx = (b.0 - a.0) / (b.1 - a.1);
        let mut x = if a.1 < 0.0 { a.0 - a.1 * dx } else { a.0 };
        for y in a.1.max(0.0) as usize..(b.1.ceil() as usize).min(h) {
            let row = y * step;
            let dy = ((y + 1) as f64).min(b.1) - (y as f64).max(a.1);
            let next = x + dx * dy;
            let d = (dy * dir) as f32;
            // Left of the area counts at its edge; right of it does not count.
            let (l, r) = if x < next { (x, next) } else { (next, x) };
            let (l, r) = (l.clamp(0.0, w as f64), r.clamp(0.0, w as f64));
            let lf = l.floor();
            let li = lf as usize;
            let rc = r.ceil();
            if rc <= lf + 1.0 {
                let m = (0.5 * (l + r) - lf) as f32;
                v[row + li] += d - d * m;
                v[row + li + 1] += d * m;
            } else {
                let s = 1.0 / (r - l);
                let xl = l - lf;
                let a0 = 0.5 * s * (1.0 - xl) * (1.0 - xl);
                let xr = r - rc + 1.0;
                let am = 0.5 * s * xr * xr;
                let ri = rc as usize;
                v[row + li] += d * a0 as f32;
                if ri == li + 2 {
                    v[row + li + 1] += d * (1.0 - a0 - am) as f32;
                } else {
                    let a1 = s * (1.5 - xl);
                    v[row + li + 1] += d * (a1 - a0) as f32;
                    for i in li + 2..ri - 1 {
                        v[row + i] += d * s as f32;
                    }
                    let a2 = a1 + (ri - li - 3) as f64 * s;
                    v[row + ri - 1] += d * (1.0 - a2 - am) as f32;
                }
                v[row + ri] += d * am as f32;
            }
            x = next;
        }
    };
    for l in lines {
        for p in l.windows(2) {
            edge((p[0].0 - x0, p[0].1 - y0), (p[1].0 - x0, p[1].1 - y0));
        }
        let (a, b) = (l[l.len() - 1], l[0]);
        if a != b {
            edge((a.0 - x0, a.1 - y0), (b.0 - x0, b.1 - y0));
        }
    }
    let mut o = vec![0f32; w * h];
    for y in 0..h {
        let mut s = 0.0;
        for x in 0..w {
            s += v[y * step + x];
            o[y * w + x] = s.abs().min(1.0);
        }
    }
    Some(Mask { x: x0 as i64, y: y0 as i64, w, h, v: o })
}

/// Coverage of a line with round ends and corners: how far each pixel is from
/// the middle of the line. Where parts meet, the closest one counts.
fn cover_line(lines: &[Vec<Pt>], r: f64, (cw, ch): (usize, usize)) -> Option<Mask> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in lines.iter().flatten() {
        if !p.0.is_finite() || !p.1.is_finite() {
            return None;
        }
        (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
    }
    let e = r + 1.0;
    let (x0, y0) = ((x0 - e).floor().max(0.0), (y0 - e).floor().max(0.0));
    let (x1, y1) = ((x1 + e).ceil().min(cw as f64), (y1 + e).ceil().min(ch as f64));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut v = vec![0f32; w * h];
    // A line thinner than a pixel is weaker, not thinner.
    let (r, k) = if r < 0.5 { (0.5, 2.0 * r) } else { (r, 1.0) };
    for l in lines {
        for p in l.windows(2) {
            let (a, b) = ((p[0].0 - x0, p[0].1 - y0), (p[1].0 - x0, p[1].1 - y0));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dx * dx + dy * dy;
            for y in (a.1.min(b.1) - e).max(0.0) as usize..((a.1.max(b.1) + e).ceil().max(0.0) as usize).min(h) {
                let py = y as f64 + 0.5;
                let (mut from, mut to) = (a.0.min(b.0) - e, a.0.max(b.0) + e);
                if dy.abs() > 1e-6 {
                    let (mid, half) = (a.0 + (py - a.1) * dx / dy, e * len.sqrt() / dy.abs());
                    (from, to) = (from.max(mid - half), to.min(mid + half));
                }
                for x in from.max(0.0) as usize..(to.ceil().max(0.0) as usize).min(w) {
                    let (qx, qy) = (x as f64 + 0.5 - a.0, py - a.1);
                    let t = if len > 0.0 { ((qx * dx + qy * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
                    let c = ((r + 0.5 - (qx - t * dx).hypot(qy - t * dy)).clamp(0.0, 1.0) * k) as f32;
                    let o = &mut v[y * w + x];
                    *o = o.max(c);
                }
            }
        }
    }
    Some(Mask { x: x0 as i64, y: y0 as i64, w, h, v })
}

struct Glyph {
    advance: f64,
    /// For a size of 1, from the base line, y down.
    segs: Vec<Seg>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Face {
    mono: bool,
    bold: bool,
    italic: bool,
}
type Small = Option<std::rc::Rc<Mask>>;

pub struct Draw {
    /// Pixels: 0xAARRGGBB, colors already multiplied by alpha.
    pub px: Vec<u32>,
    pub w: usize,
    pub h: usize,
    base: Mat,
    m: Mat,
    stack: Vec<Mat>,
    path: Vec<Seg>,
    /// SVG elements, for a picture in memory.
    svg: Option<String>,
    grads: usize,
    glyphs: HashMap<(Face, char), Glyph>,
    /// Ready letters: face, letter, size and part of a pixel in quarters.
    ready: HashMap<(Face, char, u64, u8), Small>,
    metrics: HashMap<Face, (f64, f64)>,
}
// The letters in `ready` never leave the lock around `Draw`.
unsafe impl Send for Draw {}
pub static DRAW: Mutex<Option<Draw>> = Mutex::new(None);

impl Draw {
    pub fn new(w: usize, h: usize, scale: f64) -> Draw {
        let m = Mat([scale, 0.0, 0.0, scale, 0.0, 0.0]);
        Draw {
            px: vec![0; w * h],
            w,
            h,
            base: m,
            m,
            stack: vec![],
            path: vec![],
            svg: None,
            grads: 0,
            glyphs: HashMap::new(),
            ready: HashMap::new(),
            metrics: HashMap::new(),
        }
    }
    /// A new size keeps the letters that are ready.
    pub fn resize(&mut self, w: usize, h: usize, scale: f64) {
        (self.w, self.h) = (w, h);
        self.px.clear();
        self.px.resize(w * h, 0xff00_0000);
        self.base = Mat([scale, 0.0, 0.0, scale, 0.0, 0.0]);
        self.start_frame();
        self.svg = None;
    }
    /// A picture in a rectangle; 0 for width or height keeps its form.
    pub fn image(&mut self, x: f64, y: f64, w: f64, h: f64, i: &crate::image::Image) {
        let (iw, ih) = (i.w as f64, i.h as f64);
        let (w, h) = match (w > 0.0, h > 0.0) {
            (true, true) => (w, h),
            (true, _) => (w, w * ih / iw),
            (_, true) => (h * iw / ih, h),
            _ => (iw, ih),
        };
        // From the picture to the pixels, and back.
        let m = self.m.then([w / iw, 0.0, 0.0, h / ih, x, y]).0;
        let det = m[0] * m[3] - m[1] * m[2];
        if !det.is_finite() || det.abs() < 1e-12 {
            return;
        }
        let to = |a: f64, b: f64| (m[0] * a + m[2] * b + m[4], m[1] * a + m[3] * b + m[5]);
        let c = [to(0.0, 0.0), to(iw, 0.0), to(0.0, ih), to(iw, ih)];
        let low = |f: fn(&Pt) -> f64, max: usize| c.iter().map(f).fold(f64::MAX, f64::min).floor().clamp(0.0, max as f64) as usize;
        let high = |f: fn(&Pt) -> f64, max: usize| c.iter().map(f).fold(f64::MIN, f64::max).ceil().clamp(0.0, max as f64) as usize;
        // A smaller picture takes the average of several points.
        let n = (1.0 / det.abs().sqrt()).ceil().clamp(1.0, 8.0) as usize;
        let smooth = det.abs() > 1.0001;
        for py in low(|p| p.1, self.h)..high(|p| p.1, self.h) {
            for px in low(|p| p.0, self.w)..high(|p| p.0, self.w) {
                let mut s = [0f64; 4];
                let mut any = false;
                for k in 0..n * n {
                    let f = |k: usize| (k as f64 + 0.5) / n as f64;
                    let (a, b) = (px as f64 + f(k % n) - m[4], py as f64 + f(k / n) - m[5]);
                    let (u, v) = ((m[3] * a - m[2] * b) / det, (m[0] * b - m[1] * a) / det);
                    if u < 0.0 || v < 0.0 || u >= iw || v >= ih {
                        continue;
                    }
                    any = true;
                    let mut add = |x: usize, y: usize, k: f64| {
                        let p = i.px[y.min(i.h - 1) * i.w + x.min(i.w - 1)];
                        for (j, s) in s.iter_mut().enumerate() {
                            *s += (p >> (24 - 8 * j) & 255) as f64 * k;
                        }
                    };
                    if smooth {
                        let (u, v) = ((u - 0.5).max(0.0), (v - 0.5).max(0.0));
                        let (x, y, fx, fy) = (u as usize, v as usize, u.fract(), v.fract());
                        add(x, y, (1.0 - fx) * (1.0 - fy));
                        add(x + 1, y, fx * (1.0 - fy));
                        add(x, y + 1, (1.0 - fx) * fy);
                        add(x + 1, y + 1, fx * fy);
                    } else {
                        add(u as usize, v as usize, 1.0);
                    }
                }
                if any {
                    let p = s.iter().fold(0u32, |o, v| o << 8 | (v / (n * n) as f64 + 0.5) as u32);
                    let d = &mut self.px[py * self.w + px];
                    *d = over(*d, p);
                }
            }
        }
    }
    /// Lines of an icon, without a record for SVG.
    pub fn icon(&mut self, x: f64, y: f64, size: f64, c: &str, paths: &[&str]) {
        let (old, k) = (self.m, size / 24.0);
        self.m = old.then([k, 0.0, 0.0, k, x, y]);
        for t in paths {
            let (c, t) = own_color(t, c);
            let v: Vec<Seg> = svg_path(t).0.iter().map(|g| self.m.seg(*g)).collect();
            self.stroke(&v, 2.0, paint(c));
        }
        self.m = old;
    }
    pub fn start_frame(&mut self) {
        self.m = self.base;
        self.stack.clear();
        self.path.clear();
    }
    /// Pixels for one unit.
    pub fn scale(&self) -> f64 {
        self.base.0[0]
    }
    /// Width and height in drawing units.
    pub fn size(&self) -> (f64, f64) {
        (self.w as f64 / self.base.0[0], self.h as f64 / self.base.0[0])
    }
    /// A filled rounded rectangle for the app mode.
    pub fn ui_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c: &str) {
        if x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
            let r = if r.is_finite() { r.clamp(0.0, w.min(h) / 2.0) } else { 0.0 };
            self.shape(&round(x, y, w, h, r, r), paint(c));
        }
    }
    /// Text at the top left corner, for the app mode.
    pub fn ui_text(&mut self, x: f64, y: f64, t: &str, size: f64, style: &str) {
        if size.is_finite() && size > 0.0 && size < 500.0 && x.is_finite() && y.is_finite() {
            self.text(x, y, t, size, style);
        }
    }
    /// Width of a text at a size and style.
    pub fn ui_text_width(&mut self, t: &str, size: f64, style: &str) -> f64 {
        let size = if size.is_finite() { size.clamp(0.0, 500.0) } else { 14.0 };
        let high = self.ui_height(size, style);
        let mut w = 0.0;
        for k in t.chars() {
            w += match crate::icon_shape(k) {
                Some((.., lines)) => high - self.glyph(face(style), ' ').advance * size * (2 * lines - 1) as f64,
                None => self.glyph(face(style), k).advance * size,
            };
        }
        w
    }
    /// Height of a line at a size and style.
    pub fn ui_height(&mut self, size: f64, style: &str) -> f64 {
        let m = self.metric(face(style));
        (m.0 + m.1) * size
    }
    /// Width of one letter at a size and style.
    pub fn ui_char_width(&mut self, c: char, size: f64, style: &str) -> f64 {
        let size = if size.is_finite() { size.clamp(0.0, 500.0) } else { 14.0 };
        self.glyph(face(style), c).advance * size
    }
    /// A straight line for the app mode.
    pub fn ui_line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, w: f64, c: &str) {
        if [x1, y1, x2, y2, w].iter().all(|v| v.is_finite()) && w > 0.0 {
            self.stroke(&[Seg::M((x1, y1)), Seg::L((x2, y2))], w, paint(c));
        }
    }

    fn blend(&mut self, k: &Mask, p: Paint) {
        for y in 0..k.h {
            let py = k.y + y as i64;
            if py < 0 || py >= self.h as i64 {
                continue;
            }
            let mut c = p.a;
            if let Some(b) = p.b.filter(|_| !p.across) {
                let t = (y as f32 + 0.5) / k.h as f32;
                for i in 0..4 {
                    c[i] += (b[i] - c[i]) * t;
                }
            }
            let solid = c[3] >= 1.0;
            let full = pack(c, 1.0);
            for x in 0..k.w {
                let a = k.v[y * k.w + x];
                let px = k.x + x as i64;
                if a < 0.002 || px < 0 || px >= self.w as i64 {
                    continue;
                }
                if let Some(b) = p.b.filter(|_| p.across) {
                    let t = (x as f32 + 0.5) / k.w as f32;
                    c = std::array::from_fn(|i| p.a[i] + (b[i] - p.a[i]) * t);
                }
                let d = &mut self.px[py as usize * self.w + px as usize];
                *d = if solid && a > 0.998 && !p.across { full } else { over(*d, pack(c, a)) };
            }
        }
    }
    fn fill(&mut self, segs: &[Seg], p: Paint) {
        if let Some(k) = cover(&flatten(segs), (self.w, self.h)) {
            self.blend(&k, p);
        }
        self.record(segs, p, None);
    }
    fn stroke(&mut self, segs: &[Seg], width: f64, p: Paint) {
        let r = (width * self.m.size() / 2.0).max(0.25);
        if let Some(k) = cover_line(&flatten(segs), r, (self.w, self.h)) {
            self.blend(&k, p);
        }
        self.record(segs, p, Some(r * 2.0));
    }
    fn record(&mut self, segs: &[Seg], p: Paint, width: Option<f64>) {
        let Some(o) = &mut self.svg else { return };
        let s = self.base.0[0];
        let n = |v: f64| {
            let t = format!("{:.3}", v / s);
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        let q = |p: Pt| format!("{} {}", n(p.0), n(p.1));
        let mut d = String::new();
        for g in segs {
            let _ = match g {
                Seg::M(a) => write!(d, "M{}", q(*a)),
                Seg::L(a) => write!(d, "L{}", q(*a)),
                Seg::C(a, b, c) => write!(d, "C{} {} {}", q(*a), q(*b), q(*c)),
                Seg::Z => write!(d, "Z"),
            };
        }
        let alpha = |c: Rgba, name: &str| if c[3] < 1.0 { format!(" {name}=\"{:.3}\"", c[3]) } else { String::new() };
        let what = if width.is_some() { "stroke" } else { "fill" };
        let (color, clear) = match p.b {
            None => (hex(p.a), alpha(p.a, &format!("{what}-opacity"))),
            Some(b) => {
                self.grads += 1;
                let id = self.grads;
                let _ = writeln!(
                    o,
                    "  <linearGradient id=\"g{id}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop stop-color=\"{}\"{}/><stop offset=\"1\" stop-color=\"{}\"{}/></linearGradient>",
                    hex(p.a),
                    alpha(p.a, "stop-opacity"),
                    hex(b),
                    alpha(b, "stop-opacity")
                );
                (format!("url(#g{id})"), String::new())
            }
        };
        let _ = match width {
            None => writeln!(o, "  <path d=\"{d}\" fill=\"{color}\"{clear}/>"),
            Some(w) => writeln!(
                o,
                "  <path d=\"{d}\" fill=\"none\" stroke=\"{color}\"{clear} stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                n(w)
            ),
        };
    }
    fn shape(&mut self, segs: &[Seg], p: Paint) {
        let v: Vec<Seg> = segs.iter().map(|s| self.m.seg(*s)).collect();
        self.fill(&v, p);
    }

    fn glyph(&mut self, f: Face, c: char) -> &Glyph {
        self.glyphs.entry((f, c)).or_insert_with(|| font::glyph(f, c))
    }
    fn metric(&mut self, f: Face) -> (f64, f64) {
        *self.metrics.entry(f).or_insert_with(|| font::metrics(f))
    }
    fn text(&mut self, x: f64, y: f64, t: &str, size: f64, s: &str) {
        let (f, p) = (face(s), paint(s));
        let up = self.metric(f).0 * size;
        let (mut x, y) = (x, y + up);
        let quick = self.m.straight() && self.svg.is_none() && self.m.0[0] == self.m.0[3] && self.m.0[0] > 0.0;
        let real = size * self.m.0[0];
        if self.ready.len() > 20_000 {
            self.ready.clear();
        }
        let (top, high) = (y - up, ((up + self.metric(f).1 * size) * self.m.0[3]).ceil() / self.m.0[3]);
        for c in t.chars() {
            if let Some((paths, at, lines)) = crate::icon_shape(c) {
                // An icon is as high as the line, and stands on two narrow letters.
                if at == 0 {
                    let side = high * lines as f64;
                    let list: Vec<&str> = paths.split('|').collect();
                    self.icon(x, top, side, s, &list);
                }
                x += high - self.glyph(f, ' ').advance * size * (2 * lines - 1) as f64;
                continue;
            }
            let adv = self.glyph(f, c).advance * size;
            if let Some((r, a)) = block(c).filter(|_| f.mono && self.m.straight()) {
                let q = |x: f64, y: f64| {
                    let p = self.m.at((x, y));
                    (p.0.round(), p.1.round())
                };
                let (a0, b0) = (q(x + r[0] * adv, top + r[1] * high), q(x + r[2] * adv, top + r[3] * high));
                let mut p = p;
                p.a[3] *= a;
                self.fill(&[Seg::M(a0), Seg::L((b0.0, a0.1)), Seg::L(b0), Seg::L((a0.0, b0.1)), Seg::Z], p);
            } else if c != ' ' {
                if quick && real < 200.0 {
                    let at = self.m.at((x, y));
                    let part = ((at.0 - at.0.floor()) * 4.0) as u8;
                    let key = (f, c, real.to_bits(), part);
                    if !self.ready.contains_key(&key) {
                        // Drawn in the middle of an area that is surely big enough.
                        let mid = (real * 3.0).ceil();
                        let m = Mat([real, 0.0, 0.0, real, mid + part as f64 / 4.0, mid]);
                        let segs: Vec<Seg> = self.glyph(f, c).segs.iter().map(|s| m.seg(*s)).collect();
                        let k = cover(&flatten(&segs), (mid as usize * 3, mid as usize * 2)).map(|mut k| {
                            k.x -= mid as i64;
                            k.y -= mid as i64;
                            std::rc::Rc::new(k)
                        });
                        self.ready.insert(key, k);
                    }
                    if let Some(k) = self.ready[&key].clone() {
                        let k = Mask { x: k.x + at.0.floor() as i64, y: k.y + at.1.round() as i64, w: k.w, h: k.h, v: vec![] }.with(&k);
                        self.blend_at(&k.0, k.1, p);
                    }
                } else {
                    let m = self.m.then([size, 0.0, 0.0, size, x, y]);
                    let segs: Vec<Seg> = self.glyph(f, c).segs.iter().map(|s| m.seg(*s)).collect();
                    self.fill(&segs, p);
                }
            }
            x += adv;
        }
    }
    /// `blend` for a mask that is stored elsewhere.
    fn blend_at(&mut self, at: &Mask, k: &Mask, p: Paint) {
        let c = p.a;
        for y in 0..k.h {
            let py = at.y + y as i64;
            if py < 0 || py >= self.h as i64 {
                continue;
            }
            for x in 0..k.w {
                let a = k.v[y * k.w + x];
                let px = at.x + x as i64;
                if a < 0.004 || px < 0 || px >= self.w as i64 {
                    continue;
                }
                let d = &mut self.px[py as usize * self.w + px as usize];
                *d = over(*d, pack(c, a));
            }
        }
    }

    /// Average color of an area: red, green, blue, alpha, each 0 to 255.
    pub fn sample(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> [u32; 4] {
        let (a, b) = ((x0 as usize).min(self.w), (y0 as usize).min(self.h));
        let (c, d) = ((x1.ceil() as usize).min(self.w), (y1.ceil() as usize).min(self.h));
        let mut s = [0u64; 4];
        let mut n = 0;
        for y in b..d {
            for v in &self.px[y * self.w + a..y * self.w + c] {
                for (i, k) in [16, 8, 0, 24].into_iter().enumerate() {
                    s[i] += (v >> k & 255) as u64;
                }
                n += 1;
            }
        }
        if n == 0 || s[3] == 0 {
            return [0; 4];
        }
        // Undo the multiplication by alpha.
        let c = |i: usize| (s[i] * 255 / s[3]).min(255) as u32;
        [c(0), c(1), c(2), (s[3] / n) as u32]
    }

    /// The picture as text, one letter for the closest color.
    /// Pixels for a point given in the units the mouse uses.
    pub fn to_px(&self, x: f64, y: f64) -> (f64, f64) {
        let k = self.base.0[0];
        (x * k, y * k)
    }

    pub fn look(&self, cols: usize) -> String {
        let cols = cols.clamp(1, 200);
        let cw = self.w as f64 / cols as f64;
        let rows = ((self.h as f64 / cw / 2.0).round() as usize).max(1);
        let rh = self.h as f64 / rows as f64;
        const NAMES: [(char, &str); 13] = [
            ('k', "black"), ('r', "red"), ('g', "green"), ('y', "yellow"), ('b', "blue"), ('m', "magenta"), ('c', "cyan"), ('w', "white"),
            ('a', "gray"), ('o', "orange"), ('i', "pink"), ('p', "purple"), ('n', "brown"),
        ];
        let mut used = vec![];
        let mut o = String::new();
        for y in 0..rows {
            let mut line = String::new();
            for x in 0..cols {
                let s = self.sample(x as f64 * cw, y as f64 * rh, (x + 1) as f64 * cw, (y + 1) as f64 * rh);
                if s[3] < 64 {
                    line.push(' ');
                    continue;
                }
                let far = |c: &&(char, &str)| {
                    let v = COLORS.iter().find(|k| k.0 == c.1).unwrap().1;
                    (0..3).map(|i| ((v >> (16 - 8 * i) & 255) as i64 - s[i as usize] as i64).pow(2)).sum::<i64>()
                };
                let c = NAMES.iter().min_by_key(far).unwrap();
                if !used.contains(c) {
                    used.push(*c);
                }
                line.push(c.0);
            }
            o += line.trim_end();
            o.push('\n');
        }
        let names: Vec<String> = used.iter().map(|c| format!("{} {}", c.0, c.1)).collect();
        o + &format!("({})\n", if names.is_empty() { "empty".into() } else { names.join(", ") })
    }

    /// The picture as SVG, with `more` in its first tag.
    pub fn svg(&self, more: &str) -> Option<String> {
        let s = self.svg.as_ref()?;
        let k = self.base.0[0];
        let (w, h) = (self.w as f64 / k, self.h as f64 / k);
        Some(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\"{more}>\n{s}</svg>\n"))
    }
    pub fn save(&self, path: &str) -> bool {
        let data = if path.ends_with(".svg") {
            let Some(s) = self.svg("") else { return false };
            s.into_bytes()
        } else if path.ends_with(".png") {
            self.png()
        } else {
            return false;
        };
        std::fs::write(path, data).is_ok()
    }
    fn png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity((self.w * 4 + 1) * self.h);
        for l in self.px.chunks(self.w.max(1)) {
            raw.push(0);
            for v in l {
                let a = v >> 24;
                let c = |k: u32| if a == 0 { 0 } else { ((v >> k & 255) * 255 / a).min(255) as u8 };
                raw.extend([c(16), c(8), c(0), a as u8]);
            }
        }
        // Stored without compression, which every reader accepts.
        let mut z = vec![0x78, 1];
        let mut parts = raw.chunks(65535).peekable();
        while let Some(p) = parts.next() {
            z.push(parts.peek().is_none() as u8);
            z.extend((p.len() as u16).to_le_bytes());
            z.extend((!(p.len() as u16)).to_le_bytes());
            z.extend(p);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for x in &raw {
            a = (a + *x as u32) % 65521;
            b = (b + a) % 65521;
        }
        z.extend((b << 16 | a).to_be_bytes());
        let table: Vec<u32> = (0..256u32).map(|n| (0..8).fold(n, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ c >> 1 } else { c >> 1 })).collect();
        let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut part = |name: &[u8], d: &[u8]| {
            o.extend((d.len() as u32).to_be_bytes());
            let body = [name, d].concat();
            let crc = !body.iter().fold(!0u32, |c, x| table[((c ^ *x as u32) & 255) as usize] ^ c >> 8);
            o.extend(body);
            o.extend(crc.to_be_bytes());
        };
        let mut head = vec![];
        head.extend((self.w as u32).to_be_bytes());
        head.extend((self.h as u32).to_be_bytes());
        head.extend([8, 6, 0, 0, 0]);
        part(b"IHDR", &head);
        part(b"IDAT", &z);
        part(b"IEND", &[]);
        o
    }
}
impl Mask {
    fn with(self, k: &Mask) -> (Mask, &Mask) {
        (self, k)
    }
}

fn hex(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", (c[0] * 255.0).round() as u8, (c[1] * 255.0).round() as u8, (c[2] * 255.0).round() as u8)
}
fn pack(c: Rgba, k: f32) -> u32 {
    let a = c[3] * k;
    let q = |v: f32| (v * a * 255.0 + 0.5) as u32;
    ((a * 255.0 + 0.5) as u32) << 24 | q(c[0]) << 16 | q(c[1]) << 8 | q(c[2])
}
/// `s` drawn over `d`; both are multiplied by alpha.
fn over(d: u32, s: u32) -> u32 {
    let k = 255 - (s >> 24);
    let half = |v: u32| {
        let t = (v & 0xff00ff) * k + 0x800080;
        ((t + (t >> 8 & 0xff00ff)) >> 8) & 0xff00ff
    };
    s.wrapping_add(half(d)).wrapping_add(half(d >> 8) << 8)
}
/// Block letters fill parts of a cell, without a gap to the next one: left,
/// top, right, bottom and how solid it is.
fn block(c: char) -> Option<([f64; 4], f32)> {
    let n = c as u32;
    Some(match n {
        0x2580 => ([0.0, 0.0, 1.0, 0.5], 1.0),
        0x2581..=0x2588 => ([0.0, 1.0 - (n - 0x2580) as f64 / 8.0, 1.0, 1.0], 1.0),
        0x2589..=0x258f => ([0.0, 0.0, (0x2590 - n) as f64 / 8.0, 1.0], 1.0),
        // Fine lines at the upper and at the right edge.
        0x2594 => ([0.0, 0.0, 1.0, 0.06], 1.0),
        0x2595 => ([0.88, 0.0, 1.0, 1.0], 1.0),
        0x2590 => ([0.5, 0.0, 1.0, 1.0], 1.0),
        0x2591..=0x2593 => ([0.0, 0.0, 1.0, 1.0], (n - 0x2590) as f32 / 4.0),
        _ => return None,
    })
}
fn face(s: &str) -> Face {
    let has = |w: &str| s.split_whitespace().any(|x| x == w);
    Face { mono: has("mono"), bold: has("bold"), italic: has("italic") }
}

#[cfg(windows)]
mod font {
    //! Letter shapes from the fonts of Windows.
    use super::{Face, Glyph, Seg};
    use std::ffi::c_void;
    type H = *mut c_void;
    #[repr(C)]
    #[derive(Default)]
    struct Metrics {
        w: u32,
        h: u32,
        x: i32,
        y: i32,
        dx: i16,
        dy: i16,
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(h: H) -> H;
        fn SelectObject(dc: H, o: H) -> H;
        fn CreateFontW(h: i32, w: i32, e: i32, o: i32, weight: i32, i: u32, u: u32, s: u32, set: u32, op: u32, cp: u32, q: u32, pf: u32, n: *const u16) -> H;
        fn GetTextFaceW(dc: H, n: i32, o: *mut u16) -> i32;
        fn GetGlyphIndicesW(dc: H, s: *const u16, n: i32, o: *mut u16, f: u32) -> u32;
        fn GetGlyphOutlineW(dc: H, c: u32, f: u32, m: *mut Metrics, n: u32, b: *mut c_void, t: *const [u32; 4]) -> u32;
        fn GetTextMetricsW(dc: H, m: *mut [i32; 16]) -> i32;
    }
    /// Shapes are read at this size and scaled later.
    const EM: i32 = 2048;
    thread_local!(static FONTS: std::cell::RefCell<std::collections::HashMap<(Face, &'static str), Option<usize>>> = Default::default());

    /// A device with the font selected, or none if it is not installed.
    fn open(f: Face, name: &'static str) -> Option<H> {
        FONTS.with(|m| {
            *m.borrow_mut().entry((f, name)).or_insert_with(|| unsafe {
                let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
                let dc = CreateCompatibleDC(std::ptr::null_mut());
                let h = CreateFontW(-EM, 0, 0, 0, if f.bold { 700 } else { 400 }, f.italic as u32, 0, 0, 1, 0, 0, 0, 0, w.as_ptr());
                SelectObject(dc, h);
                let mut got = [0u16; 64];
                let n = GetTextFaceW(dc, 64, got.as_mut_ptr());
                (String::from_utf16_lossy(&got[..(n - 1).max(0) as usize]) == name).then_some(dc as usize)
            })
        })
        .map(|d| d as H)
    }
    fn names(f: Face) -> [&'static str; 8] {
        let mine = *CHOSEN.lock().unwrap();
        let (a, b) = if f.mono { (if mine.is_empty() { "Cascadia Mono" } else { mine }, "Consolas") } else { ("Segoe UI", "Arial") };
        [a, b, "Segoe UI Symbol", "Cascadia Mono", "Consolas", "Segoe UI Emoji", "MS Gothic", "Courier New"]
    }
    /// The font that the program chose for `mono`.
    pub static CHOSEN: std::sync::Mutex<&'static str> = std::sync::Mutex::new("");
    /// False if it is not installed.
    pub fn choose(name: &str) -> bool {
        static KNOWN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(vec![]);
        let mut g = KNOWN.lock().unwrap();
        let name = g.iter().copied().find(|n| *n == name).unwrap_or_else(|| {
            let n: &'static str = Box::leak(name.into());
            g.push(n);
            n
        });
        let ok = name.is_empty() || name.len() < 32 && open(Face { mono: true, bold: false, italic: false }, name).is_some();
        if ok {
            *CHOSEN.lock().unwrap() = name;
        }
        ok
    }
    pub fn metrics(f: Face) -> (f64, f64) {
        for n in names(f) {
            if let Some(dc) = open(f, n) {
                let mut m = [0i32; 16];
                unsafe { GetTextMetricsW(dc, &mut m) };
                return (m[1] as f64 / EM as f64, m[2] as f64 / EM as f64);
            }
        }
        (0.8, 0.2)
    }
    pub fn glyph(f: Face, c: char) -> Glyph {
        let mut b = [0u16; 2];
        let one = c.encode_utf16(&mut b).len() == 1;
        for n in names(f) {
            let Some(dc) = open(f, n).filter(|_| one) else { continue };
            let mut i = 0u16;
            unsafe { GetGlyphIndicesW(dc, b.as_ptr(), 1, &mut i, 1) };
            if i != 0xffff {
                let mut g = read(dc, i);
                // Letters borrowed from another font keep the width of the column.
                if f.mono {
                    let wide = unicode_width::UnicodeWidthChar::width(c).unwrap_or(1).max(1) as f64;
                    g.advance = open(f, names(f)[0]).or(open(f, names(f)[1])).map_or(0.6, |d| advance(d, 'M')) * wide;
                }
                return g;
            }
        }
        // An empty box for a letter that no font has.
        let q = [(0.1, 0.0), (0.5, 0.0), (0.5, -0.7), (0.1, -0.7), (0.15, -0.05), (0.15, -0.65), (0.45, -0.65), (0.45, -0.05)];
        let mut segs = vec![];
        for r in q.chunks(4) {
            segs.extend([Seg::M(r[0]), Seg::L(r[1]), Seg::L(r[2]), Seg::L(r[3]), Seg::Z]);
        }
        Glyph { advance: 0.6, segs }
    }
    fn advance(dc: H, c: char) -> f64 {
        let mut i = 0u16;
        unsafe { GetGlyphIndicesW(dc, &(c as u16), 1, &mut i, 1) };
        read(dc, i).advance
    }
    fn read(dc: H, i: u16) -> Glyph {
        const ONE: [u32; 4] = [1 << 16, 0, 0, 1 << 16];
        // Outlines by glyph number, without fitting to pixels.
        const HOW: u32 = 2 | 0x80 | 0x100;
        let mut m = Metrics::default();
        let k = 1.0 / EM as f64;
        let n = unsafe { GetGlyphOutlineW(dc, i as u32, HOW, &mut m, 0, std::ptr::null_mut(), &ONE) };
        let mut segs = vec![];
        if n != u32::MAX && n > 0 {
            let mut b = vec![0u32; n.div_ceil(4) as usize];
            unsafe { GetGlyphOutlineW(dc, i as u32, HOW, &mut m, n, b.as_mut_ptr() as *mut c_void, &ONE) };
            let b: Vec<u8> = b.iter().flat_map(|v| v.to_le_bytes()).collect();
            let u = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
            let num = |i: usize| u(i) as i32 as f64 / 65536.0 * k;
            let pt = |i: usize| (num(i), -num(i + 4));
            let mut at = 0;
            while at + 16 <= n as usize {
                let end = at + u(at) as usize;
                let mut p = pt(at + 8);
                segs.push(Seg::M(p));
                at += 16;
                while at + 4 <= end {
                    let kind = u(at) & 0xffff;
                    let count = (u(at) >> 16) as usize;
                    let v: Vec<_> = (0..count).map(|j| pt(at + 4 + 8 * j)).collect();
                    at += 4 + 8 * count;
                    if kind == 1 {
                        segs.extend(v.iter().map(|q| Seg::L(*q)));
                    } else {
                        // Points between two controls are half way.
                        for j in 0..count.saturating_sub(1) {
                            let c = v[j];
                            let e = if j + 2 == count { v[j + 1] } else { ((c.0 + v[j + 1].0) / 2.0, (c.1 + v[j + 1].1) / 2.0) };
                            let mix = |a: (f64, f64)| (a.0 + (c.0 - a.0) * 2.0 / 3.0, a.1 + (c.1 - a.1) * 2.0 / 3.0);
                            segs.push(Seg::C(mix(p), mix(e), e));
                            p = e;
                        }
                    }
                    p = v.last().copied().unwrap_or(p);
                }
                segs.push(Seg::Z);
            }
        }
        Glyph { advance: m.dx as f64 * k, segs }
    }
}
#[cfg(not(windows))]
mod font {
    //! There is no font reader for other systems yet: letters are empty boxes.
    use super::{Face, Glyph, Seg};
    pub fn choose(name: &str) -> bool {
        name.is_empty()
    }
    pub fn metrics(_: Face) -> (f64, f64) {
        (0.8, 0.2)
    }
    pub fn glyph(_: Face, _: char) -> Glyph {
        Glyph { advance: 0.6, segs: vec![Seg::M((0.1, 0.0)), Seg::L((0.5, 0.0)), Seg::L((0.5, -0.7)), Seg::L((0.1, -0.7)), Seg::Z] }
    }
}

/// Reads the `d` text of an SVG path. On an error, gives the part before it,
/// the place of the error in letters and what is wrong.
/// A line of a ready icon can have a color of its own: `#ffffff M4 12h16`.
pub fn own_color<'a>(t: &'a str, c: &'a str) -> (&'a str, &'a str) {
    t.split_once(' ').filter(|x| x.0.len() >= 7 && x.0.starts_with('#')).unwrap_or((c, t))
}
pub fn svg_path(d: &str) -> (Vec<Seg>, Option<(usize, String)>) {
    let b: Vec<char> = d.chars().collect();
    let mut o: Vec<Seg> = vec![];
    let mut i = 0;
    let gap = |i: &mut usize| {
        while b.get(*i).is_some_and(|c| c.is_whitespace() || *c == ',') {
            *i += 1;
        }
    };
    let number = |i: &mut usize| -> Option<f64> {
        gap(i);
        let from = *i;
        let digits = |i: &mut usize| {
            let a = *i;
            while b.get(*i).is_some_and(|c| c.is_ascii_digit()) {
                *i += 1;
            }
            *i > a
        };
        if matches!(b.get(*i), Some('-' | '+')) {
            *i += 1;
        }
        let mut some = digits(i);
        if b.get(*i) == Some(&'.') {
            *i += 1;
            some |= digits(i);
        }
        if !some {
            *i = from;
            return None;
        }
        if matches!(b.get(*i), Some('e' | 'E')) {
            let e = *i;
            *i += 1;
            if matches!(b.get(*i), Some('-' | '+')) {
                *i += 1;
            }
            if !digits(i) {
                *i = e;
            }
        }
        b[from..*i].iter().collect::<String>().parse().ok()
    };
    // The pen, the start of this part, and the last control point with its kind.
    let (mut p, mut start, mut ctl): (Pt, Pt, (char, Pt)) = ((0.0, 0.0), (0.0, 0.0), (' ', (0.0, 0.0)));
    loop {
        gap(&mut i);
        let Some(&letter) = b.get(i) else { return (o, None) };
        let at = i;
        let up = letter.to_ascii_uppercase();
        let count = match up {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'C' => 6,
            'S' | 'Q' => 4,
            'A' => 7,
            'Z' => 0,
            _ => return (o, Some((at, format!("`{letter}` is not a path command")))),
        };
        if o.is_empty() && up != 'M' {
            return (o, Some((at, "a path starts with `M`".into())));
        }
        i += 1;
        let mut first = true;
        loop {
            let mut v = [0.0; 7];
            for k in 0..count {
                // The two flags of an arc may stand without a gap: `a2 2 0 012 2`.
                let n = if up == 'A' && (k == 3 || k == 4) {
                    gap(&mut i);
                    match b.get(i) {
                        Some('0') => Some(0.0),
                        Some('1') => Some(1.0),
                        _ => None,
                    }
                    .inspect(|_| i += 1)
                } else {
                    number(&mut i)
                };
                let Some(n) = n else {
                    let what = if up == 'A' && (k == 3 || k == 4) { "0 or 1".into() } else { format!("{count} number{}", if count == 1 { "" } else { "s" }) };
                    return (o, Some((i.min(b.len().saturating_sub(1)), format!("`{letter}` needs {what} here"))));
                };
                v[k] = n;
            }
            let rel = if letter.is_ascii_lowercase() { p } else { (0.0, 0.0) };
            let q = |k: usize| (v[k] + rel.0, v[k + 1] + rel.1);
            let mirror = |kinds: &str| if kinds.contains(ctl.0) { (2.0 * p.0 - ctl.1.0, 2.0 * p.1 - ctl.1.1) } else { p };
            let mix = |a: Pt, c: Pt| (a.0 + (c.0 - a.0) * 2.0 / 3.0, a.1 + (c.1 - a.1) * 2.0 / 3.0);
            // After closing, drawing goes on from the start of the part.
            if matches!(o.last(), Some(Seg::Z)) && !matches!(up, 'M' | 'Z') {
                o.push(Seg::M(p));
            }
            let mut c = p;
            let end = match up {
                'M' => q(0),
                'L' => q(0),
                'H' => (v[0] + rel.0, p.1),
                'V' => (p.0, v[0] + rel.1),
                'C' => {
                    c = q(2);
                    o.push(Seg::C(q(0), c, q(4)));
                    q(4)
                }
                'S' => {
                    let a = mirror("CS");
                    c = q(0);
                    o.push(Seg::C(a, c, q(2)));
                    q(2)
                }
                'Q' | 'T' => {
                    let e = if up == 'Q' { q(2) } else { q(0) };
                    c = if up == 'Q' { q(0) } else { mirror("QT") };
                    o.push(Seg::C(mix(p, c), mix(e, c), e));
                    e
                }
                'A' => {
                    arc(&mut o, p, v[0], v[1], v[2], v[3] != 0.0, v[4] != 0.0, q(5));
                    q(5)
                }
                _ => start,
            };
            match up {
                // More pairs after a move are lines.
                'M' if first => {
                    o.push(Seg::M(end));
                    start = end;
                }
                'M' | 'L' | 'H' | 'V' => o.push(Seg::L(end)),
                'Z' => o.push(Seg::Z),
                _ => {}
            }
            (p, ctl, first) = (end, (up, c), false);
            gap(&mut i);
            if count == 0 || !b.get(i).is_some_and(|c| c.is_ascii_digit() || "+-.".contains(*c)) {
                break;
            }
        }
    }
}
/// A part of an ellipse, as curves of at most a quarter each.
#[allow(clippy::too_many_arguments)]
fn arc(o: &mut Vec<Seg>, p: Pt, rx: f64, ry: f64, turn: f64, large: bool, sweep: bool, e: Pt) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if p == e {
        return;
    }
    if rx == 0.0 || ry == 0.0 {
        o.push(Seg::L(e));
        return;
    }
    let (s, c) = turn.to_radians().sin_cos();
    let (dx, dy) = ((p.0 - e.0) / 2.0, (p.1 - e.1) / 2.0);
    let (x, y) = (c * dx + s * dy, -s * dx + c * dy);
    // A radius that is too small grows until the arc fits.
    let l = (x / rx).powi(2) + (y / ry).powi(2);
    if l > 1.0 {
        (rx, ry) = (rx * l.sqrt(), ry * l.sqrt());
    }
    let (a, b, q) = ((rx * ry).powi(2), (rx * y).powi(2), (ry * x).powi(2));
    let k = ((a - b - q) / (b + q)).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let mid = (c * cx - s * cy + (p.0 + e.0) / 2.0, s * cx + c * cy + (p.1 + e.1) / 2.0);
    let from = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut way = ((-y - cy) / ry).atan2((-x - cx) / rx) - from;
    if sweep && way < 0.0 {
        way += std::f64::consts::TAU;
    } else if !sweep && way > 0.0 {
        way -= std::f64::consts::TAU;
    }
    let n = (way.abs() / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().max(1.0);
    let step = way / n;
    let h = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |x: f64, y: f64| (mid.0 + c * rx * x - s * ry * y, mid.1 + s * rx * x + c * ry * y);
    for i in 0..n as usize {
        let (a, b) = (from + step * i as f64, from + step * (i + 1) as f64);
        let end = if i + 1 == n as usize { e } else { at(b.cos(), b.sin()) };
        o.push(Seg::C(at(a.cos() - h * a.sin(), a.sin() + h * a.cos()), at(b.cos() + h * b.sin(), b.sin() - h * b.cos()), end));
    }
}

// ---- called by programs ----

/// An icon of lines, like the outline icons of SVG: paths in a square of 24
/// units, lines 2 units wide with round ends.
pub extern "C" fn draw_icon(x: f64, y: f64, size: f64, c: P, paths: P) {
    let paths: Vec<&str> = unsafe { crate::items(paths) }.iter().map(|v| s(*v as P)).collect();
    with(|d| {
        let (old, p) = (d.m, paint(s(c)));
        let k = size / 24.0;
        d.m = d.m.then([k, 0.0, 0.0, k, x, y]);
        // The picture keeps the paths as they were written.
        let svg = d.svg.take();
        for t in &paths {
            let (own, t) = own_color(t, "");
            let v: Vec<Seg> = svg_path(t).0.iter().map(|g| d.m.seg(*g)).collect();
            d.stroke(&v, 2.0, if own.is_empty() { p } else { paint(own) });
        }
        d.svg = svg;
        if let Some(o) = &mut d.svg {
            let b = d.base.0[0];
            let m = d.m.0.map(|v| (v / b * 1000.0).round() / 1000.0);
            let place = if m == [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] { String::new() } else { format!(" transform=\"matrix({} {} {} {} {} {})\"", m[0], m[1], m[2], m[3], m[4], m[5]) };
            let clear = if p.a[3] < 1.0 { format!(" stroke-opacity=\"{:.3}\"", p.a[3]) } else { String::new() };
            let _ = writeln!(
                o,
                "  <g fill=\"none\" stroke=\"{}\"{clear} stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{place}>",
                hex(p.a)
            );
            for t in &paths {
                let (own, t) = own_color(t, "");
                let own = if own.is_empty() { String::new() } else { format!(" stroke=\"{own}\"") };
                let t = t.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
                let _ = writeln!(o, "    <path{own} d=\"{t}\"/>");
            }
            *o += "  </g>\n";
        }
        d.m = old;
    });
}
/// Adds an SVG path to the current one; `fill` or `stroke` draws it.
pub extern "C" fn draw_path(t: P) {
    with(|d| {
        let v = svg_path(s(t)).0;
        d.path.extend(v.iter().map(|g| d.m.seg(*g)));
    });
}

pub fn with<T>(f: impl FnOnce(&mut Draw) -> T) -> T {
    let new = || {
        let mut d = Draw::new(800, 600, 1.0);
        d.svg = Some(String::new());
        d
    };
    // Every visitor of a website draws a picture of their own.
    thread_local!(static MINE: std::cell::RefCell<Option<Draw>> = const { std::cell::RefCell::new(None) });
    if crate::page::inside() {
        return MINE.with_borrow_mut(|g| f(g.get_or_insert_with(new)));
    }
    f(DRAW.lock().unwrap().get_or_insert_with(new))
}
fn s<'a>(p: P) -> &'a str {
    unsafe { st(p) }
}
/// A quarter circle as a curve.
const Q: f64 = 0.552_284_75;
fn round(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) -> Vec<Seg> {
    let (a, b) = (rx * (1.0 - Q), ry * (1.0 - Q));
    let (r, d) = (x + w, y + h);
    vec![
        Seg::M((x + rx, y)),
        Seg::L((r - rx, y)),
        Seg::C((r - a, y), (r, y + b), (r, y + ry)),
        Seg::L((r, d - ry)),
        Seg::C((r, d - b), (r - a, d), (r - rx, d)),
        Seg::L((x + rx, d)),
        Seg::C((x + a, d), (x, d - b), (x, d - ry)),
        Seg::L((x, y + ry)),
        Seg::C((x, y + b), (x + a, y), (x + rx, y)),
        Seg::Z,
    ]
}

pub extern "C" fn draw_canvas(w: f64, h: f64, scale: f64) {
    let ok = |v: f64, max: f64| if v.is_finite() { v.clamp(0.01, max) } else { 1.0 };
    let k = ok(scale, 1000.0);
    let px = |v: f64| ((ok(v, 16384.0) * k).round() as usize).clamp(1, 16384);
    let mut d = Draw::new(px(w), px(h), k);
    d.svg = Some(String::new());
    with(|old| *old = d);
}
pub extern "C" fn draw_clear(c: P) {
    with(|d| {
        let p = paint(s(c));
        if let Some(o) = &mut d.svg {
            o.clear();
        }
        let (w, h) = (d.w as f64, d.h as f64);
        d.px.fill(if p.b.is_none() { pack(p.a, 1.0) } else { 0 });
        if p.b.is_some() || (d.svg.is_some() && p.a[3] > 0.0) {
            d.fill(&[Seg::M((0.0, 0.0)), Seg::L((w, 0.0)), Seg::L((w, h)), Seg::L((0.0, h)), Seg::Z], p);
        }
    });
}
pub extern "C" fn draw_rect(x: f64, y: f64, w: f64, h: f64, c: P) {
    with(|d| {
        let mut v = [Seg::M((x, y)), Seg::L((x + w, y)), Seg::L((x + w, y + h)), Seg::L((x, y + h)), Seg::Z].map(|g| d.m.seg(g));
        // Straight rectangles meet at whole pixels, without a gap.
        if d.m.straight() && d.svg.is_none() {
            for g in &mut v {
                if let Seg::M(p) | Seg::L(p) = g {
                    *p = (p.0.round(), p.1.round());
                }
            }
        }
        d.fill(&v, paint(s(c)));
    });
}
pub extern "C" fn draw_round(x: f64, y: f64, w: f64, h: f64, r: f64, c: P) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    with(|d| d.shape(&round(x, y, w, h, r, r), paint(s(c))));
}
pub extern "C" fn draw_circle(x: f64, y: f64, r: f64, c: P) {
    with(|d| d.shape(&round(x - r, y - r, 2.0 * r, 2.0 * r, r, r), paint(s(c))));
}
pub extern "C" fn draw_line(x: f64, y: f64, x2: f64, y2: f64, w: f64, c: P) {
    with(|d| {
        let v = [Seg::M((x, y)), Seg::L((x2, y2))].map(|g| d.m.seg(g));
        d.stroke(&v, w, paint(s(c)));
    });
}
fn add(g: Seg) {
    with(|d| {
        // A path that does not say where it starts, starts at its first point.
        if d.path.is_empty() && !matches!(g, Seg::M(_)) {
            if let Seg::L(p) | Seg::C(p, ..) = g {
                d.path.push(d.m.seg(Seg::M(p)));
            }
        }
        d.path.push(d.m.seg(g));
    });
}
pub extern "C" fn draw_start(x: f64, y: f64) {
    add(Seg::M((x, y)));
}
pub extern "C" fn draw_to(x: f64, y: f64) {
    add(Seg::L((x, y)));
}
pub extern "C" fn draw_curve(a: f64, b: f64, c: f64, d: f64, x: f64, y: f64) {
    add(Seg::C((a, b), (c, d), (x, y)));
}
pub extern "C" fn draw_close() {
    add(Seg::Z);
}
pub extern "C" fn draw_fill(c: P) {
    with(|d| {
        let v = std::mem::take(&mut d.path);
        d.fill(&v, paint(s(c)));
    });
}
pub extern "C" fn draw_stroke(w: f64, c: P) {
    with(|d| {
        let v = std::mem::take(&mut d.path);
        d.stroke(&v, w, paint(s(c)));
    });
}
pub extern "C" fn draw_text(x: f64, y: f64, t: P, size: f64, c: P) {
    if size > 0.0 && size < 5000.0 && x.is_finite() && y.is_finite() {
        with(|d| d.text(x, y, s(t), size, s(c)));
    }
}
pub extern "C" fn draw_text_width(t: P, size: f64, c: P) -> f64 {
    with(|d| s(t).chars().map(|k| d.glyph(face(s(c)), k).advance * size).sum::<f64>() + 0.0)
}
/// The font of `mono` text; "" is the usual one.
pub extern "C" fn draw_font(n: P) -> i64 {
    let ok = font::choose(s(n));
    if ok {
        with(|d| {
            d.glyphs.clear();
            d.ready.clear();
            d.metrics.clear();
        });
    }
    ok as i64
}
/// The nearest edge between two dots of the screen, for areas that touch without a seam.
pub extern "C" fn draw_snap(x: f64) -> f64 {
    with(|d| {
        let k = d.m.size();
        if k > 0.0 { (x * k).round() / k } else { x }
    })
}
pub extern "C" fn draw_text_height(size: f64, c: P) -> f64 {
    with(|d| {
        let (a, b) = d.metric(face(s(c)));
        (a + b) * size
    })
}
pub extern "C" fn draw_push() {
    with(|d| d.stack.push(d.m));
}
pub extern "C" fn draw_pop() {
    with(|d| d.m = d.stack.pop().unwrap_or(d.base));
}
pub extern "C" fn draw_shift(x: f64, y: f64) {
    with(|d| d.m = d.m.then([1.0, 0.0, 0.0, 1.0, x, y]));
}
pub extern "C" fn draw_turn(deg: f64) {
    let (a, b) = deg.to_radians().sin_cos();
    with(|d| d.m = d.m.then([b, a, -a, b, 0.0, 0.0]));
}
pub extern "C" fn draw_scale(k: f64) {
    with(|d| d.m = d.m.then([k, 0.0, 0.0, k, 0.0, 0.0]));
}
pub extern "C" fn draw_save(p: P) -> i64 {
    with(|d| d.save(s(p))) as i64
}
/// False if the file cannot be read.
pub extern "C" fn draw_picture(x: f64, y: f64, w: f64, h: f64, f: P) -> i64 {
    let Some(i) = crate::image::get(s(f)) else { return 0 };
    if [x, y, w, h].iter().all(|v| v.is_finite()) {
        with(|d| {
            d.image(x, y, w, h, &i);
            if d.svg.is_some() {
                let size = |n: &str, v: f64| if v > 0.0 { format!(" {n}=\"{v}\"") } else { String::new() };
                let t = format!("  <image href=\"{}\" x=\"{x}\" y=\"{y}\"{}{} preserveAspectRatio=\"none\"/>\n", s(f).replace('&', "&amp;").replace('"', "&quot;"), size("width", w), size("height", h));
                d.svg.as_mut().unwrap().push_str(&t);
            }
        });
    }
    1
}
pub extern "C" fn draw_look(cols: i64) -> P {
    mk_str(&with(|d| d.look(cols.max(1) as usize)))
}
