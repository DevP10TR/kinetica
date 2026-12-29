//! Software 3D renderer for `scene.*`. It draws into the pixels of `draw.rs`.
//! The camera uses a right-handed world with y up; angles are in degrees.

use crate::draw;
use crate::{P, items, st};
use std::collections::HashMap;
use std::sync::Mutex;

type V3 = [f32; 3];

#[path = "solid.rs"]
pub mod solid;
pub use solid::*;

const MAX_TRIS: usize = 500_000;
const MAX_LAMPS: usize = 8;
const NEAR: f32 = 0.05;
const STACK_MAX: usize = 64;

#[derive(Clone, Copy)]
struct Mat {
    r: [[f32; 3]; 3],
    t: V3,
}

impl Mat {
    fn id() -> Mat {
        Mat { r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] }
    }
    fn point(&self, p: V3) -> V3 {
        let r = &self.r;
        [
            r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2] + self.t[0],
            r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2] + self.t[1],
            r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2] + self.t[2],
        ]
    }
    fn dir(&self, p: V3) -> V3 {
        let r = &self.r;
        [
            r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2],
            r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2],
            r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2],
        ]
    }
    fn then(&self, n: &Mat) -> Mat {
        let mut r = [[0.0f32; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                r[i][j] = self.r[i][0] * n.r[0][j] + self.r[i][1] * n.r[1][j] + self.r[i][2] * n.r[2][j];
            }
        }
        let t = self.point(n.t);
        Mat { r, t }
    }
    fn normal(&self, n: V3) -> V3 {
        let m = &self.r;
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        if det.abs() < 1e-12 {
            return vnorm(self.dir(n));
        }
        let (a, b, c) = (m[0], m[1], m[2]);
        let (c00, c01, c02) = (b[1] * c[2] - b[2] * c[1], -(a[1] * c[2] - a[2] * c[1]), a[1] * b[2] - a[2] * b[1]);
        let (c10, c11, c12) = (-(b[0] * c[2] - b[2] * c[0]), a[0] * c[2] - a[2] * c[0], -(a[0] * b[2] - a[2] * b[0]));
        let (c20, c21, c22) = (b[0] * c[1] - b[1] * c[0], -(a[0] * c[1] - a[1] * c[0]), a[0] * b[1] - a[1] * b[0]);
        let d = 1.0 / det;
        let out = [
            (c00 * n[0] + c10 * n[1] + c20 * n[2]) * d,
            (c01 * n[0] + c11 * n[1] + c21 * n[2]) * d,
            (c02 * n[0] + c12 * n[1] + c22 * n[2]) * d,
        ];
        vnorm(out)
    }
}

