//! Solids of `world`: bodies that stay in the world and move on their own, with a camera for the mouse.
//! A solid stands at x, y, z with its bottom; it turns around its middle.

use super::*;
use crate::window;

/// The words of `world.add`, read.
#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    shape: Shape,
    colors: Vec<String>,
    shine: f32,
    see: f32,
    flat: bool,
}
#[derive(Clone, PartialEq, Debug)]
enum Shape {
    Box(f64, f64, f64),
    Ball(f64),
    Tube(f64, f64),
    Cone(f64, f64),
    Ring(f64, f64),
    Floor(f64),
    Lamp(f64),
    Model(String),
}
const SHAPES: &str = "box SIZE or box W H D, ball R, tube R H, cone R H, ring R THICK, floor SIZE, model FILE.obj, lamp STRENGTH";

/// Reads a look, or tells the word that is wrong.
pub fn parse(t: &str) -> Result<Look, String> {
    let mut it = t.split_whitespace().peekable();
    let name = it.next().unwrap_or("");
    let shape = if name == "model" {
        Shape::Model(it.next().ok_or("`model` needs a file after it, like `model ship.obj`")?.into())
    } else {
        let mut n = vec![];
        while let Some(x) = it.peek().and_then(|w| w.parse::<f64>().ok()) {
            if !(x > 0.0 && x <= 1e6) {
                return Err(format!("the size {x} of a `{name}` must be above 0"));
            }
            n.push(x);
            it.next();
        }
        match (name, &n[..]) {
            ("box", [a]) => Shape::Box(*a, *a, *a),
            ("box", [w, h, d]) => Shape::Box(*w, *h, *d),
            ("ball", [r]) => Shape::Ball(*r),
            ("tube", [r, h]) => Shape::Tube(*r, *h),
            ("cone", [r, h]) => Shape::Cone(*r, *h),
            ("ring", [r, t]) => Shape::Ring(*r, *t),
            ("floor", [s]) => Shape::Floor(*s),
            ("lamp", [s]) => Shape::Lamp(*s),
            ("box" | "ball" | "tube" | "cone" | "ring" | "floor" | "lamp", n) => return Err(format!("`{name}` cannot have {} sizes: {SHAPES}", n.len())),
            _ => return Err(format!("`{name}` is not a shape: {SHAPES}")),
        }
    };
    let mut l = Look { shape, colors: vec![], shine: 0.0, see: 0.0, flat: false };
    while let Some(w) = it.next() {
        match w {
            "shine" | "see" => {
                let n = it.next().and_then(|n| n.parse::<f32>().ok()).filter(|n| (0.0..=1.0).contains(n));
                let n = n.ok_or(format!("`{w}` needs a number from 0 to 1 after it, like `{w} 0.5`"))?;
                *if w == "shine" { &mut l.shine } else { &mut l.see } = n;
            }
            "flat" => l.flat = true,
            _ if draw::color(w).is_some() && l.colors.len() < 2 => l.colors.push(w.into()),
            _ => return Err(format!("`{w}` is not a word of a solid: after the shape come a color, shine N, see N, flat")),
        }
    }
    Ok(l)
}

struct Solid {
    look: Look,
    /// The body around its middle.
    tris: Vec<Tri>,
    /// Half of its size.
    half: V3,
    pos: V3,
    turn: V3,
    spin: f32,
    size: f32,
    /// Height, milliseconds of one jump, time in it.
    jump: (f32, f32, f32),
    go: Option<(V3, V3, f32, f32)>,
    follow: Option<(usize, f32)>,
    /// What it is fixed to; `pos` is then its middle as seen from there.
    join: Option<usize>,
    gone: bool,
}
struct World {
    all: Vec<Solid>,
    sky: String,
    /// Turned around the target, above the ground, away from it; degrees.
    view: (f32, f32, f32),
    placed: bool,
    target: V3,
    watch: Option<usize>,
    over: i64,
    clicked: i64,
    mouse: (f64, f64),
}
static WORLD: Mutex<Option<World>> = Mutex::new(None);
fn world<T>(f: impl FnOnce(&mut World) -> T) -> T {
    f(WORLD.lock().unwrap().get_or_insert_with(|| World {
        all: vec![],
        sky: "#1b2430".into(),
        view: (25.0, 25.0, 0.0),
        placed: false,
        target: [0.0; 3],
        watch: None,
        over: -1,
        clicked: -1,
        mouse: (0.0, 0.0),
    }))
}
/// The number that a `Solid` holds.
fn id(p: P) -> usize {
    unsafe { *p.add(1) as usize }
}
fn with(p: P, f: impl FnOnce(&mut World, usize)) {
    let i = id(p);
    world(|w| {
        if i < w.all.len() && !w.all[i].gone {
            f(w, i);
        }
    });
}

