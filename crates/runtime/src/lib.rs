//! What stands between the machine code and Windows. Everything that programs do while they run is
//! written in Kinetica (folder `library`); here is what starts it, and what a program is given.
//!
//! Every value is one 64-bit slot; `library/objects.kin` says how objects look.

#![allow(clippy::missing_safety_doc)]

#[macro_use]
pub mod loader;
pub mod dll;
pub mod host;
mod memory;

use dll::*;
use host::host;
use memory::*;
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;

pub type P = *mut i64;

type Hook = Box<dyn Fn(String) + Send>;
static HOOK: Mutex<Option<Hook>> = Mutex::new(None);
/// Stack of every thread that runs compiled code.
const STACK: usize = 64 << 20;

/// Types and constants of the compiler in Kinetica have numbers from here on: it
/// works next to a program that may be running.
pub const OWN: i64 = 1 << 20;

// Places of `library/crew.kin` and `library/objects.kin` that are written here.
const S_COUNTING: i64 = 784;
const S_RUN: i64 = 840;
const S_STOPPED: i64 = 848;

/// The description of the types stays: an abandoned thread of the shell may still use it.
fn stay(b: &[u8]) -> i64 {
    // So that whole words can be read behind its end.
    let mut v = b.to_vec();
    v.extend([0; 8]);
    v.leak().as_ptr() as i64
}
pub fn set_types(b: &[u8]) {
    lib!(forget_consts() -> ());
    lib!(types_read(stay(b) => i64, 0 => i64) -> ());
}
pub fn set_own_types(b: &[u8]) {
    lib!(types_read(stay(b) => i64, 1 => i64) -> ());
}

/// The source files, separated by tabs, in the order of their numbers.
pub fn set_file(name: &str) {
    given(name, |p| lib!(set_files(p => P) -> ()));
}
pub fn set_args(a: Vec<String>) {
    given(&a.iter().map(|s| format!("{s}\0")).collect::<String>(), |p| lib!(set_args(p => P) -> ()));
}
/// Makes runtime errors call `h` and stop the thread instead of the process.
pub fn set_hook(h: Hook) {
    *HOOK.lock().unwrap() = Some(h);
}
/// `kin debug`: files with their text, and lines of the first one where the program stops.
pub fn watch(files: &[(&str, &str)], stops: &[&str]) {
    let f: String = files.iter().map(|f| format!("{}\0{}\0", f.0, f.1)).collect();
    given(&f, |f| given(&stops.join(" "), |s| lib!(debug_begin(f => P, s => P) -> ())));
}

/// ctrl+c while code of the shell runs. The shell goes on at once, the code ends at its next loop.
pub fn interrupt() {
    if let Some(h) = &*HOOK.lock().unwrap() {
        shared(S_STOPPED).store(shared(S_RUN).load(Relaxed), Relaxed);
        h("stopped".into());
    }
}
pub fn flush() {
    lib!(mem_flush() -> ());
}
/// Whether anybody asked for a page since the last call.
pub fn visited() -> bool {
    lib!(page_visited() -> i64) != 0
}

/// Whether this processor can run the faster version of a built program.
fn modern() -> i64 {
    (is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("bmi1")
        && is_x86_feature_detected!("bmi2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("lzcnt")
        && is_x86_feature_detected!("movbe")
        && is_x86_feature_detected!("f16c")) as i64
}

/// Runs compiled code on this thread.
fn start(f: usize) {
    lib!(mem_prepare() -> ());
    let f: extern "C" fn(i64) = unsafe { std::mem::transmute(f) };
    f(modern());
    lib!(thread_ends() -> ());
    lib!(program_ends() -> ());
}

/// Runs compiled code on its own thread, so that its stack size is known.
pub fn run_entry(f: usize) {
    let counting = std::env::var_os("KIN_LEAKS").is_some();
    if counting {
        shared(S_COUNTING).store(1, Relaxed);
    }
    shared(S_RUN).fetch_add(1, Relaxed);
    let _ = std::thread::Builder::new().stack_size(STACK).spawn(move || start(f)).unwrap().join();
    lib!(mem_restore() -> ());
    flush();
    if counting && HOOK.lock().unwrap().is_none() {
        eprintln!("live objects: {}", lib!(live_objects() -> i64));
    }
}

// ---- texts ----

pub fn mk_str(s: &str) -> P {
    let p = lib!(new_text(s.len() as i64 => i64) -> P);
    unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), p.add(2) as *mut u8, s.len()) };
    p
}
/// The bytes of a literal object: immortal count, length, text.
pub fn literal(s: &str) -> Vec<u8> {
    let mut v = i64::MIN.to_le_bytes().to_vec();
    v.extend((s.len() as i64).to_le_bytes());
    v.extend(s.as_bytes());
    v.resize(v.len().next_multiple_of(8), 0);
    v
}
pub unsafe fn st<'a>(p: P) -> &'a str {
    unsafe {
        let b = std::slice::from_raw_parts(p.add(2) as *const u8, *p.add(1) as usize);
        std::str::from_utf8_unchecked(b)
    }
}
/// Lends a text to a function of the library.
fn given<T>(t: &str, f: impl FnOnce(P) -> T) -> T {
    let p = mk_str(t);
    let r = f(p);
    lib!(drop_text(p => P) -> ());
    r
}
/// The same for one that gives a text.
pub fn by_library(t: &str, f: impl FnOnce(P) -> P) -> String {
    let r = given(t, f);
    let s = unsafe { st(r) }.to_string();
    lib!(drop_text(r => P) -> ());
    s
}