fn vadd(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn vsub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn vmul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn vdot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn vcross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn vlen(a: V3) -> f32 {
    vdot(a, a).sqrt()
}
fn vnorm(a: V3) -> V3 {
    let l = vlen(a);
    if l > 1e-12 { vmul(a, 1.0 / l) } else { [0.0, 1.0, 0.0] }
}
fn finite3(a: V3) -> bool {
    a[0].is_finite() && a[1].is_finite() && a[2].is_finite()
}

#[derive(Clone)]
struct Tri {
    v: [V3; 3],
    n: [V3; 3],
    face: V3,
    col: V3,
    alpha: f32,
    shine: f32,
    name: i64,
    closed: bool,
}

struct Model {
    verts: Vec<V3>,
    faces: Vec<[usize; 3]>,
    normals: Vec<V3>,
}

#[derive(Clone)]
struct Lamp {
    pos: V3,
    col: V3,
    strength: f32,
}

struct Scene {
    tris: Vec<Tri>,
    mat: Mat,
    stack: Vec<Mat>,
    eye: V3,
    target: V3,
    fov: f32,
    sun: V3,
    sun_str: f32,
    glow: f32,
    lamps: Vec<Lamp>,
    shine: f32,
    smooth: bool,
    see: f32,
    shadow: bool,
    cur_name: Option<i64>,
    auto_name: i64,
    bg: [f32; 4],
    models: Vec<Model>,
    model_ids: HashMap<String, i64>,
    pick: Vec<i64>,
    pick_w: usize,
    pick_h: usize,
}

impl Scene {
    fn new() -> Scene {
        Scene {
            tris: Vec::new(),
            mat: Mat::id(),
            stack: Vec::new(),
            eye: [0.0, 2.0, 6.0],
            target: [0.0, 0.0, 0.0],
            fov: 60.0,
            sun: vnorm([0.4, 0.8, 0.5]),
            sun_str: 0.8,
            glow: 0.25,
            lamps: Vec::new(),
            shine: 0.0,
            smooth: true,
            see: 0.0,
            shadow: false,
            cur_name: None,
            auto_name: 0,
            bg: [0.0, 0.0, 0.0, 1.0],
            models: Vec::new(),
            model_ids: HashMap::new(),
            pick: Vec::new(),
            pick_w: 0,
            pick_h: 0,
        }
    }
    fn reset_frame(&mut self) {
        self.tris.clear();
        self.mat = Mat::id();
        self.stack.clear();
        self.eye = [0.0, 2.0, 6.0];
        self.target = [0.0, 0.0, 0.0];
        self.fov = 60.0;
        self.sun = vnorm([0.4, 0.8, 0.5]);
        self.sun_str = 0.8;
        self.glow = 0.25;
        self.lamps.clear();
        self.shine = 0.0;
        self.smooth = true;
        self.see = 0.0;
        self.shadow = false;
        self.cur_name = None;
        self.auto_name = 0;
    }
    fn body_name(&mut self) -> i64 {
        if let Some(n) = self.cur_name {
            n
        } else {
            let n = self.auto_name;
            self.auto_name += 1;
            n
        }
    }
    fn alpha(&self) -> f32 {
        1.0 - self.see.clamp(0.0, 1.0)
    }
    fn push_tri(&mut self, lv: [V3; 3], ln: [V3; 3], col: V3, closed: bool, name: i64, shine: f32, alpha: f32) {
        if self.tris.len() >= MAX_TRIS {
            return;
        }
        let wv = [self.mat.point(lv[0]), self.mat.point(lv[1]), self.mat.point(lv[2])];
        if !finite3(wv[0]) || !finite3(wv[1]) || !finite3(wv[2]) {
            return;
        }
        let f = vcross(vsub(wv[1], wv[0]), vsub(wv[2], wv[0]));
        let fl = vlen(f);
        if !fl.is_finite() || fl < 1e-12 {
            return;
        }
        let face = vmul(f, 1.0 / fl);
        let mut wn = [face; 3];
        if self.smooth {
            for i in 0..3 {
                if vlen(ln[i]) > 1e-12 {
                    let t = self.mat.normal(ln[i]);
                    if finite3(t) && vlen(t) > 1e-12 {
                        wn[i] = t;
                    }
                }
            }
        }
        self.tris.push(Tri { v: wv, n: wn, face, col, alpha, shine, name, closed });
    }
    fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, n: V3, col: V3, closed: bool, name: i64, shine: f32, alpha: f32) {
        let lv = [a, b, c];
        self.push_tri(lv, [n; 3], col, closed, name, shine, alpha);
        let lv = [a, c, d];
        self.push_tri(lv, [n; 3], col, closed, name, shine, alpha);
    }
    fn box_geometry(&mut self, w: f32, h: f32, d: f32, col: V3, closed: bool, name: i64, shine: f32, alpha: f32) {
        let half = [w * 0.5, h * 0.5, d * 0.5];
        let faces = [
            ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], half[1], half[2]),
            ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], half[2], half[1]),
            ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], half[2], half[0]),
            ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], half[0], half[2]),
            ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], half[0], half[1]),
            ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], half[1], half[0]),
        ];
        for (n, u, v, hu, hv) in faces {
            let hn = n[0] * half[0] + n[1] * half[1] + n[2] * half[2];
            let center = vmul(n, hn);
            let uu = vmul(u, hu);
            let vv = vmul(v, hv);
            let a = vsub(vsub(center, uu), vv);
            let b = vsub(vadd(center, uu), vv);
            let c = vadd(vadd(center, uu), vv);
            let dd = vsub(vadd(center, vv), uu);
            self.quad(a, b, c, dd, n, col, closed, name, shine, alpha);
        }
    }
    fn ball_geometry(&mut self, r: f32, col: V3, name: i64, shine: f32, alpha: f32) {
        let slices = 32;
        let stacks = 18;
        let point = |lat: f32, lon: f32| -> V3 { [r * lat.cos() * lon.cos(), r * lat.sin(), r * lat.cos() * lon.sin()] };
        for i in 0..stacks {
            let lat0 = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / stacks as f32;
            let lat1 = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i + 1) as f32 / stacks as f32;
            for j in 0..slices {
                let lon0 = std::f32::consts::TAU * j as f32 / slices as f32;
                let lon1 = std::f32::consts::TAU * (j + 1) as f32 / slices as f32;
                let a = point(lat0, lon0);
                let b = point(lat1, lon0);
                let c = point(lat1, lon1);
                let d = point(lat0, lon1);
                let n = |p: V3| vnorm(p);
                self.push_tri([a, b, c], [n(a), n(b), n(c)], col, true, name, shine, alpha);
                self.push_tri([a, c, d], [n(a), n(c), n(d)], col, true, name, shine, alpha);
            }
        }
    }
    fn tube_geometry(&mut self, r: f32, h: f32, col: V3, name: i64, shine: f32, alpha: f32) {
        let slices = 24;
        let (lo, hi) = (-h * 0.5, h * 0.5);
        for j in 0..slices {
            let l0 = std::f32::consts::TAU * j as f32 / slices as f32;
            let l1 = std::f32::consts::TAU * (j + 1) as f32 / slices as f32;
            let n0 = [l0.cos(), 0.0, l0.sin()];
            let n1 = [l1.cos(), 0.0, l1.sin()];
            let p0 = [r * n0[0], lo, r * n0[2]];
            let p1 = [r * n0[0], hi, r * n0[2]];
            let p2 = [r * n1[0], hi, r * n1[2]];
            let p3 = [r * n1[0], lo, r * n1[2]];
            self.push_tri([p0, p1, p2], [n0, n0, n1], col, true, name, shine, alpha);
            self.push_tri([p0, p2, p3], [n0, n1, n1], col, true, name, shine, alpha);
            let tc = [0.0, hi, 0.0];
            let bc = [0.0, lo, 0.0];
            let tp0 = [p0[0], hi, p0[2]];
            let tp1 = [p3[0], hi, p3[2]];
            let ty = [0.0, 1.0, 0.0];
            let by = [0.0, -1.0, 0.0];
            self.push_tri([tc, tp1, tp0], [ty; 3], col, true, name, shine, alpha);
            self.push_tri([bc, p0, p3], [by; 3], col, true, name, shine, alpha);
        }
    }
    fn cone_geometry(&mut self, r: f32, h: f32, col: V3, name: i64, shine: f32, alpha: f32) {
        let slices = 24;
        let y0 = -h * 0.5;
        let apex = [0.0, h * 0.5, 0.0];
        let sn = |lon: f32| vnorm([lon.cos() * h, r, lon.sin() * h]);
        for j in 0..slices {
            let l0 = std::f32::consts::TAU * j as f32 / slices as f32;
            let l1 = std::f32::consts::TAU * (j + 1) as f32 / slices as f32;
            let p0 = [r * l0.cos(), y0, r * l0.sin()];
            let p1 = [r * l1.cos(), y0, r * l1.sin()];
            self.push_tri([p0, apex, p1], [sn(l0), sn((l0 + l1) * 0.5), sn(l1)], col, true, name, shine, alpha);
            let c = [0.0, y0, 0.0];
            let by = [0.0, -1.0, 0.0];
            self.push_tri([c, p0, p1], [by; 3], col, true, name, shine, alpha);
        }
    }
    fn ring_geometry(&mut self, r: f32, thick: f32, col: V3, name: i64, shine: f32, alpha: f32) {
        let nu = 24;
        let nv = 10;
        let point = |u: f32, v: f32| -> V3 {
            let rr = r + thick * v.cos();
            [rr * u.cos(), thick * v.sin(), rr * u.sin()]
        };
        let normal = |u: f32, v: f32| -> V3 { [v.cos() * u.cos(), v.sin(), v.cos() * u.sin()] };
        for iu in 0..nu {
            let u0 = std::f32::consts::TAU * iu as f32 / nu as f32;
            let u1 = std::f32::consts::TAU * (iu + 1) as f32 / nu as f32;
            for iv in 0..nv {
                let v0 = std::f32::consts::TAU * iv as f32 / nv as f32;
                let v1 = std::f32::consts::TAU * (iv + 1) as f32 / nv as f32;
                let a = point(u0, v0);
                let b = point(u0, v1);
                let c = point(u1, v1);
                let d = point(u1, v0);
                let na = normal(u0, v0);
                let nb = normal(u0, v1);
                let nc = normal(u1, v1);
                let nd = normal(u1, v0);
                self.push_tri([a, b, c], [na, nb, nc], col, true, name, shine, alpha);
                self.push_tri([a, c, d], [na, nc, nd], col, true, name, shine, alpha);
            }
        }
    }
    fn floor_geometry(&mut self, size: f32, c1: V3, c2: V3, name: i64, shine: f32, alpha: f32) {
        let n = 8;
        let cell = size / n as f32;
        let half = size * 0.5;
        let up = [0.0, 1.0, 0.0];
        for i in 0..n {
            let x0 = -half + cell * i as f32;
            let x1 = x0 + cell;
            for j in 0..n {
                let z0 = -half + cell * j as f32;
                let z1 = z0 + cell;
                let col = if (i + j) % 2 == 0 { c1 } else { c2 };
                let a = [x0, 0.0, z1];
                let b = [x1, 0.0, z1];
                let c = [x1, 0.0, z0];
                let d = [x0, 0.0, z0];
                self.quad(a, b, c, d, up, col, false, name, shine, alpha);
            }
        }
    }
}

fn parse_color(s: &str) -> V3 {
    match draw::color(s) {
        Some(c) => [c[0], c[1], c[2]],
        None => [1.0, 1.0, 1.0],
    }
}

fn size(v: f64) -> f32 {
    if v.is_finite() && v > 0.0 { v.min(1e6) as f32 } else { 0.0 }
}