/// The triangles of a look around the middle, and half of the size.
fn body(l: &Look) -> Result<(Vec<Tri>, V3), String> {
    let mut sc = Scene::new();
    let col = |i: usize| l.colors.get(i).or(l.colors.first()).map_or([0.8; 3], |c| parse_color(c));
    let (c, sh, al) = (col(0), l.shine, 1.0 - l.see);
    let s = |v: f64| v as f32;
    match &l.shape {
        Shape::Box(w, h, d) => sc.box_geometry(s(*w), s(*h), s(*d), c, true, 0, sh, al),
        Shape::Ball(r) => sc.ball_geometry(s(*r), c, 0, sh, al),
        Shape::Tube(r, h) => sc.tube_geometry(s(*r), s(*h), c, 0, sh, al),
        Shape::Cone(r, h) => sc.cone_geometry(s(*r), s(*h), c, 0, sh, al),
        Shape::Ring(r, t) => sc.ring_geometry(s(*r), s(*t), c, 0, sh, al),
        Shape::Floor(size) => {
            let c2 = if l.colors.len() > 1 { col(1) } else { vmul(c, 0.86) };
            sc.floor_geometry(s(*size), c, c2, 0, sh, al)
        }
        Shape::Lamp(_) => {}
        Shape::Model(f) => {
            let n = load_model(f);
            if n < 0 {
                return Err(format!("cannot read the model {f}"));
            }
            with_scene(|all| {
                let m = &all.models[n as usize];
                for f in &m.faces {
                    sc.push_tri(f.map(|i| m.verts[i]), f.map(|i| m.normals[i]), c, false, 0, sh, al);
                }
            });
        }
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in sc.tris.iter().flat_map(|t| t.v) {
        for k in 0..3 {
            (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
        }
    }
    if sc.tris.is_empty() {
        return Ok((vec![], [0.0; 3]));
    }
    let mid = vmul(vadd(lo, hi), 0.5);
    for t in &mut sc.tris {
        t.v = t.v.map(|p| vsub(p, mid));
    }
    Ok((sc.tris, vmul(vsub(hi, lo), 0.5)))
}

fn turned(a: V3) -> Mat {
    let mut m = Mat::id();
    for (axis, deg) in [(1, a[1]), (0, a[0]), (2, a[2])] {
        let (s, c) = deg.to_radians().sin_cos();
        let r = match axis {
            0 => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
            1 => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
            _ => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
        };
        m = m.then(&Mat { r, t: [0.0; 3] });
    }
    m
}
impl World {
    /// Where the middle of a solid is and how it is turned, without its size.
    fn place(&self, i: usize) -> Mat {
        let s = &self.all[i];
        let up = if s.jump.1 > 0.0 {
            let p = s.jump.2 / s.jump.1;
            s.jump.0 * 4.0 * p * (1.0 - p)
        } else {
            0.0
        };
        let mut m = turned(s.turn);
        match s.join {
            Some(to) => {
                m.t = vadd(s.pos, [0.0, up, 0.0]);
                self.place(to).then(&m)
            }
            None => {
                m.t = vadd(s.pos, [0.0, up + s.half[1] * s.size, 0.0]);
                m
            }
        }
    }
    /// Half of the size in the world, along its axes.
    fn reach(&self, i: usize, m: &Mat) -> V3 {
        let s = &self.all[i];
        if let Shape::Ball(r) = s.look.shape {
            return [r as f32 * s.size; 3];
        }
        let h = vmul(s.half, s.size);
        [0, 1, 2].map(|k| m.r[k][0].abs() * h[0] + m.r[k][1].abs() * h[1] + m.r[k][2].abs() * h[2])
    }
    fn hits(&self, a: usize, b: usize) -> bool {
        if a == b || self.all[a].gone || self.all[b].gone {
            return false;
        }
        let (ma, mb) = (self.place(a), self.place(b));
        let (ra, rb) = (self.reach(a, &ma), self.reach(b, &mb));
        let d = [0, 1, 2].map(|k| (ma.t[k] - mb.t[k]).abs());
        let ball = |i: usize| matches!(self.all[i].look.shape, Shape::Ball(_));
        match (ball(a), ball(b)) {
            (true, true) => vlen(d) <= ra[0] + rb[0],
            (false, false) => (0..3).all(|k| d[k] <= ra[k] + rb[k]),
            (first, _) => {
                let (r, side) = if first { (ra[0], rb) } else { (rb[0], ra) };
                vlen([0, 1, 2].map(|k| (d[k] - side[k]).max(0.0))) <= r
            }
        }
    }
    fn step(&mut self, ms: f32) {
        for i in 0..self.all.len() {
            if self.all[i].gone {
                continue;
            }
            if let Some((to, speed)) = self.all[i].follow {
                if self.all[to].gone {
                    self.all[i].follow = None;
                } else if !self.hits(i, to) {
                    let way = vsub(self.place(to).t, self.place(i).t);
                    let way = [way[0], 0.0, way[2]];
                    let far = vlen(way);
                    if far > 1e-4 {
                        self.all[i].turn[1] = way[0].atan2(way[2]).to_degrees();
                        let from = self.all[i].pos;
                        let k = (speed * ms / 1000.0).min(far) / far;
                        self.all[i].pos = vadd(from, vmul(way, k));
                        if self.hits(i, to) {
                            // Back to where they only just touch.
                            let (mut out, mut inside) = (0.0, k);
                            for _ in 0..16 {
                                let half = (out + inside) / 2.0;
                                self.all[i].pos = vadd(from, vmul(way, half));
                                if self.hits(i, to) { inside = half } else { out = half }
                            }
                            self.all[i].pos = vadd(from, vmul(way, inside));
                        }
                    }
                }
            }
            let s = &mut self.all[i];
            s.turn[1] = (s.turn[1] + s.spin * ms / 1000.0) % 360.0;
            if s.jump.1 > 0.0 {
                s.jump.2 = (s.jump.2 + ms) % s.jump.1;
            }
            if let Some((from, to, all, t)) = &mut s.go {
                *t += ms;
                let p = if *all > 0.0 { (*t / *all).min(1.0) } else { 1.0 };
                // Starts and ends softly.
                s.pos = vadd(*from, vmul(vsub(*to, *from), p * p * (3.0 - 2.0 * p)));
                if p >= 1.0 {
                    s.go = None;
                }
            }
        }
    }
    /// The camera in front of everything that is there at the start.
    fn put_camera(&mut self) {
        let (mut lo, mut hi, mut any) = ([f32::MAX; 3], [f32::MIN; 3], false);
        for i in 0..self.all.len() {
            if self.all[i].gone || matches!(self.all[i].look.shape, Shape::Floor(_) | Shape::Lamp(_)) {
                continue;
            }
            any = true;
            let m = self.place(i);
            let r = self.reach(i, &m);
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(m.t[k] - r[k]), hi[k].max(m.t[k] + r[k]));
            }
        }
        let far = if any { vlen(vsub(hi, lo)) } else { 6.0 };
        match self.watch {
            Some(i) => self.target = self.place(i).t,
            None if any => self.target = vmul(vadd(lo, hi), 0.5),
            None => {}
        }
        if self.view.2 <= 0.0 {
            self.view.2 = (far * 1.25).max(3.0);
        }
        self.placed = true;
    }
}

