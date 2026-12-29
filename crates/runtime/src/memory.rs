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
/// Remembers why a function gives `none` or `false`; `error()` tells it.
pub fn why(t: impl Into<String>) {
    let p = mk_str(&t.into());
    lib!(set_why(p => P) -> ());
    unsafe { release_str(p) };
}
pub fn why_io(name: &str, e: &std::io::Error) {
    use std::io::ErrorKind::*;
    let t = match e.kind() {
        NotFound => "there is no such file or folder".into(),
        PermissionDenied => "no permission, or another program uses it".into(),
        AlreadyExists => "it already exists".into(),
        _ => e.to_string(),
    };
    why(format!("{name}: {t}"));
}
pub fn may_change(p: P) -> bool {
    lib!(may_change(p => P) -> i64) != 0
}