fn coord(v: f64) -> Option<f32> {
    if v.is_finite() { Some(v.clamp(-1e6, 1e6) as f32) } else { None }
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

fn with_scene<T>(f: impl FnOnce(&mut Scene) -> T) -> T {
    let mut g = SCENE.lock().unwrap();
    f(g.get_or_insert_with(Scene::new))
}

// Projected and clipped triangles, ready for rasterizing.

#[derive(Clone, Copy)]
struct PV {
    iz: f32,
    wp: V3,
    wn: V3,
}

#[derive(Clone)]
struct PTri {
    v: [PV; 3],
    e0: [f32; 3],
    e1: [f32; 3],
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
    col: V3,
    alpha: f32,
    shine: f32,
    name: i64,
    dist: f32,
}

#[derive(Clone, Copy)]
struct CVert {
    c: V3,
    w: V3,
    n: V3,
}

struct Shadow {
    size: usize,
    depth: Vec<f32>,
    origin: V3,
    right: V3,
    up: V3,
    fwd: V3,
    xmin: f32,
    invx: f32,
    ymin: f32,
    invy: f32,
    bias: f32,
}

struct LightSet {
    eye: V3,
    sun: V3,
    sun_str: f32,
    glow: f32,
    lamps: Vec<Lamp>,
    shadow: Option<Shadow>,
}

struct Frame {
    w: usize,
    h: usize,
    ss: usize,
    bg: [f32; 4],
    opaque: Vec<PTri>,
    trans: Vec<PTri>,
    lights: LightSet,
}

fn build_shadow(tris: &[Tri], sun: V3) -> Option<Shadow> {
    let fwd = vmul(sun, -1.0);
    let up_hint = if fwd[1].abs() > 0.99 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let right = vnorm(vcross(fwd, up_hint));
    let up = vnorm(vcross(right, fwd));
    let origin = tris[0].v[0];
    let mut xmin = f32::INFINITY;
    let mut xmax = f32::NEG_INFINITY;
    let mut ymin = f32::INFINITY;
    let mut ymax = f32::NEG_INFINITY;
    let mut zmin = f32::INFINITY;
    let mut zmax = f32::NEG_INFINITY;
    for t in tris {
        for p in t.v {
            let rel = vsub(p, origin);
            let x = vdot(rel, right);
            let y = vdot(rel, up);
            let z = vdot(rel, fwd);
            xmin = xmin.min(x);
            xmax = xmax.max(x);
            ymin = ymin.min(y);
            ymax = ymax.max(y);
            zmin = zmin.min(z);
            zmax = zmax.max(z);
        }
    }
    if !(xmax > xmin) || !(ymax > ymin) || !xmax.is_finite() || !ymax.is_finite() {
        return None;
    }
    let size = 1024usize;
    let sx = (xmax - xmin).recip();
    let sy = (ymax - ymin).recip();
    let mut depth = vec![f32::INFINITY; size * size];
    let sf = size as f32;
    for t in tris {
        let mut pos = [0.0f32; 3];
        let mut dep = [0.0f32; 3];
        for i in 0..3 {
            let rel = vsub(t.v[i], origin);
            pos[i] = (vdot(rel, right) - xmin) * sx * sf;
            dep[i] = vdot(rel, fwd);
        }
        // Second coordinate.
        let mut ty = [0.0f32; 3];
        for i in 0..3 {
            ty[i] = (vdot(vsub(t.v[i], origin), up) - ymin) * sy * sf;
        }
        let (x0, y0, mut x1, mut y1, mut x2, mut y2) = (pos[0], ty[0], pos[1], ty[1], pos[2], ty[2]);
        let z0 = dep[0];
        let mut z1 = dep[1];
        let mut z2 = dep[2];
        let area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
        if !area.is_finite() || area.abs() < 1e-9 {
            continue;
        }
        if area < 0.0 {
            std::mem::swap(&mut x1, &mut x2);
            std::mem::swap(&mut y1, &mut y2);
            std::mem::swap(&mut z1, &mut z2);
        }
        let area = area.abs();
        let inv = 1.0 / area;
        let (bx0, cx0) = (-(y2 - y1) * inv, (y2 - y1) * x1 * inv - (x2 - x1) * y1 * inv);
        let (bx1, cx1) = (-(y0 - y2) * inv, (y0 - y2) * x2 * inv - (x0 - x2) * y2 * inv);
        let minx = x0.min(x1).min(x2);
        let maxx = x0.max(x1).max(x2);
        let miny = y0.min(y1).min(y2);
        let maxy = y0.max(y1).max(y2);
        if maxx < 0.0 || maxy < 0.0 || minx > sf || miny > sf {
            continue;
        }
        let ix0 = (minx.floor() as i32).max(0);
        let ix1 = (maxx.ceil() as i32).min(size as i32 - 1);
        let iy0 = (miny.floor() as i32).max(0);
        let iy1 = (maxy.ceil() as i32).min(size as i32 - 1);
        if ix0 > ix1 || iy0 > iy1 {
            continue;
        }
        for iy in iy0..=iy1 {
            let py = iy as f32 + 0.5;
            let mut w0 = bx0 * (ix0 as f32 + 0.5) + (x2 - x1) * py * inv + cx0;
            let mut w1 = bx1 * (ix0 as f32 + 0.5) + (x0 - x2) * py * inv + cx1;
            for ix in ix0..=ix1 {
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-6 && w1 >= -1e-6 && w2 >= -1e-6 {
                    let z = w0 * z0 + w1 * z1 + w2 * z2;
                    let idx = iy as usize * size + ix as usize;
                    if z < depth[idx] {
                        depth[idx] = z;
                    }
                }
                w0 += bx0;
                w1 += bx1;
            }
        }
    }
    let bias = (zmax - zmin).max(0.01) * 0.003 + 0.01;
    Some(Shadow { size, depth, origin, right, up, fwd, xmin, invx: sx, ymin, invy: sy, bias })
}

impl Shadow {
    fn factor(&self, p: V3) -> f32 {
        let rel = vsub(p, self.origin);
        let x = (vdot(rel, self.right) - self.xmin) * self.invx;
        let y = (vdot(rel, self.up) - self.ymin) * self.invy;
        if x < 0.0 || x >= 1.0 || y < 0.0 || y >= 1.0 {
            return 1.0;
        }
        let sf = self.size as f32;
        // Four points around, so that the edge of a shadow is soft.
        let (fx, fy) = ((x * sf - 0.5).max(0.0), (y * sf - 0.5).max(0.0));
        let (tx, ty) = (fx as usize, fy as usize);
        let (kx, ky) = (fx - tx as f32, fy - ty as f32);
        let z = vdot(rel, self.fwd) - self.bias;
        let at = |dx: usize, dy: usize| {
            let i = (ty + dy).min(self.size - 1) * self.size + (tx + dx).min(self.size - 1);
            if z > self.depth[i] { 0.0 } else { 1.0 }
        };
        let (a, b) = (at(0, 0) * (1.0 - kx) + at(1, 0) * kx, at(0, 1) * (1.0 - kx) + at(1, 1) * kx);
        a * (1.0 - ky) + b * ky
    }
}

fn add_projected(frame: &mut Frame, tri: &Tri, pv: [PV; 3], sx: [f32; 3], sy: [f32; 3], dist: f32) {
    let mut idx = [0usize, 1, 2];
    let area = (sx[1] - sx[0]) * (sy[2] - sy[0]) - (sy[1] - sy[0]) * (sx[2] - sx[0]);
    if !area.is_finite() || area.abs() < 1e-9 {
        return;
    }
    if area < 0.0 {
        idx.swap(1, 2);
    }
    let inv = 1.0 / area.abs();
    let (x0, y0, x1, y1, x2, y2) = (sx[idx[0]], sy[idx[0]], sx[idx[1]], sy[idx[1]], sx[idx[2]], sy[idx[2]]);
    let e0 = [-(y2 - y1) * inv, (x2 - x1) * inv, ((y2 - y1) * x1 - (x2 - x1) * y1) * inv];
    let e1 = [-(y0 - y2) * inv, (x0 - x2) * inv, ((y0 - y2) * x2 - (x0 - x2) * y2) * inv];
    let minx = x0.min(x1).min(x2);
    let maxx = x0.max(x1).max(x2);
    let miny = y0.min(y1).min(y2);
    let maxy = y0.max(y1).max(y2);
    let sw = (frame.w * frame.ss) as i32;
    let sh = (frame.h * frame.ss) as i32;
    let ix0 = (minx.floor() as i32).max(0);
    let ix1 = (maxx.ceil() as i32).min(sw - 1);
    let iy0 = (miny.floor() as i32).max(0);
    let iy1 = (maxy.ceil() as i32).min(sh - 1);
    if ix0 > ix1 || iy0 > iy1 {
        return;
    }
    let pt = PTri {
        v: [pv[idx[0]], pv[idx[1]], pv[idx[2]]],
        e0,
        e1,
        x0: ix0,
        x1: ix1,
        y0: iy0,
        y1: iy1,
        col: tri.col,
        alpha: tri.alpha,
        shine: tri.shine,
        name: tri.name,
        dist,
    };
    if tri.alpha < 0.999 {
        frame.trans.push(pt);
    } else {
        frame.opaque.push(pt);
    }
}

fn build_frame(sc: &Scene, w: usize, h: usize) -> Frame {
    let ss = if w.saturating_mul(h) <= 2_500_000 { 2 } else { 1 };
    let eye = sc.eye;
    let mut fwd = vnorm(vsub(sc.target, eye));
    if vlen(vsub(sc.target, eye)) < 1e-9 {
        fwd = [0.0, 0.0, -1.0];
    }
    let up_hint = if fwd[1].abs() > 0.999 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let right = vnorm(vcross(fwd, up_hint));
    let up = vcross(right, fwd);
    let tan = (sc.fov.to_radians() * 0.5).tan().max(1e-4);
    let aspect = if h > 0 { w as f32 / h as f32 } else { 1.0 };
    let shadow = if sc.shadow && sc.sun_str > 0.0 && !sc.tris.is_empty() { build_shadow(&sc.tris, sc.sun) } else { None };
    let mut frame = Frame {
        w,
        h,
        ss,
        bg: sc.bg,
        opaque: Vec::with_capacity(sc.tris.len()),
        trans: Vec::new(),
        lights: LightSet {
            eye,
            sun: sc.sun,
            sun_str: sc.sun_str,
            glow: sc.glow,
            lamps: sc.lamps.clone(),
            shadow,
        },
    };
    for tri in &sc.tris {
        if tri.alpha <= 0.001 {
            continue;
        }
        let centroid = vmul(vadd(vadd(tri.v[0], tri.v[1]), tri.v[2]), 1.0 / 3.0);
        let dist = vlen(vsub(centroid, eye));
        if tri.closed && vdot(tri.face, vsub(eye, centroid)) <= 0.0 {
            continue;
        }
        let src: [CVert; 3] = [
            CVert { c: [0.0; 3], w: tri.v[0], n: tri.n[0] },
            CVert { c: [0.0; 3], w: tri.v[1], n: tri.n[1] },
            CVert { c: [0.0; 3], w: tri.v[2], n: tri.n[2] },
        ];
        let mut cam = src;
        for i in 0..3 {
            let rel = vsub(cam[i].w, eye);
            cam[i].c = [vdot(rel, right), vdot(rel, up), vdot(rel, fwd)];
        }
        // Clip against the near plane.
        let mut poly = [CVert { c: [0.0; 3], w: [0.0; 3], n: [0.0; 3] }; 4];
        let mut cnt = 0usize;
        for i in 0..3 {
            let a = cam[i];
            let b = cam[(i + 1) % 3];
            let ain = a.c[2] >= NEAR;
            let bin = b.c[2] >= NEAR;
            if ain {
                poly[cnt] = a;
                cnt += 1;
            }
            if ain != bin {
                let t = (NEAR - a.c[2]) / (b.c[2] - a.c[2]);
                let mixv = |u: V3, v: V3| [u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t, u[2] + (v[2] - u[2]) * t];
                let v = CVert { c: mixv(a.c, b.c), w: mixv(a.w, b.w), n: mixv(a.n, b.n) };
                if cnt < 4 {
                    poly[cnt] = v;
                    cnt += 1;
                }
            }
        }
        if cnt < 3 {
            continue;
        }
        let proj = |v: CVert| -> Option<(PV, f32, f32)> {
            if v.c[2] <= 0.0 || !v.c[2].is_finite() {
                return None;
            }
            let ndc_x = v.c[0] / (v.c[2] * tan * aspect);
            let ndc_y = v.c[1] / (v.c[2] * tan);
            let px = (ndc_x * 0.5 + 0.5) * w as f32 * ss as f32;
            let py = (1.0 - (ndc_y * 0.5 + 0.5)) * h as f32 * ss as f32;
            if !px.is_finite() || !py.is_finite() {
                return None;
            }
            let iz = 1.0 / v.c[2];
            let pv = PV { iz, wp: vmul(v.w, iz), wn: vmul(v.n, iz) };
            Some((pv, px, py))
        };
        for i in 1..cnt - 1 {
            let Some(a) = proj(poly[0]) else { continue };
            let Some(b) = proj(poly[i]) else { continue };
            let Some(c) = proj(poly[i + 1]) else { continue };
            add_projected(&mut frame, tri, [a.0, b.0, c.0], [a.1, b.1, c.1], [a.2, b.2, c.2], dist);
        }
    }
    // Far to near, so that each layer blends over what is already behind it.
    frame.trans.sort_by(|a, b| b.dist.partial_cmp(&a.dist).unwrap_or(std::cmp::Ordering::Equal));
    frame
}

fn shade(frame: &Frame, tri: &PTri, p: V3, n: V3, view: V3) -> V3 {
    let l = &frame.lights;
    let mut lit = [l.glow, l.glow, l.glow];
    let mut spec = [0.0f32; 3];
    let exp = 8.0 + 64.0 * tri.shine;
    if l.sun_str > 0.0 {
        let ndl = vdot(n, l.sun).max(0.0);
        if ndl > 0.0 {
            let vis = match &l.shadow {
                // A little above the surface, so that it does not shade itself.
                Some(s) => s.factor(vadd(p, vmul(n, s.bias))),
                None => 1.0,
            };
            let d = l.sun_str * ndl * vis;
            lit[0] += d;
            lit[1] += d;
            lit[2] += d;
            if tri.shine > 0.0 && vis > 0.0 {
                let h = vnorm(vadd(l.sun, view));
                let ndh = vdot(n, h).max(0.0);
                if ndh > 0.0 {
                    let s = ndh.powf(exp) * tri.shine * l.sun_str * vis;
                    spec[0] += s;
                    spec[1] += s;
                    spec[2] += s;
                }
            }
        }
    }
    for lamp in &l.lamps {
        let dv = vsub(lamp.pos, p);
        let d2 = vdot(dv, dv);
        if !d2.is_finite() || d2 > 1e12 {
            continue;
        }
        let dist = d2.sqrt();
        if dist < 1e-4 {
            continue;
        }
        let dir = vmul(dv, 1.0 / dist);
        let ndl = vdot(n, dir).max(0.0);
        if ndl <= 0.0 {
            continue;
        }
        let att = lamp.strength / (1.0 + 0.08 * d2);
        if att < 1e-4 {
            continue;
        }
        let f = att * ndl;
        for c in 0..3 {
            lit[c] += lamp.col[c] * f;
        }
        if tri.shine > 0.0 {
            let h = vnorm(vadd(dir, view));
            let ndh = vdot(n, h).max(0.0);
            if ndh > 0.0 {
                let s = ndh.powf(exp) * tri.shine * att;
                for c in 0..3 {
                    spec[c] += lamp.col[c] * s;
                }
            }
        }
    }
    [
        (tri.col[0] * lit[0] + spec[0]).clamp(0.0, 1.0),
        (tri.col[1] * lit[1] + spec[1]).clamp(0.0, 1.0),
        (tri.col[2] * lit[2] + spec[2]).clamp(0.0, 1.0),
    ]
}

#[allow(clippy::too_many_arguments)]
fn raster_one(
    frame: &Frame,
    t: &PTri,
    py: f32,
    ss: usize,
    col: &mut [[f32; 4]],
    zb: &mut [f32],
    pz: &mut [f32],
    pid: &mut [i64],
    trans: bool,
) {
    let v = &t.v;
    let iz2 = v[2].iz;
    let diz0 = v[0].iz - iz2;
    let diz1 = v[1].iz - iz2;
    let mut dwp = [[0.0f32; 3]; 2];
    let mut dwn = [[0.0f32; 3]; 2];
    for c in 0..3 {
        dwp[0][c] = v[0].wp[c] - v[2].wp[c];
        dwp[1][c] = v[1].wp[c] - v[2].wp[c];
        dwn[0][c] = v[0].wn[c] - v[2].wn[c];
        dwn[1][c] = v[1].wn[c] - v[2].wn[c];
    }
    let x_start = t.x0 as f32 + 0.5;
    let mut w0 = t.e0[0] * x_start + t.e0[1] * py + t.e0[2];
    let mut w1 = t.e1[0] * x_start + t.e1[1] * py + t.e1[2];
    let d0 = t.e0[0];
    let d1 = t.e1[0];
    for ix in t.x0..=t.x1 {
        let w2 = 1.0 - w0 - w1;
        if w0 >= -1e-6 && w1 >= -1e-6 && w2 >= -1e-6 {
            let iz = iz2 + w0 * diz0 + w1 * diz1;
            if iz > 1e-7 && iz.is_finite() {
                let uix = ix as usize;
                // A tiny bias stops the two triangles of one see-through face from blending twice on their shared edge.
                let tol = if trans { 1e-5 } else { 0.0 };
                if iz > zb[uix] + tol {
                    let inv = 1.0 / iz;
                    let wp2 = v[2].wp;
                    let wn2 = v[2].wn;
                    let p = [
                        (wp2[0] + w0 * dwp[0][0] + w1 * dwp[1][0]) * inv,
                        (wp2[1] + w0 * dwp[0][1] + w1 * dwp[1][1]) * inv,
                        (wp2[2] + w0 * dwp[0][2] + w1 * dwp[1][2]) * inv,
                    ];
                    let mut n = [
                        (wn2[0] + w0 * dwn[0][0] + w1 * dwn[1][0]) * inv,
                        (wn2[1] + w0 * dwn[0][1] + w1 * dwn[1][1]) * inv,
                        (wn2[2] + w0 * dwn[0][2] + w1 * dwn[1][2]) * inv,
                    ];
                    let nl = vlen(n);
                    if nl > 1e-9 && nl.is_finite() {
                        n = vmul(n, 1.0 / nl);
                    } else {
                        n = [0.0, 1.0, 0.0];
                    }
                    let view = vnorm(vsub(frame.lights.eye, p));
                    if vdot(n, view) < 0.0 {
                        n = vmul(n, -1.0);
                    }
                    let rgb = shade(frame, t, p, n, view);
                    let a = t.alpha;
                    let dst = &mut col[uix];
                    zb[uix] = iz;
                    if trans {
                        let k = 1.0 - a;
                        dst[0] = rgb[0] * a + dst[0] * k;
                        dst[1] = rgb[1] * a + dst[1] * k;
                        dst[2] = rgb[2] * a + dst[2] * k;
                        dst[3] = a + dst[3] * k;
                    } else {
                        dst[0] = rgb[0] * a;
                        dst[1] = rgb[1] * a;
                        dst[2] = rgb[2] * a;
                        dst[3] = a;
                    }
                    let pix = uix / ss;
                    if iz > pz[pix] {
                        pz[pix] = iz;
                        pid[pix] = t.name;
                    }
                }
            }
        }
        w0 += d0;
        w1 += d1;
    }
}

fn render_strip(frame: &Frame, y_start: usize, rows: usize, px_out: &mut [u32], pick_out: &mut [i64]) {
    let w = frame.w;
    let ss = frame.ss;
    let sw = w * ss;
    let mut col = vec![[0.0f32; 4]; sw];
    let mut zb = vec![0.0f32; sw];
    let mut acc = vec![[0.0f32; 4]; w];
    let mut pz = vec![0.0f32; w];
    let mut pid = vec![-1i64; w];
    let inv = 1.0 / (ss * ss) as f32;
    // Bin triangles by the rows they touch, so every scanline only looks at its own triangles.
    let (first_sy, last_sy) = (y_start * ss, (y_start + rows) * ss);
    let mut bins: Vec<Vec<u32>> = (0..rows).map(|_| Vec::new()).collect();
    let mut tbins: Vec<Vec<u32>> = (0..rows).map(|_| Vec::new()).collect();
    let place = |tris: &[PTri], out: &mut Vec<Vec<u32>>| {
        for (i, t) in tris.iter().enumerate() {
            let a = t.y0.max(first_sy as i32);
            let b = t.y1.min(last_sy as i32 - 1);
            if a > b {
                continue;
            }
            for sy in a..=b {
                let r = sy as usize / ss - y_start;
                if r < rows {
                    out[r].push(i as u32);
                }
            }
        }
    };
    place(&frame.opaque, &mut bins);
    place(&frame.trans, &mut tbins);
    for r in 0..rows {
        let y = y_start + r;
        for a in acc.iter_mut() {
            *a = [0.0; 4];
        }
        for a in pz.iter_mut() {
            *a = 0.0;
        }
        for a in pid.iter_mut() {
            *a = -1;
        }
        for k in 0..ss {
            let sy = (y * ss + k) as i32;
            col.fill(frame.bg);
            zb.fill(0.0);
            let py = sy as f32 + 0.5;
            for &ti in &bins[r] {
                let t = &frame.opaque[ti as usize];
                if sy < t.y0 || sy > t.y1 {
                    continue;
                }
                raster_one(frame, t, py, ss, &mut col, &mut zb, &mut pz, &mut pid, false);
            }
            for &ti in &tbins[r] {
                let t = &frame.trans[ti as usize];
                if sy < t.y0 || sy > t.y1 {
                    continue;
                }
                raster_one(frame, t, py, ss, &mut col, &mut zb, &mut pz, &mut pid, true);
            }
            for x in 0..w {
                let base = x * ss;
                let mut c = [0.0f32; 4];
                for j in 0..ss {
                    let s = col[base + j];
                    c[0] += s[0];
                    c[1] += s[1];
                    c[2] += s[2];
                    c[3] += s[3];
                }
                let a = &mut acc[x];
                a[0] += c[0];
                a[1] += c[1];
                a[2] += c[2];
                a[3] += c[3];
            }
        }
        let base_out = r * w;
        for x in 0..w {
            let a = acc[x];
            let mut c = [0u32; 4];
            for i in 0..4 {
                c[i] = (a[i] * inv * 255.0).round().clamp(0.0, 255.0) as u32;
            }
            px_out[base_out + x] = c[3] << 24 | c[0] << 16 | c[1] << 8 | c[2];
            pick_out[base_out + x] = pid[x];
        }
    }
}

fn render(frame: &mut Frame, px: &mut [u32], pick: &mut [i64]) {
    let w = frame.w;
    let h = frame.h;
    if w == 0 || h == 0 || px.len() < w * h || pick.len() < w * h {
        return;
    }
    let nthreads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 64).min(h.max(1));
    let chunk = h.div_ceil(nthreads);
    std::thread::scope(|s| {
        let mut px_rest = &mut px[..w * h];
        let mut pick_rest = &mut pick[..w * h];
        let mut y0 = 0usize;
        while y0 < h {
            let rows = chunk.min(h - y0);
            let (px_chunk, rest) = px_rest.split_at_mut(rows * w);
            px_rest = rest;
            let (pick_chunk, rest2) = pick_rest.split_at_mut(rows * w);
            pick_rest = rest2;
            let f = &*frame;
            s.spawn(move || render_strip(f, y0, rows, px_chunk, pick_chunk));
            y0 += rows;
        }
    });
}