pub extern "C" fn scene_open(title: P) {
    window::window_open(title, 960.0, 600.0);
}
pub extern "C" fn scene_sky(c: P) {
    let c = unsafe { st(c) };
    world(|w| w.sky = c.into());
}
/// The camera: degrees around, degrees above the ground, distance (0: so that everything fits).
pub extern "C" fn scene_view(around: f64, above: f64, far: f64) {
    world(|w| {
        w.view = (coord(around).unwrap_or(0.0), coord(above).unwrap_or(25.0).clamp(-89.0, 89.0), size(far));
        w.placed = w.view.2 > 0.0 && w.placed;
    });
}
pub extern "C" fn scene_watch(p: P) {
    with(p, |w, i| w.watch = Some(i));
}

pub extern "C" fn scene_add(look: P, x: f64, y: f64, z: f64, pos: i64) -> P {
    let made = parse(unsafe { st(look) }).and_then(|l| body(&l).map(|b| (l, b)));
    let (look, (tris, half)) = match made {
        Ok(m) => m,
        Err(e) => crate::fail("R09", pos, &e),
    };
    let at = [x, y, z].map(|v| coord(v).unwrap_or(0.0));
    let n = world(|w| {
        w.all.push(Solid { look, tris, half, pos: at, turn: [0.0; 3], spin: 0.0, size: 1.0, jump: (0.0, 0.0, 0.0), go: None, follow: None, join: None, gone: false });
        w.all.len() - 1
    });
    unsafe {
        let o = crate::new_obj(2);
        *o.add(1) = n as i64;
        o
    }
}