// ---- mathematics, from the library of C ----

extern "C" fn sin(x: f64) -> f64 {
    x.sin()
}
extern "C" fn cos(x: f64) -> f64 {
    x.cos()
}
extern "C" fn tan(x: f64) -> f64 {
    x.tan()
}
extern "C" fn atan2(y: f64, x: f64) -> f64 {
    y.atan2(x)
}
extern "C" fn exp(x: f64) -> f64 {
    x.exp()
}
extern "C" fn log(x: f64) -> f64 {
    x.ln()
}
extern "C" fn round(x: f64) -> f64 {
    x.round()
}
extern "C" fn ceil(x: f64) -> f64 {
    x.ceil()
}
extern "C" fn pow(a: f64, b: f64) -> f64 {
    a.powf(b)
}
extern "C" fn fmod(a: f64, b: f64) -> f64 {
    a % b
}

/// Name, signature, address.
pub type Symbol = (&'static str, &'static str, usize);

/// Every function that compiled code may call. Those of the library take the place of others.
pub fn symbols() -> &'static std::collections::HashMap<&'static str, Symbol> {
    static ALL: std::sync::OnceLock<std::collections::HashMap<&'static str, Symbol>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| own_symbols().into_iter().chain(loader::library().iter().copied()).map(|s| (s.0, s)).collect())
}

/// The functions that are written here.
/// `i` is an integer or pointer, `f` a float; the result follows `>`.
pub fn own_symbols() -> Vec<Symbol> {
    macro_rules! t { ($($n:ident $s:literal)*) => { vec![("mem_place", ">i", mem_shared() as usize), ("mem_slot", ">i", memory::slot()), $((stringify!($n), $s, $n as *const () as usize)),*] } }
    t! {
        mem_shared ">i" mem_thread ">i" mem_call "iiii>" mem_dll "iii>i" mem_dll_num "iii>f"
        mem_copy "iii>" mem_move "iii>" mem_fill "iii>" mem_compare "iii>i" mem_broke "ii>i" host "ii>i"
        sin "f>f" cos "f>f" tan "f>f" atan2 "ff>f" exp "f>f" log "f>f" round "f>f" ceil "f>f" pow "ff>f" fmod "ff>f"
    }
}

/// Functions that LLVM calls on its own.
pub fn plain_symbol(n: &str) -> Option<usize> {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn memcpy(a: *mut c_void, b: *const c_void, n: usize) -> *mut c_void;
        fn memmove(a: *mut c_void, b: *const c_void, n: usize) -> *mut c_void;
        fn memset(a: *mut c_void, b: i32, n: usize) -> *mut c_void;
        fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32;
        fn __chkstk();
    }
    Some(match n {
        "memcpy" => memcpy as *const () as usize,
        "memmove" => memmove as *const () as usize,
        "memset" => memset as *const () as usize,
        "memcmp" => memcmp as *const () as usize,
        // Before a function that needs more than a page of the stack.
        "__chkstk" => __chkstk as *const () as usize,
        "fmod" => fmod as *const () as usize,
        _ => return None,
    })
}