// Public functions called by compiled code.

pub extern "C" fn scene_start(background: P) -> i64 {
    start_with(unsafe { st(background) });
    0
}
fn start_with(s: &str) {
    let c = draw::color(s).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let a = c[3].clamp(0.0, 1.0);
    let bg = [c[0] * a, c[1] * a, c[2] * a, a];
    with_scene(|sc| {
        sc.reset_frame();
        sc.bg = bg;
    });
    let mut packed = [0u32; 4];
    for i in 0..4 {
        packed[i] = (bg[i].clamp(0.0, 1.0) * 255.0).round() as u32;
    }
    let p = packed[3] << 24 | packed[0] << 16 | packed[1] << 8 | packed[2];
    draw::with(|d| {
        d.start_frame();
        d.px.fill(p);
    });
}

pub extern "C" fn scene_camera(x: f64, y: f64, z: f64, lx: f64, ly: f64, lz: f64) -> i64 {
    let (Some(x), Some(y), Some(z), Some(lx), Some(ly), Some(lz)) = (coord(x), coord(y), coord(z), coord(lx), coord(ly), coord(lz)) else {
        return 0;
    };
    let eye = [x, y, z];
    let target = [lx, ly, lz];
    if vlen(vsub(target, eye)) < 1e-6 {
        return 0;
    }
    with_scene(|sc| {
        sc.eye = eye;
        sc.target = target;
    });
    0
}