/// Moves everything and draws it. False when the window was closed.
pub extern "C" fn scene_show() -> i64 {
    if window::window_show() == 0 {
        return 0;
    }
    let (mouse, down, clicked) = window::mouse();
    let wheel = window::window_wheel();
    let ms = crate::memory::frame_step().clamp(0.0, 100.0) as f32;
    let sky = world(|w| {
        w.step(ms);
        if !w.placed {
            w.put_camera();
        }
        if down && !clicked {
            w.view.0 -= (mouse.0 - w.mouse.0) as f32 * 0.4;
            w.view.1 = (w.view.1 + (mouse.1 - w.mouse.1) as f32 * 0.4).clamp(-5.0f32.min(w.view.1), 89.0);
        }
        w.mouse = mouse;
        w.view.2 = (w.view.2 * 0.9f32.powf(wheel as f32)).clamp(0.2, 1e5);
        if let Some(i) = w.watch.filter(|i| !w.all[*i].gone) {
            // It comes after the solid a little later, like a person with a camera.
            let way = vsub(w.place(i).t, w.target);
            let near = if vlen(way) > w.view.2 * 3.0 { 1.0 } else { 1.0 - (-ms / 180.0).exp() };
            w.target = vadd(w.target, vmul(way, near));
        }
        w.sky.clone()
    });
    start_with(&sky);
    world(|w| {
        with_scene(|sc| {
            let (a, b) = (w.view.0.to_radians(), w.view.1.to_radians());
            sc.target = w.target;
            sc.eye = vadd(w.target, vmul([b.cos() * a.sin(), b.sin(), b.cos() * a.cos()], w.view.2));
            sc.fov = 50.0;
            sc.glow = 0.35;
            sc.shadow = true;
            for i in 0..w.all.len() {
                let s = &w.all[i];
                if s.gone {
                    continue;
                }
                let mut m = w.place(i);
                if let Shape::Lamp(n) = s.look.shape {
                    let col = s.look.colors.first().map_or([1.0; 3], |c| parse_color(c));
                    if sc.lamps.len() < MAX_LAMPS {
                        sc.lamps.push(Lamp { pos: m.t, col, strength: n as f32 });
                    }
                    continue;
                }
                m.r.iter_mut().flatten().for_each(|v| *v *= s.size);
                sc.mat = m;
                sc.smooth = !s.look.flat;
                for t in &s.tris {
                    sc.push_tri(t.v, t.n, t.col, t.closed, i as i64, t.shine, t.alpha);
                }
            }
            sc.mat = Mat::id();
            sc.smooth = true;
        })
    });
    scene_draw();
    let over = scene_pick(mouse.0, mouse.1);
    world(|w| (w.over, w.clicked) = (over, if clicked { over } else { -1 }));
    1
}
/// Shows the world until the window is closed.
pub extern "C" fn scene_play() {
    while scene_show() != 0 {
        crate::check_stop();
    }
}

// ---- what a solid can do ----

