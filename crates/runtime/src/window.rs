//! A window to draw on. The program draws a whole frame, `show` puts it on the
//! screen and waits for the next one.
//!
//! Tests set KIN_WINDOW to a script such as `400x300 wait5 a @10,20 look q`:
//! no window opens, each `show` takes one step, `look` writes the picture as
//! text and `save:a.png` writes it to a file.

use crate::draw::{DRAW, Draw};
use crate::{P, mk_str, now_ms, st};
use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// What happened since the last frame. The thread of the window fills it, so it
/// is never locked while the system is called.
#[derive(Default)]
struct Input {
    keys: VecDeque<String>,
    held: HashSet<String>,
    mouse: (f64, f64),
    down: bool,
    clicked: bool,
    right: bool,
    wheel: f64,
    /// Parts that move the window: of this frame, and of the one being drawn.
    areas: Vec<[f64; 4]>,
    next_areas: Vec<[f64; 4]>,
    /// Number of the mouse pointer in the system.
    pointer: usize,
    big: bool,
    closed: bool,
    focus: bool,
    /// New size in pixels, and pixels per unit.
    size: Option<(usize, usize)>,
    scale: f64,
    high: u16,
}
static INPUT: Mutex<Option<Input>> = Mutex::new(None);
fn input<T>(f: impl FnOnce(&mut Input) -> T) -> T {
    f(INPUT.lock().unwrap().get_or_insert_with(|| Input { scale: 1.0, focus: true, pointer: 32512, ..Default::default() }))
}

struct Window {
    #[cfg_attr(not(windows), allow(dead_code))]
    handle: usize,
    script: Option<VecDeque<String>>,
    last: f64,
    clicked: bool,
    right: bool,
    wheel: f64,
}
static WINDOW: Mutex<Option<Window>> = Mutex::new(None);

fn s<'a>(p: P) -> &'a str {
    unsafe { st(p) }
}
fn open(title: &str, w: f64, h: f64, bare: bool) {
    let (w, h) = (w.clamp(100.0, 10000.0), h.clamp(60.0, 10000.0));
    let mut win = Window { handle: 0, script: None, last: now_ms(), clicked: false, right: false, wheel: 0.0 };
    let (mut pw, mut ph) = (w as usize, h as usize);
    if let Ok(t) = std::env::var("KIN_WINDOW") {
        let mut v: VecDeque<String> = t.split_whitespace().map(String::from).collect();
        if let Some((a, b)) = v.front().and_then(|f| f.split_once('x')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))) {
            (pw, ph) = (a, b);
            v.pop_front();
        }
        win.script = Some(v);
    } else {
        match sys::open(title.to_string(), w, h, bare) {
            Some((h, a, b)) => (win.handle, pw, ph) = (h, a, b),
            None => {
                crate::flush();
                eprintln!("cannot open a window on this computer");
                std::process::exit(1);
            }
        }
    }
    let mut d = Draw::new(1, 1, 1.0);
    d.resize(pw, ph, input(|i| i.scale));
    *DRAW.lock().unwrap() = Some(d);
    *WINDOW.lock().unwrap() = Some(win);
}
/// Runs `f` on the open window; opens one if the program forgot to.
fn with<T>(f: impl FnOnce(&mut Window) -> T) -> T {
    if WINDOW.lock().unwrap().is_none() {
        open("Kinetica", 800.0, 600.0, false);
    }
    f(WINDOW.lock().unwrap().as_mut().unwrap())
}