pub extern "C" fn scene_zoom(angle: f64) -> i64 {
    if !angle.is_finite() {
        return 0;
    }
    let f = angle.clamp(1.0, 170.0) as f32;
    with_scene(|sc| sc.fov = f);
    0
}

pub extern "C" fn scene_light(x: f64, y: f64, z: f64, strength: f64) -> i64 {
    let (Some(x), Some(y), Some(z)) = (coord(x), coord(y), coord(z)) else { return 0 };
    if !strength.is_finite() {
        return 0;
    }
    let dir = [x, y, z];
    if vlen(dir) < 1e-6 {
        return 0;
    }
    let d = vnorm(dir);
    with_scene(|sc| {
        sc.sun = d;
        sc.sun_str = strength.clamp(0.0, 10.0) as f32;
    });
    0
}

pub extern "C" fn scene_glow(strength: f64) -> i64 {
    if !strength.is_finite() {
        return 0;
    }
    let v = strength.clamp(0.0, 5.0) as f32;
    with_scene(|sc| sc.glow = v);
    0
}

pub extern "C" fn scene_lamp(x: f64, y: f64, z: f64, strength: f64, color: P) -> i64 {
    let (Some(x), Some(y), Some(z)) = (coord(x), coord(y), coord(z)) else { return 0 };
    if !strength.is_finite() || strength <= 0.0 {
        return 0;
    }
    let col = parse_color(unsafe { st(color) });
    let s = strength.clamp(0.0, 10.0) as f32;
    with_scene(|sc| {
        if sc.lamps.len() < MAX_LAMPS {
            sc.lamps.push(Lamp { pos: [x, y, z], col, strength: s });
        }
    });
    0
}

