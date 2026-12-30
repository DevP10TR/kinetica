//! What the library in Kinetica (folder `library`) still needs from here.

use crate::*;

unsafe extern "system" {
    fn GetProcessHeap() -> usize;
    fn HeapAlloc(heap: usize, how: u32, size: usize) -> *mut u8;
    fn HeapFree(heap: usize, how: u32, p: *mut u8) -> i32;
}

/// Memory of `size` bytes; what is in it is not known.
pub extern "C" fn mem_make(size: i64) -> i64 {
    let p = unsafe { HeapAlloc(GetProcessHeap(), 0, size as usize) };
    if p.is_null() || size < 0 {
        fail("R07", 0, "out of memory");
    }
    p as i64
}
pub extern "C" fn mem_free(p: i64) {
    if p != 0 {
        unsafe { HeapFree(GetProcessHeap(), 0, p as *mut u8) };
    }
}
/// An object from `new_struct`, whose count is not a part of `words`.
pub extern "C" fn mem_free_object(p: P, words: i64) {
    unsafe { free_obj(p, 1 + words as usize) }
}
/// About the type of a map, by its number: its keys are 1 text, 2 flags; its values are 4 counted,
/// 8 flags, 16 in a box when they are optional.
pub extern "C" fn mem_map_kinds(t: i64) -> i64 {
    let Desc::Map(k, v) = desc(t) else { return 0 };
    let flag = |t: usize| matches!(desc(t as i64), Desc::Bool) as i64;
    is_heap(*k) as i64 | flag(*k) << 1 | (is_heap(*v) as i64) << 2 | flag(*v) << 3 | (boxed(*v) as i64) << 4 | (*k as i64) << 8 | (*v as i64) << 32
}
pub extern "C" fn mem_no_key(k: i64, t: i64, pos: i64) {
    let mut s = String::new();
    fmt(k, map::parts(t).0 as i64, true, &mut s);
    fail("R08", pos, &format!("the map has no key {s}"))
}

/// Variables of the library, all 0 at the start: one place for all threads, and one for each.
/// `library/base.kin` says what stands where.
pub extern "C" fn mem_shared() -> i64 {
    static ALL: [std::sync::atomic::AtomicI64; 512] = [const { std::sync::atomic::AtomicI64::new(0) }; 512];
    ALL.as_ptr() as i64
}
/// One of them, as `library/grid.kin` and `library/icons.kin` name them.
pub fn shared_word(at: i64) -> i64 {
    unsafe { &*((mem_shared() + at) as *const std::sync::atomic::AtomicI64) }.load(Relaxed)
}
pub fn set_shared_word(at: i64, v: i64) {
    unsafe { &*((mem_shared() + at) as *const std::sync::atomic::AtomicI64) }.store(v, Relaxed)
}
pub extern "C" fn mem_thread() -> i64 {
    thread_local!(static ALL: std::cell::UnsafeCell<[i64; 128]> = const { std::cell::UnsafeCell::new([0; 128]) });
    ALL.with(|a| a.get() as i64)
}
/// Where the description of a type stands: its kind in one byte, then what the kind needs.
pub extern "C" fn mem_kind(t: i64) -> i64 {
    let which = (t / OWN).clamp(0, 2);
    unsafe { (&*PLACES[which as usize].load(Relaxed))[(t - which * OWN) as usize] as i64 }
}
pub extern "C" fn mem_fail(code: P, pos: i64, t: P) {
    let (code, t) = unsafe { (st(code).to_string(), st(t).to_string()) };
    fail(&code, pos, &t)
}
pub extern "C" fn mem_flush() {
    flush()
}
/// Gives a text to a function of the library and takes the one that it gives back.
pub fn by_library(t: &str, f: impl FnOnce(P) -> P) -> String {
    let p = mk_str(t);
    let r = f(p);
    let s = unsafe { st(r) }.to_string();
    unsafe {
        release_str(p);
        release_str(r);
    }
    s
}

pub extern "C" fn mem_tell(t: P) {
    eprintln!("{}", unsafe { st(t) });
}
/// A thread of the library is about to run code of the program.
pub extern "C" fn mem_prepare() {
    prepare_thread()
}
pub extern "C" fn mem_stopping() -> i64 {
    stopping() as i64
}
/// See `threads::forever`.
pub extern "C" fn mem_forever(f: P) -> P {
    unsafe { threads::forever(f) }
}
/// Whether this thread draws a page for a visitor of a website; `T_ME` in `library/page.kin`.
pub fn on_page() -> bool {
    unsafe { *((mem_thread() + 24) as *const i64) != 0 }
}
/// The error of a page concerns only its visitor.
pub fn page_broke(t: &str) -> bool {
    if !on_page() {
        return false;
    }
    let p = mk_str(t);
    lib!(page_broke(p => P) -> i64) != 0
}
/// Whether anybody asked for a page since the last call.
pub fn visited() -> bool {
    lib!(page_visited() -> i64) != 0
}
/// The picture of `draw` for a page, as svg.
pub extern "C" fn mem_drawing(w: f64) -> P {
    let s = draw::with(|d| {
        let (dw, dh) = d.size();
        let w = if w > 0.0 { w } else { dw };
        d.svg(&format!(" class=\"i dw\" width=\"{w}\" height=\"{}\" aria-hidden=\"true\"", w * dh / dw.max(1e-9)))
    });
    mk_str(&s.unwrap_or_default())
}
/// Milliseconds of the last frame, on the screen or in a window.
pub fn frame_step() -> f64 {
    match f64::from_bits(shared_word(344) as u64) {
        0.0 => 16.0,
        t => t,
    }
}
pub fn set_frame_step(ms: f64) {
    set_shared_word(344, ms.to_bits() as i64);
}