pub extern "C" fn scene_solid_at(p: P, x: f64, y: f64, z: f64) {
    with(p, |w, i| (w.all[i].pos, w.all[i].go) = ([x, y, z].map(|v| coord(v).unwrap_or(0.0)), None));
}
pub extern "C" fn scene_solid_go(p: P, x: f64, y: f64, z: f64, ms: i64) {
    let to = [x, y, z].map(|v| coord(v).unwrap_or(0.0));
    with(p, |w, i| w.all[i].go = Some((w.all[i].pos, to, ms.max(0) as f32, 0.0)));
}
pub extern "C" fn scene_solid_moving(p: P) -> i64 {
    let mut on = false;
    with(p, |w, i| on = w.all[i].go.is_some());
    on as i64
}
pub extern "C" fn scene_solid_turn(p: P, x: f64, y: f64, z: f64) {
    with(p, |w, i| w.all[i].turn = [x, y, z].map(|v| coord(v).unwrap_or(0.0) % 360.0));
}
pub extern "C" fn scene_solid_spin(p: P, deg: f64) {
    with(p, |w, i| w.all[i].spin = coord(deg).unwrap_or(0.0));
}
pub extern "C" fn scene_solid_jump(p: P, high: f64, ms: i64) {
    let new = (size(high), if high > 0.0 { ms.max(0) as f32 } else { 0.0 });
    // Said again in every frame it is the same jump.
    with(p, |w, i| {
        let j = &mut w.all[i].jump;
        *j = (new.0, new.1, if new.1 > 0.0 { j.2 % new.1 } else { 0.0 });
    });
}
pub extern "C" fn scene_solid_follow(p: P, to: P, speed: f64) {
    let to = id(to);
    with(p, |w, i| w.all[i].follow = (to < w.all.len() && to != i && speed > 0.0).then_some((to, size(speed))));
}
/// Fixes a solid to another one, where it is now.
pub extern "C" fn scene_solid_join(p: P, to: P) {
    let to = id(to);
    with(p, |w, i| {
        // Never in a circle.
        let mut up = Some(to).filter(|t| *t < w.all.len());
        while let Some(u) = up {
            if u == i {
                return;
            }
            up = w.all[u].join;
        }
        if to < w.all.len() {
            let (a, b) = (w.place(to), w.place(i).t);
            let d = vsub(b, a.t);
            // The other way around is the turned table, because it has no size.
            w.all[i].pos = [0, 1, 2].map(|k| a.r[0][k] * d[0] + a.r[1][k] * d[1] + a.r[2][k] * d[2]);
            (w.all[i].join, w.all[i].go) = (Some(to), None);
        }
    });
}
pub extern "C" fn scene_solid_size(p: P, k: f64) {
    with(p, |w, i| w.all[i].size = size(k));
}
pub extern "C" fn scene_solid_color(p: P, c: P) {
    let c = unsafe { st(c) };
    with(p, |w, i| {
        let s = &mut w.all[i];
        if s.look.colors != [c] {
            s.look.colors = vec![c.into()];
            if let Shape::Floor(_) = s.look.shape {
                if let Ok(b) = body(&s.look) {
                    s.tris = b.0;
                }
            } else {
                let col = parse_color(c);
                s.tris.iter_mut().for_each(|t| t.col = col);
            }
        }
    });
}
pub extern "C" fn scene_solid_remove(p: P) {
    with(p, |w, i| {
        w.all[i].gone = true;
        w.all[i].tris = vec![];
        for k in 0..w.all.len() {
            // What was fixed to it stays where it was.
            if w.all[k].join == Some(i) {
                let m = w.place(k);
                let up = w.all[k].half[1] * w.all[k].size;
                w.all[k].pos = vsub(m.t, [0.0, up, 0.0]);
                w.all[k].join = None;
            }
        }
    });
}
pub extern "C" fn scene_solid_over(p: P) -> i64 {
    (world(|w| w.over) == id(p) as i64) as i64
}
pub extern "C" fn scene_solid_clicked(p: P) -> i64 {
    (world(|w| w.clicked) == id(p) as i64) as i64
}
pub extern "C" fn scene_solid_hits(a: P, b: P) -> i64 {
    let (a, b) = (id(a), id(b));
    world(|w| a < w.all.len() && b < w.all.len() && w.hits(a, b)) as i64
}
/// The place of the bottom, also while it jumps or is fixed to another solid.
fn now(p: P, k: usize) -> f64 {
    let mut v = 0.0;
    with(p, |w, i| {
        let s = &w.all[i];
        v = w.place(i).t[k] - if k == 1 { s.half[1] * s.size } else { 0.0 };
    });
    // Without the dust of 32 bits.
    (v as f64 * 1e5).round() / 1e5
}
pub extern "C" fn scene_solid_x(p: P) -> f64 {
    now(p, 0)
}
pub extern "C" fn scene_solid_y(p: P) -> f64 {
    now(p, 1)
}
pub extern "C" fn scene_solid_z(p: P) -> f64 {
    now(p, 2)
}