pub extern "C" fn scene_box(w: f64, h: f64, d: f64, color: P) -> i64 {
    let (w, h, d) = (size(w), size(h), size(d));
    if w <= 0.0 || h <= 0.0 || d <= 0.0 {
        return 0;
    }
    let col = parse_color(unsafe { st(color) });
    with_scene(|sc| {
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        sc.box_geometry(w, h, d, col, true, name, shine, alpha);
    });
    0
}

fn add_ball(r: f64, color: P) {
    let r = size(r);
    if r <= 0.0 {
        return;
    }
    let col = parse_color(unsafe { st(color) });
    with_scene(|sc| {
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        sc.ball_geometry(r, col, name, shine, alpha);
    });
}

pub extern "C" fn scene_ball(r: f64, color: P) -> i64 {
    add_ball(r, color);
    0
}
pub extern "C" fn scene_tube(r: f64, h: f64, color: P) -> i64 {
    let (r, h) = (size(r), size(h));
    if r <= 0.0 || h <= 0.0 {
        return 0;
    }
    let col = parse_color(unsafe { st(color) });
    with_scene(|sc| {
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        sc.tube_geometry(r, h, col, name, shine, alpha);
    });
    0
}
pub extern "C" fn scene_cone(r: f64, h: f64, color: P) -> i64 {
    let (r, h) = (size(r), size(h));
    if r <= 0.0 || h <= 0.0 {
        return 0;
    }
    let col = parse_color(unsafe { st(color) });
    with_scene(|sc| {
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        sc.cone_geometry(r, h, col, name, shine, alpha);
    });
    0
}
pub extern "C" fn scene_ring(r: f64, thick: f64, color: P) -> i64 {
    let (r, th) = (size(r), size(thick));
    if r <= 0.0 || th <= 0.0 {
        return 0;
    }
    let col = parse_color(unsafe { st(color) });
    with_scene(|sc| {
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        sc.ring_geometry(r, th, col, name, shine, alpha);
    });
    0
}
pub extern "C" fn scene_floor(sz: f64, c1: P, c2: P) -> i64 {
    let s = size(sz);
    if s <= 0.0 {
        return 0;
    }
    let a = parse_color(unsafe { st(c1) });
    let b = parse_color(unsafe { st(c2) });
    with_scene(|sc| {
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        sc.floor_geometry(s, a, b, name, shine, alpha);
    });
    0
}