pub extern "C" fn window_open(t: P, w: f64, h: f64) {
    if WINDOW.lock().unwrap().is_none() {
        open(s(t), w, h, false);
    }
}
/// A window without a title bar: the program draws the bar itself.
pub extern "C" fn window_open_bare(t: P, w: f64, h: f64) {
    if WINDOW.lock().unwrap().is_none() {
        open(s(t), w, h, true);
    }
}
pub extern "C" fn window_drag_area(x: f64, y: f64, w: f64, h: f64) {
    input(|i| i.next_areas.push([x, y, x + w, y + h]));
}
pub extern "C" fn window_minimize() {
    let h = with(|w| w.handle);
    sys::show(h, 6);
}
/// Fills the screen, or goes back to the old size.
pub extern "C" fn window_maximize() {
    let h = with(|w| w.handle);
    sys::show(h, if input(|i| i.big) { 9 } else { 3 });
}
pub extern "C" fn window_maximized() -> i64 {
    input(|i| i.big) as i64
}
pub extern "C" fn window_right_clicked() -> i64 {
    with(|w| w.right) as i64
}
pub extern "C" fn window_pointer(n: P) {
    let n = match s(n) {
        "text" => 32513,
        "hand" => 32649,
        "wait" => 32514,
        _ => 32512,
    };
    input(|i| i.pointer = n);
}
/// Colors for the bar at the top of the window.
pub fn frame(page: u32, text: u32) {
    #[cfg(windows)]
    if let Some(h) = WINDOW.lock().unwrap().as_ref().map(|w| w.handle).filter(|h| *h != 0) {
        sys::frame(h, page, text);
    }
    #[cfg(not(windows))]
    let _ = (page, text);
}
/// Arrows while the mouse can move a border: 1 to the sides, 2 up and down, 0 the usual pointer.
pub fn border_pointer(kind: usize) {
    input(|i| i.pointer = [32512, 32644, 32645][kind]);
}
/// The program decides itself about its end: the cross of the window only tells it so.
pub static STAY: AtomicBool = AtomicBool::new(false);
pub static LEAVE: AtomicBool = AtomicBool::new(false);
/// Shows the frame. Gives false when the window was closed.
pub extern "C" fn window_show() -> i64 {
    if input(|i| i.closed) {
        return 0;
    }
    let (handle, next) = with(|w| (w.handle, w.last + 16.0));
    if handle == 0 {
        with(scripted);
    } else {
        sys::present(handle);
        sys::wait(next);
        let t = now_ms();
        with(|w| {
            crate::memory::set_frame_step(t - w.last);
            w.last = t;
        });
    }
    let (size, scale) = input(|i| (i.size.take(), i.scale));
    let (clicked, right, wheel) = input(|i| {
        i.areas = std::mem::take(&mut i.next_areas);
        (std::mem::take(&mut i.clicked), std::mem::take(&mut i.right), std::mem::take(&mut i.wheel))
    });
    with(|w| (w.clicked, w.right, w.wheel) = (clicked, right, wheel));
    if let Some(d) = DRAW.lock().unwrap().as_mut() {
        match size {
            Some((w, h)) if (w, h) != (d.w, d.h) => d.resize(w, h, scale),
            _ => d.start_frame(),
        }
    }
    if input(|i| i.closed) && STAY.load(Relaxed) {
        input(|i| i.closed = false);
        LEAVE.store(true, Relaxed);
    }
    if input(|i| i.closed) {
        window_close();
        return 0;
    }
    1
}
fn scripted(w: &mut Window) {
    let q = w.script.as_mut().unwrap();
    crate::memory::set_frame_step(16.0);
    crate::pass_time(16.0);
    loop {
        let Some(k) = q.pop_front() else {
            crate::flush();
            println!("script ended");
            std::process::exit(0);
        };
        if k == "look" {
            crate::flush();
            print!("{}", DRAW.lock().unwrap().as_ref().map_or(String::new(), |d| d.look(80)));
            continue;
        }
        if let Some(n) = k.strip_prefix("sleep:") {
            std::thread::sleep(std::time::Duration::from_millis(n.parse().unwrap_or(0)));
            return;
        }
        if let Some(f) = k.strip_prefix("save:") {
            if !DRAW.lock().unwrap().as_ref().is_some_and(|d| d.save(f)) {
                crate::flush();
                println!("cannot save {f}");
            }
            continue;
        }
        if let Some(n) = k.strip_prefix("wait") {
            let n: usize = n.parse().unwrap_or(1);
            if n > 1 {
                q.push_front(format!("wait{}", n - 1));
            }
        } else if let Some((x, y)) = k.strip_prefix('@').and_then(|k| k.split_once(',')) {
            input(|i| {
                i.mouse = (x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
                i.clicked = true;
            });
        } else if let Some((how, x, y)) = k.split_once(':').and_then(|(h, p)| p.split_once(',').map(|(x, y)| (h, x, y))) {
            // `press:x,y`, `move:x,y`, `up:x,y` and `right:x,y`
            input(|i| {
                i.mouse = (x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
                match how {
                    "press" => (i.down, i.clicked) = (true, true),
                    "up" => i.down = false,
                    "right" => i.right = true,
                    _ => {}
                }
            });
        } else if let Some(n) = k.strip_prefix("wheel:") {
            input(|i| i.wheel += n.parse().unwrap_or(0.0));
        } else if k == "close" {
            input(|i| i.closed = true);
        } else if let Some(n) = k.strip_prefix("hold:") {
            input(|i| i.held.insert(n.replace("space", " ")));
        } else if let Some(n) = k.strip_prefix("release:") {
            input(|i| i.held.remove(&n.replace("space", " ")));
        } else {
            input(|i| i.keys.push_back(if k == "space" { " ".into() } else { k }));
        }
        return;
    }
}
pub extern "C" fn window_close() {
    let w = WINDOW.lock().unwrap().take();
    if let Some(w) = w.filter(|w| w.handle != 0) {
        sys::close(w.handle);
    }
    input(|i| i.closed = true);
}
pub extern "C" fn window_title(t: P) {
    let h = with(|w| w.handle);
    if h != 0 {
        sys::title(h, s(t));
    }
}
/// Size in units, which are bigger than pixels on a dense display.
fn size() -> (f64, f64) {
    with(|_| {});
    let k = input(|i| i.scale);
    DRAW.lock().unwrap().as_ref().map_or((0.0, 0.0), |d| (d.w as f64 / k, d.h as f64 / k))
}
pub extern "C" fn window_width() -> f64 {
    size().0
}
pub extern "C" fn window_height() -> f64 {
    size().1
}
/// The next key of this frame as text, without making an object.
pub(crate) fn next_key() -> String {
    input(|i| i.keys.pop_front()).unwrap_or_default()
}
/// Where the mouse is, whether its button is down and whether it was pressed in this frame.
pub(crate) fn mouse() -> ((f64, f64), bool, bool) {
    let (at, down) = input(|i| (i.mouse, i.down));
    (at, down, with(|w| w.clicked))
}
pub extern "C" fn window_key() -> P {
    mk_str(&next_key())
}
pub extern "C" fn window_held(k: P) -> i64 {
    input(|i| i.held.contains(s(k))) as i64
}
pub extern "C" fn window_mouse_x() -> f64 {
    input(|i| i.mouse.0)
}
pub extern "C" fn window_mouse_y() -> f64 {
    input(|i| i.mouse.1)
}
pub extern "C" fn window_clicked() -> i64 {
    with(|w| w.clicked) as i64
}
pub extern "C" fn window_pressed() -> i64 {
    input(|i| i.down) as i64
}
pub extern "C" fn window_wheel() -> f64 {
    with(|w| w.wheel)
}
pub extern "C" fn window_focused() -> i64 {
    input(|i| i.focus) as i64
}
pub(crate) fn clipboard_paste() -> String {
    sys::paste()
}
pub(crate) fn clipboard_copy(t: &str) -> bool {
    sys::copy(t)
}
pub extern "C" fn clipboard_get() -> P {
    mk_str(&clipboard_paste())
}
pub extern "C" fn clipboard_set(t: P) -> i64 {
    clipboard_copy(s(t)) as i64
}

/// For programs without a console: an error in a small window.
pub fn alert(t: &str) {
    sys::alert(t);
}

#[cfg(windows)]
mod sys {
    use super::*;
    use std::ffi::c_void;
    type H = *mut c_void;
    #[repr(C)]
    #[derive(Default)]
    struct Msg {
        h: usize,
        m: u32,
        w: usize,
        l: isize,
        t: u32,
        x: i32,
        y: i32,
        p: u32,
    }
    #[repr(C)]
    struct Class {
        size: u32,
        style: u32,
        proc_: extern "system" fn(H, u32, usize, isize) -> isize,
        extra: [i32; 2],
        inst: H,
        icon: H,
        cursor: H,
        back: H,
        menu: *const u16,
        name: *const u16,
        small: H,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Bitmap {
        size: u32,
        w: i32,
        h: i32,
        planes: u16,
        bits: u16,
        rest: [u32; 6],
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetProcessDpiAwarenessContext(c: isize) -> i32;
        fn GetDpiForSystem() -> u32;
        fn GetDpiForWindow(h: H) -> u32;
        fn AdjustWindowRectExForDpi(r: *mut [i32; 4], s: u32, m: i32, e: u32, d: u32) -> i32;
        fn RegisterClassExW(c: *const Class) -> u16;
        fn CreateWindowExW(e: u32, c: *const u16, t: *const u16, s: u32, x: i32, y: i32, w: i32, h: i32, p: H, m: H, i: H, l: H) -> H;
        fn DestroyWindow(h: H) -> i32;
        fn ShowWindow(h: H, c: i32) -> i32;
        fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32;
        fn PostQuitMessage(c: i32);
        fn GetMessageW(m: *mut Msg, h: H, a: u32, b: u32) -> i32;
        fn IsZoomed(h: H) -> i32;
        fn GetSystemMetricsForDpi(n: i32, d: u32) -> i32;
        fn ScreenToClient(h: H, p: *mut [i32; 2]) -> i32;
        fn SetCursor(c: H) -> H;
        fn TrackMouseEvent(t: *mut Track) -> i32;
        fn SetWindowTextW(h: H, t: *const u16) -> i32;
        fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
        fn TranslateMessage(m: *const Msg) -> i32;
        fn DispatchMessageW(m: *const Msg) -> isize;
        fn LoadImageW(i: H, n: usize, kind: u32, w: i32, h: i32, how: u32) -> H;
        fn LoadCursorW(i: H, n: usize) -> H;
        fn GetClientRect(h: H, r: *mut [i32; 4]) -> i32;
        fn GetDC(h: H) -> H;
        fn ReleaseDC(h: H, d: H) -> i32;
        fn ValidateRect(h: H, r: H) -> i32;
        fn GetKeyState(k: i32) -> i16;
        fn SetCapture(h: H) -> H;
        fn ReleaseCapture() -> i32;
        fn SetWindowPos(h: H, a: H, x: i32, y: i32, w: i32, hh: i32, f: u32) -> i32;
        fn MessageBoxW(h: H, t: *const u16, c: *const u16, f: u32) -> i32;
        fn OpenClipboard(h: H) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(f: u32) -> H;
        fn SetClipboardData(f: u32, d: H) -> H;
    }
    #[repr(C)]
    struct Track {
        size: u32,
        flags: u32,
        h: H,
        time: u32,
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(h: H, a: u32, v: *const u32, n: u32) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn SetDIBitsToDevice(d: H, x: i32, y: i32, w: u32, h: u32, sx: i32, sy: i32, a: u32, n: u32, b: *const u32, i: *const Bitmap, u: u32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(n: *const u16) -> H;
        fn GetStdHandle(n: u32) -> H;
        fn GlobalAlloc(f: u32, n: usize) -> H;
        fn GlobalLock(h: H) -> H;
        fn GlobalUnlock(h: H) -> i32;
        fn GlobalSize(h: H) -> usize;
    }
    pub fn alert(t: &str) {
        unsafe {
            if std::env::var_os("KIN_WINDOW").is_none() && GetStdHandle(-12i32 as u32).is_null() {
                MessageBoxW(std::ptr::null_mut(), wide(t).as_ptr(), wide("Kinetica").as_ptr(), 0x10);
            }
        }
    }
    fn wide(t: &str) -> Vec<u16> {
        t.encode_utf16().filter(|c| *c != 0).chain([0]).collect()
    }

    static BARE: AtomicBool = AtomicBool::new(false);
    const CLOSE: u32 = 0x8001;

    /// The window lives on a thread of its own, so the program goes on while
    /// the user moves it or changes its size.
    pub fn open(title: String, w: f64, h: f64, bare: bool) -> Option<(usize, usize, usize)> {
        BARE.store(bare, Relaxed);
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = create(&title, w, h, bare);
            let ok = r.is_some();
            let _ = tell.send(r);
            let mut m = Msg::default();
            while ok && unsafe { GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) } > 0 {
                unsafe {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
        });
        told.recv().ok()?
    }
    fn create(title: &str, w: f64, h: f64, bare: bool) -> Option<(usize, usize, usize)> {
        unsafe {
            SetProcessDpiAwarenessContext(-4);
            let dpi = GetDpiForSystem().max(96);
            let k = dpi as f64 / 96.0;
            input(|i| i.scale = k);
            let name = wide("Kinetica");
            let inst = GetModuleHandleW(std::ptr::null());
            let nil = std::ptr::null_mut();
            // The picture that was drawn for just this size; a scaled one is not sharp.
            let icon = |what| {
                let n = GetSystemMetricsForDpi(what, dpi);
                LoadImageW(inst, 1, 1, n, n, 0)
            };
            let c = Class {
                size: size_of::<Class>() as u32,
                style: 0,
                proc_: event,
                extra: [0; 2],
                inst,
                // Every program made with Kinetica has its icon.
                icon: icon(11),
                cursor: nil,
                back: nil,
                menu: std::ptr::null(),
                name: name.as_ptr(),
                small: icon(49),
            };
            RegisterClassExW(&c);
            const STYLE: u32 = 0x00cf_0000;
            let mut r = [0, 0, (w * k) as i32, (h * k) as i32];
            AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
            if bare {
                r[1] = 0;
            }
            let use_default = i32::MIN;
            let h = CreateWindowExW(0, name.as_ptr(), wide(title).as_ptr(), STYLE, use_default, use_default, r[2] - r[0], r[3] - r[1], nil, nil, inst, nil);
            if h.is_null() {
                return None;
            }
            // A dark frame around a bar that the program draws.
            DwmSetWindowAttribute(h, 20, &(bare as u32), 4);
            SetWindowPos(h, nil, 0, 0, 0, 0, 0x37);
            // As the program that started us asked, for example minimized.
            ShowWindow(h, 10);
            let mut r = [0; 4];
            GetClientRect(h, &mut r);
            Some((h as usize, r[2].max(1) as usize, r[3].max(1) as usize))
        }
    }
    pub fn close(h: usize) {
        unsafe { PostMessageW(h as H, CLOSE, 0, 0) };
    }
    pub fn show(h: usize, how: i32) {
        if h != 0 {
            unsafe { ShowWindow(h as H, how) };
        }
    }
    /// The bar of the system in the color of the page.
    pub fn frame(h: usize, page: u32, text: u32) {
        let turn = |c: u32| (c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff;
        let dark = (page >> 8 & 0xff) < 128;
        unsafe {
            DwmSetWindowAttribute(h as H, 20, &(dark as u32), 4);
            DwmSetWindowAttribute(h as H, 35, &turn(page), 4);
            DwmSetWindowAttribute(h as H, 36, &turn(text), 4);
        }
    }
    pub fn title(h: usize, t: &str) {
        unsafe { SetWindowTextW(h as H, wide(t).as_ptr()) };
    }
    pub fn present(h: usize) {
        let g = DRAW.lock().unwrap();
        if let Some(d) = g.as_ref() {
            paint(h as H, d);
        }
    }
    fn paint(h: H, d: &Draw) {
        let b = Bitmap { size: 40, w: d.w as i32, h: -(d.h as i32), planes: 1, bits: 32, ..Default::default() };
        unsafe {
            let dc = GetDC(h);
            SetDIBitsToDevice(dc, 0, 0, d.w as u32, d.h as u32, 0, 0, 0, d.h as u32, d.px.as_ptr(), &b, 0);
            ReleaseDC(h, dc);
        }
    }
    /// Waits until the next frame is due.
    pub fn wait(next: f64) {
        let left = next - now_ms();
        if left > 0.0 {
            std::thread::sleep(std::time::Duration::from_secs_f64(left / 1000.0));
        }
    }
    /// Name of a key that writes nothing by itself.
    fn special(k: usize) -> Option<&'static str> {
        Some(match k {
            0x08 => "backspace", 0x09 => "tab", 0x0d => "enter", 0x1b => "esc",
            0x21 => "pageup", 0x22 => "pagedown", 0x23 => "end", 0x24 => "home",
            0x25 => "left", 0x26 => "up", 0x27 => "right", 0x28 => "down",
            0x2d => "insert", 0x2e => "delete",
            0x70..=0x7b => ["f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12"][k - 0x70],
            _ => return None,
        })
    }
    fn held(k: usize) -> Option<String> {
        special(k).map(String::from).or_else(|| match k {
            0x20 => Some(" ".into()),
            0x10 => Some("shift".into()),
            0x11 => Some("ctrl".into()),
            0x12 => Some("alt".into()),
            0x30..=0x39 | 0x41..=0x5a => Some((k as u8 as char).to_lowercase().to_string()),
            _ => None,
        })
    }
    extern "system" fn event(h: H, m: u32, w: usize, l: isize) -> isize {
        let xy = || ((l & 0xffff) as i16 as f64, (l >> 16 & 0xffff) as i16 as f64);
        let down = |k: i32| unsafe { GetKeyState(k) } < 0;
        match m {
            0x0010 => input(|i| i.closed = true),
            CLOSE => unsafe {
                DestroyWindow(h);
            },
            0x0002 => unsafe { PostQuitMessage(0) },
            // The whole top of a bare window belongs to the program.
            0x0083 if w != 0 && BARE.load(Relaxed) => unsafe {
                let r = &mut *(l as *mut [i32; 4]);
                let top = r[1];
                DefWindowProcW(h, m, w, l);
                let d = GetDpiForWindow(h);
                r[1] = if IsZoomed(h) != 0 { top + GetSystemMetricsForDpi(33, d) + GetSystemMetricsForDpi(92, d) } else { top };
            },
            0x0084 if BARE.load(Relaxed) => unsafe {
                let r = DefWindowProcW(h, m, w, l);
                if r != 1 {
                    return r;
                }
                let mut p = [(l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32];
                ScreenToClient(h, &mut p);
                let big = IsZoomed(h) != 0;
                return input(|i| {
                    let (x, y) = (p[0] as f64 / i.scale, p[1] as f64 / i.scale);
                    if y < 5.0 && !big {
                        12
                    } else if i.areas.iter().any(|a| x >= a[0] && x < a[2] && y >= a[1] && y < a[3]) {
                        2
                    } else {
                        1
                    }
                });
            },
            0x0024 if BARE.load(Relaxed) => {
                let k = input(|i| i.scale);
                unsafe { (*(l as *mut [[i32; 2]; 5]))[3] = [(360.0 * k) as i32, (200.0 * k) as i32] };
            }
            0x0020 if l & 0xffff == 1 => {
                let n = input(|i| i.pointer);
                unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), n)) };
                return 1;
            }
            0x0020 => return unsafe { DefWindowProcW(h, m, w, l) },
            // The mouse went away, also to a part that moves the window.
            0x02a3 => input(|i| {
                if !i.down {
                    i.mouse = (-1.0, -1.0);
                }
            }),
            0x0005 => {
                let (a, b) = ((l & 0xffff) as usize, (l >> 16 & 0xffff) as usize);
                if a > 0 && b > 0 {
                    input(|i| (i.size, i.big) = (Some((a, b)), w == 2));
                }
            }
            0x000f => {
                if let Ok(g) = DRAW.try_lock()
                    && let Some(d) = g.as_ref()
                {
                    paint(h, d);
                }
                unsafe { ValidateRect(h, std::ptr::null_mut()) };
            }
            0x0014 => return 1,
            0x02e0 => {
                let r = unsafe { &*(l as *const [i32; 4]) };
                input(|i| i.scale = unsafe { GetDpiForWindow(h) }.max(96) as f64 / 96.0);
                unsafe { SetWindowPos(h, std::ptr::null_mut(), r[0], r[1], r[2] - r[0], r[3] - r[1], 0x14) };
            }
            0x0007 => input(|i| i.focus = true),
            0x0008 => input(|i| {
                i.focus = false;
                i.held.clear();
                i.down = false;
            }),
            0x0100 | 0x0104 => {
                let (ctrl, alt, shift) = (down(0x11), down(0x12), down(0x10));
                if let Some(n) = held(w) {
                    input(|i| i.held.insert(n));
                }
                let mut name = String::new();
                if ctrl {
                    name += "ctrl+";
                }
                if alt {
                    name += "alt+";
                }
                if shift {
                    name += "shift+";
                }
                if let Some(n) = special(w) {
                    input(|i| i.keys.push_back(name + n));
                } else if ctrl != alt && matches!(w, 0xbb | 0x6b) {
                    input(|i| i.keys.push_back(name + "="));
                } else if ctrl != alt && matches!(w, 0xbd | 0x6d) {
                    input(|i| i.keys.push_back(name + "-"));
                } else if ctrl != alt && (0x30..=0x5a).contains(&w) {
                    // With both, the keys write letters such as `ą`.
                    input(|i| i.keys.push_back(name + &(w as u8 as char).to_lowercase().to_string()));
                }
                if m == 0x0104 {
                    return unsafe { DefWindowProcW(h, m, w, l) };
                }
            }
            0x0101 | 0x0105 => {
                if let Some(n) = held(w) {
                    input(|i| i.held.remove(&n));
                }
                if m == 0x0105 {
                    return unsafe { DefWindowProcW(h, m, w, l) };
                }
            }
            0x0102 => {
                let c = w as u16;
                input(|i| {
                    if (0xd800..0xdc00).contains(&c) {
                        i.high = c;
                        return;
                    }
                    let t = if (0xdc00..0xe000).contains(&c) { String::from_utf16_lossy(&[i.high, c]) } else { String::from_utf16_lossy(&[c]) };
                    if c >= 32 && c != 127 {
                        i.keys.push_back(t);
                    }
                });
            }
            0x0200 => {
                input(|i| {
                    let p = xy();
                    i.mouse = (p.0 / i.scale, p.1 / i.scale);
                });
                unsafe { TrackMouseEvent(&mut Track { size: size_of::<Track>() as u32, flags: 2, h, time: 0 }) };
            }
            0x0204 => input(|i| {
                let p = xy();
                i.mouse = (p.0 / i.scale, p.1 / i.scale);
                i.right = true;
            }),
            0x0201 => {
                input(|i| {
                    let p = xy();
                    i.mouse = (p.0 / i.scale, p.1 / i.scale);
                    (i.down, i.clicked) = (true, true);
                });
                unsafe { SetCapture(h) };
            }
            0x0202 => {
                input(|i| i.down = false);
                unsafe { ReleaseCapture() };
            }
            0x020a => input(|i| i.wheel += (w >> 16) as u16 as i16 as f64 / 120.0),
            _ => return unsafe { DefWindowProcW(h, m, w, l) },
        }
        0
    }

    const TEXT: u32 = 13;
    /// Another program may use the clipboard right now, so try a few times.
    fn clipboard<T>(f: impl FnOnce() -> T) -> Option<T> {
        for _ in 0..20 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                let r = f();
                unsafe { CloseClipboard() };
                return Some(r);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        None
    }
    pub fn paste() -> String {
        clipboard(|| unsafe {
            let h = GetClipboardData(TEXT);
            let p = if h.is_null() { std::ptr::null_mut() } else { GlobalLock(h) as *const u16 as *mut u16 };
            if p.is_null() {
                return String::new();
            }
            let v = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
            let t = String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(v.len())]).replace("\r\n", "\n");
            GlobalUnlock(h);
            t
        })
        .unwrap_or_default()
    }
    pub fn copy(t: &str) -> bool {
        let v = wide(&t.replace("\r\n", "\n").replace('\n', "\r\n"));
        clipboard(|| unsafe {
            EmptyClipboard();
            let h = GlobalAlloc(2, v.len() * 2);
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len());
            GlobalUnlock(h);
            !SetClipboardData(TEXT, h).is_null()
        })
        .unwrap_or(false)
    }
}
#[cfg(not(windows))]
mod sys {
    pub fn show(_: usize, _: i32) {}
    pub fn open(_: String, _: f64, _: f64, _: bool) -> Option<(usize, usize, usize)> {
        None
    }
    pub fn alert(_: &str) {}
    pub fn close(_: usize) {}
    pub fn title(_: usize, _: &str) {}
    pub fn present(_: usize) {}
    pub fn wait(_: f64) {}
    pub fn paste() -> String {
        String::new()
    }
    pub fn copy(_: &str) -> bool {
        false
    }
}