#[allow(clippy::too_many_arguments)]
pub extern "C" fn scene_triangle(
    x1: f64,
    y1: f64,
    z1: f64,
    x2: f64,
    y2: f64,
    z2: f64,
    x3: f64,
    y3: f64,
    z3: f64,
    color: P,
) -> i64 {
    let r = [
        coord(x1).zip(coord(y1)).zip(coord(z1)),
        coord(x2).zip(coord(y2)).zip(coord(z2)),
        coord(x3).zip(coord(y3)).zip(coord(z3)),
    ];
    let v = r.map(|p| match p {
        Some(((x, y), z)) => Some([x, y, z]),
        None => None,
    });
    let [Some(a), Some(b), Some(c)] = v else { return 0 };
    let col = parse_color(unsafe { st(color) });
    with_scene(|sc| {
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        sc.push_tri([a, b, c], [[0.0; 3]; 3], col, false, name, shine, alpha);
    });
    0
}

pub extern "C" fn scene_mesh(points: P, faces: P, color: P) -> i64 {
    let raw_pts = unsafe { items(points) };
    let raw_faces = unsafe { items(faces) };
    let np = raw_pts.len() / 3;
    let nf = raw_faces.len() / 3;
    if np == 0 || nf == 0 {
        return 0;
    }
    let mut verts = Vec::with_capacity(np);
    let mut ok = true;
    for i in 0..np {
        let x = f64::from_bits(raw_pts[i * 3] as u64);
        let y = f64::from_bits(raw_pts[i * 3 + 1] as u64);
        let z = f64::from_bits(raw_pts[i * 3 + 2] as u64);
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            ok = false;
            break;
        }
        verts.push([x.clamp(-1e6, 1e6) as f32, y.clamp(-1e6, 1e6) as f32, z.clamp(-1e6, 1e6) as f32]);
    }
    if !ok {
        return 0;
    }
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for i in 0..nf {
        let a = raw_faces[i * 3];
        let b = raw_faces[i * 3 + 1];
        let c = raw_faces[i * 3 + 2];
        if a < 0 || b < 0 || c < 0 || a as usize >= np || b as usize >= np || c as usize >= np {
            continue;
        }
        tris.push([a as usize, b as usize, c as usize]);
        if tris.len() >= MAX_TRIS {
            break;
        }
    }
    if tris.is_empty() {
        return 0;
    }
    let mut norms = vec![[0.0f32; 3]; np];
    for &[a, b, c] in &tris {
        let f = vcross(vsub(verts[b], verts[a]), vsub(verts[c], verts[a]));
        norms[a] = vadd(norms[a], f);
        norms[b] = vadd(norms[b], f);
        norms[c] = vadd(norms[c], f);
    }
    for n in norms.iter_mut() {
        *n = if vlen(*n) > 1e-12 { vnorm(*n) } else { [0.0, 1.0, 0.0] };
    }
    let col = parse_color(unsafe { st(color) });
    with_scene(|sc| {
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        for &[a, b, c] in &tris {
            sc.push_tri([verts[a], verts[b], verts[c]], [norms[a], norms[b], norms[c]], col, false, name, shine, alpha);
        }
    });
    0
}

#[allow(clippy::too_many_arguments)]
pub extern "C" fn scene_line(x1: f64, y1: f64, z1: f64, x2: f64, y2: f64, z2: f64, width: f64, color: P) -> i64 {
    let Some(((ax, ay), az)) = coord(x1).zip(coord(y1)).zip(coord(z1)) else { return 0 };
    let Some(((bx, by), bz)) = coord(x2).zip(coord(y2)).zip(coord(z2)) else { return 0 };
    let w = size(width);
    if w <= 0.0 {
        return 0;
    }
    let a = [ax, ay, az];
    let b = [bx, by, bz];
    let d = vsub(b, a);
    let len = vlen(d);
    if len < 1e-6 {
        return 0;
    }
    let dir = vmul(d, 1.0 / len);
    let hint = if dir[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let side1 = vnorm(vcross(dir, hint));
    let side2 = vcross(dir, side1);
    let center = vmul(vadd(a, b), 0.5);
    let lm = Mat { r: [[side1[0], side2[0], dir[0]], [side1[1], side2[1], dir[1]], [side1[2], side2[2], dir[2]]], t: center };
    let col = parse_color(unsafe { st(color) });
    with_scene(|sc| {
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        let saved = sc.mat;
        sc.mat = saved.then(&lm);
        sc.box_geometry(w, w, len, col, true, name, shine, alpha);
        sc.mat = saved;
    });
    0
}

pub extern "C" fn scene_push() -> i64 {
    with_scene(|sc| {
        if sc.stack.len() < STACK_MAX {
            let m = sc.mat;
            sc.stack.push(m);
        }
    });
    0
}
pub extern "C" fn scene_pop() -> i64 {
    with_scene(|sc| {
        if let Some(m) = sc.stack.pop() {
            sc.mat = m;
        }
    });
    0
}
pub extern "C" fn scene_shift(x: f64, y: f64, z: f64) -> i64 {
    let (Some(x), Some(y), Some(z)) = (coord(x), coord(y), coord(z)) else { return 0 };
    with_scene(|sc| {
        let n = Mat { r: Mat::id().r, t: [x, y, z] };
        let m = sc.mat.then(&n);
        if m.r.iter().flatten().all(|v| v.is_finite()) && finite3(m.t) {
            sc.mat = m;
        }
    });
    0
}
fn turn(axis: usize, deg: f64) -> i64 {
    if !deg.is_finite() {
        return 0;
    }
    let r = deg.to_radians() as f32;
    let (s, c) = (r.sin(), r.cos());
    let rmat = match axis {
        0 => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
        1 => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
        _ => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
    };
    with_scene(|sc| {
        let n = Mat { r: rmat, t: [0.0; 3] };
        let m = sc.mat.then(&n);
        if m.r.iter().flatten().all(|v| v.is_finite()) && finite3(m.t) {
            sc.mat = m;
        }
    });
    0
}
pub extern "C" fn scene_turn_x(deg: f64) -> i64 {
    turn(0, deg)
}
pub extern "C" fn scene_turn_y(deg: f64) -> i64 {
    turn(1, deg)
}
pub extern "C" fn scene_turn_z(deg: f64) -> i64 {
    turn(2, deg)
}
pub extern "C" fn scene_scale(f: f64) -> i64 {
    if !f.is_finite() {
        return 0;
    }
    let k = f.clamp(-1e4, 1e4) as f32;
    if k.abs() < 1e-4 {
        return 0;
    }
    with_scene(|sc| {
        let mut r = sc.mat.r;
        for row in &mut r {
            for v in row.iter_mut() {
                *v *= k;
            }
        }
        if r.iter().flatten().all(|v| v.is_finite()) {
            sc.mat.r = r;
        }
    });
    0
}
pub extern "C" fn scene_shine(amount: f64) -> i64 {
    if !amount.is_finite() {
        return 0;
    }
    let v = amount.clamp(0.0, 1.0) as f32;
    with_scene(|sc| sc.shine = v);
    0
}
pub extern "C" fn scene_smooth(on: i64) -> i64 {
    with_scene(|sc| sc.smooth = on != 0);
    0
}
pub extern "C" fn scene_see(amount: f64) -> i64 {
    if !amount.is_finite() {
        return 0;
    }
    let v = amount.clamp(0.0, 1.0) as f32;
    with_scene(|sc| sc.see = v);
    0
}
pub extern "C" fn scene_shadow(on: i64) -> i64 {
    with_scene(|sc| sc.shadow = on != 0);
    0
}

pub extern "C" fn scene_draw() -> i64 {
    let (w, h) = draw::with(|d| (d.w, d.h));
    if w == 0 || h == 0 {
        return 0;
    }
    let mut frame = with_scene(|sc| build_frame(sc, w, h));
    let mut pick = with_scene(|sc| if sc.pick.len() == w * h { std::mem::take(&mut sc.pick) } else { vec![-1i64; w * h] });
    draw::with(|d| {
        if d.w == frame.w && d.h == frame.h {
            render(&mut frame, &mut d.px, &mut pick);
        }
    });
    with_scene(|sc| {
        sc.pick = pick;
        sc.pick_w = w;
        sc.pick_h = h;
    });
    0
}

pub extern "C" fn scene_pick(mx: f64, my: f64) -> i64 {
    if !mx.is_finite() || !my.is_finite() {
        return -1;
    }
    let (px, py) = draw::with(|d| d.to_px(mx, my));
    if !px.is_finite() || !py.is_finite() {
        return -1;
    }
    let x = px.floor();
    let y = py.floor();
    with_scene(|sc| {
        if x < 0.0 || y < 0.0 || x >= sc.pick_w as f64 || y >= sc.pick_h as f64 {
            return -1;
        }
        let idx = y as usize * sc.pick_w + x as usize;
        sc.pick.get(idx).copied().unwrap_or(-1)
    })
}

pub extern "C" fn scene_name(n: i64) -> i64 {
    with_scene(|sc| {
        sc.cur_name = Some(n);
        sc.auto_name = n;
    });
    0
}

fn color_hex(c: V3) -> u32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    q(c[0]) << 16 | q(c[1]) << 8 | q(c[2])
}

pub extern "C" fn scene_save(path: P) -> i64 {
    let path = unsafe { st(path) };
    if path.is_empty() {
        return 0;
    }
    let tris = with_scene(|sc| sc.tris.clone());
    let mtl_path = std::path::Path::new(path).with_extension("mtl");
    let mtl_name = mtl_path.file_name().and_then(|s| s.to_str()).unwrap_or("scene.mtl");
    let mut obj = String::new();
    use std::fmt::Write as _;
    let _ = writeln!(obj, "mtllib {mtl_name}");
    let mut mats: Vec<(u32, V3)> = Vec::new();
    let mut cur: Option<u32> = None;
    let mut vi = 1usize;
    for t in &tris {
        let key = color_hex(t.col);
        if cur != Some(key) {
            if !mats.iter().any(|m| m.0 == key) {
                mats.push((key, t.col));
            }
            let _ = writeln!(obj, "usemtl c_{key:06x}");
            cur = Some(key);
        }
        for p in t.v {
            if !finite3(p) {
                continue;
            }
            let _ = writeln!(obj, "v {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
        }
        let _ = writeln!(obj, "f {} {} {}", vi, vi + 1, vi + 2);
        vi += 3;
    }
    let mut mtl = String::new();
    for (key, c) in &mats {
        let _ = writeln!(mtl, "newmtl c_{key:06x}");
        let _ = writeln!(mtl, "Kd {:.6} {:.6} {:.6}", c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0));
        let _ = writeln!(mtl, "Ka 0 0 0\nKs 0 0 0\nNs 1\nd 1\nillum 1");
    }
    let a = std::fs::write(path, obj).is_ok();
    let b = std::fs::write(&mtl_path, mtl).is_ok();
    (a && b) as i64
}

fn load_model(path: &str) -> i64 {
    let mut sc = SCENE.lock().unwrap();
    let sc = sc.get_or_insert_with(Scene::new);
    if let Some(id) = sc.model_ids.get(path) {
        return *id;
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return -1;
    };
    let mut verts: Vec<V3> = Vec::new();
    let mut faces: Vec<[usize; 3]> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split_whitespace();
        match it.next() {
            Some("v") => {
                let x = it.next().and_then(|s| s.parse::<f32>().ok());
                let y = it.next().and_then(|s| s.parse::<f32>().ok());
                let z = it.next().and_then(|s| s.parse::<f32>().ok());
                let (Some(x), Some(y), Some(z)) = (x, y, z) else { continue };
                let f = |v: f32| if v.is_finite() { v.clamp(-1e6, 1e6) } else { 0.0 };
                verts.push([f(x), f(y), f(z)]);
            }
            Some("f") => {
                let n = verts.len() as i64;
                let mut ids: Vec<usize> = Vec::new();
                for tok in it {
                    let Some(num) = tok.split('/').next() else { continue };
                    let Ok(k) = num.parse::<i64>() else {
                        ids.clear();
                        break;
                    };
                    let idx = if k < 0 { n + k } else { k - 1 };
                    if idx < 0 || idx >= n {
                        ids.clear();
                        break;
                    }
                    ids.push(idx as usize);
                }
                if ids.len() >= 3 {
                    for i in 1..ids.len() - 1 {
                        faces.push([ids[0], ids[i], ids[i + 1]]);
                        if faces.len() >= MAX_TRIS {
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
        if faces.len() >= MAX_TRIS {
            break;
        }
    }
    let mut normals = vec![[0.0f32; 3]; verts.len()];
    for &[a, b, c] in &faces {
        let f = vcross(vsub(verts[b], verts[a]), vsub(verts[c], verts[a]));
        normals[a] = vadd(normals[a], f);
        normals[b] = vadd(normals[b], f);
        normals[c] = vadd(normals[c], f);
    }
    for n in normals.iter_mut() {
        *n = if vlen(*n) > 1e-12 { vnorm(*n) } else { [0.0, 1.0, 0.0] };
    }
    let id = sc.models.len() as i64;
    sc.models.push(Model { verts, faces, normals });
    sc.model_ids.insert(path.to_string(), id);
    id
}

pub extern "C" fn scene_load(path: P) -> i64 {
    let p = unsafe { st(path) };
    if p.is_empty() {
        return -1;
    }
    load_model(p)
}

pub extern "C" fn scene_model(id: i64, color: P) -> i64 {
    if id < 0 {
        return 0;
    }
    let col = parse_color(unsafe { st(color) });
    with_scene(|sc| {
        let Some(model) = sc.models.get(id as usize) else { return };
        let verts = model.verts.clone();
        let faces = model.faces.clone();
        let norms = model.normals.clone();
        let name = sc.body_name();
        let (shine, alpha) = (sc.shine, sc.alpha());
        let smooth = sc.smooth;
        for &[a, b, c] in &faces {
            let ln = if smooth {
                [norms[a], norms[b], norms[c]]
            } else {
                [[0.0; 3]; 3]
            };
            sc.push_tri([verts[a], verts[b], verts[c]], ln, col, false, name, shine, alpha);
        }
    });
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normals_turn_with_the_body() {
        let (s, c) = 1.1f32.sin_cos();
        let m = Mat { r: [[2.0 * c, 0.0, s], [0.0, 1.0, 0.0], [-2.0 * s, 0.0, c]], t: [0.0; 3] };
        // A direction in the surface and the normal stay at a right angle.
        let (n, along) = ([0.6, 0.0, 0.8], [0.8, 0.0, -0.6]);
        assert!(vdot(m.normal(n), m.dir(along)).abs() < 1e-5);
        assert!(vdot(m.normal(n), m.dir(n)) > 0.0);
    }
}
