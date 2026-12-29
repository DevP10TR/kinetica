//! Runtime shared by `kin run`, the shell and built programs.
//!
//! Every value is one 64-bit slot. Heap objects start with a reference count;
//! a negative count marks a literal that is never freed. Values cannot form
//! cycles, because assignment copies (copy on write), so counting frees everything.
//!
//! str    { rc, len, bytes... }
//! list   { rc, len, cap, data, stride }   stride: 8, or 1 for bool
//! struct { rc, slot... }
//! map    { rc, len, table }
//! T?     null, or the object itself for str/list/struct/map, or a box { rc, slot }

#![allow(clippy::missing_safety_doc)]

#[macro_use]
pub mod loader;
pub mod app;
mod bg;
mod cli;
pub mod draw;
mod data;
pub mod debug;
mod dll;
pub mod http;
mod map;
pub mod pattern;
mod tui;
mod page;
pub use page::visited;
mod process;
pub mod scene;
mod screen;
mod image;
mod marks;
pub mod style;
pub mod sixel;
pub mod host;
mod memory;
mod more;
pub mod lines;
pub mod motion;
mod tasks;
mod threads;
mod web;
mod window;

use draw::{
    draw_canvas, draw_circle, draw_clear, draw_close, draw_curve, draw_fill, draw_icon, draw_line, draw_look, draw_path, draw_picture, draw_pop, draw_push, draw_rect, draw_round, draw_save, draw_scale, draw_shift,
    draw_font, draw_snap, draw_start, draw_stroke, draw_text, draw_text_height, draw_text_width, draw_to, draw_turn,
};
use app::*;
use bg::*;
use cli::*;
use data::*;
use dll::*;
use debug::{debug_enter, debug_leave, debug_line, debug_round, debug_var, debug_wait};
use http::*;
use map::*;
use memory::*;
use pattern::*;
use page::*;
use lines::*;
use process::*;
use scene::*;
use screen::*;
use host::host;
use more::*;
use tasks::{none_failed, task_done, task_join, task_start, task_wait};
use threads::*;
use web::*;
use window::*;
use std::alloc::{Layout, alloc, dealloc, realloc};
use std::io::{BufRead, IsTerminal, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering::Relaxed};

pub type P = *mut i64;

#[derive(Debug)]
pub enum Desc {
    I64,
    U64,
    F64,
    Bool,
    Str,
    List(usize),
    Opt(usize),
    Struct(String, Vec<(String, usize)>),
    Map(usize, usize),
    /// Cases with their fields; an object has a number for the case, then its fields.
    Enum(String, Vec<(String, Vec<(String, usize)>)>),
    /// Count, address of the code, type of what it has with it (`Env`), then those values.
    Fn,
    /// The values that a function has with it.
    Env(Vec<usize>),
    /// A function that runs in the background: count, address of its state.
    Task,
}

static TYPES: AtomicPtr<Vec<Desc>> = AtomicPtr::new(std::ptr::null_mut());
static FILE: Mutex<String> = Mutex::new(String::new());
static OUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static ARGS: Mutex<Vec<String>> = Mutex::new(Vec::new());
type Hook = Box<dyn Fn(String) + Send>;
static HOOK: Mutex<Option<Hook>> = Mutex::new(None);
static LIVE_OBJECTS: AtomicU64 = AtomicU64::new(0);
static COUNT_OBJECTS: AtomicBool = AtomicBool::new(false);
/// Stack of every thread that runs compiled code.
const STACK: usize = 64 << 20;

/// Types and constants of the compiler in Kinetica have numbers from here on: it
/// works next to a program that may be running.
pub const OWN: i64 = 1 << 20;
static OWN_TYPES: AtomicPtr<Vec<Desc>> = AtomicPtr::new(std::ptr::null_mut());

pub fn set_types(b: &[u8]) {
    forget_consts();
    TYPES.store(Box::into_raw(Box::new(read_types(b))), Relaxed);
}
pub fn set_own_types(b: &[u8]) {
    OWN_TYPES.store(Box::into_raw(Box::new(read_types(b))), Relaxed);
}
fn read_types(b: &[u8]) -> Vec<Desc> {
    let mut i = 0;
    let mut u = |b: &[u8]| {
        i += 4;
        u32::from_le_bytes(b[i - 4..i].try_into().unwrap()) as usize
    };
    let n = u(b);
    let mut at = 4;
    let num = |at: &mut usize| {
        *at += 4;
        u32::from_le_bytes(b[*at - 4..*at].try_into().unwrap()) as usize
    };
    let text = |at: &mut usize| {
        let n = num(at);
        *at += n;
        String::from_utf8_lossy(&b[*at - n..*at]).into_owned()
    };
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        at += 1;
        v.push(match b[at - 1] {
            0 => Desc::I64,
            1 => Desc::U64,
            2 => Desc::F64,
            3 => Desc::Bool,
            4 => Desc::Str,
            5 => Desc::List(num(&mut at)),
            6 => Desc::Opt(num(&mut at)),
            8 => Desc::Map(num(&mut at), num(&mut at)),
            9 => {
                let name = text(&mut at);
                let k = num(&mut at);
                let mut vs = vec![];
                for _ in 0..k {
                    let v = text(&mut at);
                    let n = num(&mut at);
                    vs.push((v, (0..n).map(|_| (text(&mut at), num(&mut at))).collect()));
                }
                Desc::Enum(name, vs)
            }
            10 => Desc::Fn,
            11 => {
                let k = num(&mut at);
                Desc::Env((0..k).map(|_| num(&mut at)).collect())
            }
            12 => Desc::Task,
            _ => {
                let name = text(&mut at);
                let k = num(&mut at);
                Desc::Struct(name, (0..k).map(|_| (text(&mut at), num(&mut at))).collect())
            }
        });
    }
    // The previous table may still be in use by an abandoned shell thread, so it stays.
    v
}

static LIBRARY_TYPES: AtomicPtr<Vec<Desc>> = AtomicPtr::new(std::ptr::null_mut());
/// The library has its own numbers too, from twice `OWN` on.
pub fn set_library_types(b: &[u8]) {
    LIBRARY_TYPES.store(Box::into_raw(Box::new(read_types(b))), Relaxed);
}

fn desc(t: i64) -> &'static Desc {
    let (all, i) = if t < OWN {
        (&TYPES, t)
    } else if t < 2 * OWN {
        (&OWN_TYPES, t - OWN)
    } else {
        (&LIBRARY_TYPES, t - 2 * OWN)
    };
    unsafe { &(&*all.load(Relaxed))[i as usize] }
}
fn is_heap(t: usize) -> bool {
    !matches!(desc(t as i64), Desc::I64 | Desc::U64 | Desc::F64 | Desc::Bool)
}
/// The case of an enum object: its fields, and the words that every object of the enum has.
unsafe fn case(p: P, vs: &[(String, Vec<(String, usize)>)]) -> (&(String, Vec<(String, usize)>), usize) {
    unsafe { (&vs[*p.add(1) as usize], 2 + vs.iter().map(|v| v.1.len()).max().unwrap_or(0)) }
}
/// The types of the values that a function has with it.
unsafe fn captured<'a>(p: P) -> &'a [usize] {
    match desc(unsafe { *p.add(2) }) {
        Desc::Env(v) => v,
        _ => &[],
    }
}
/// Whether `T?` needs a box around `T`.
fn boxed(inner: usize) -> bool {
    !matches!(desc(inner as i64), Desc::Str | Desc::List(_) | Desc::Struct(..) | Desc::Enum(..) | Desc::Map(..) | Desc::Fn | Desc::Task)
}

/// The source files, separated by tabs, in the order of their numbers.
pub fn set_file(name: &str) {
    *FILE.lock().unwrap() = name.into();
}
pub fn set_args(a: Vec<String>) {
    *ARGS.lock().unwrap() = a;
}
/// Makes runtime errors call `h` and stop the thread instead of the process.
pub fn set_hook(h: Hook) {
    *HOOK.lock().unwrap() = Some(h);
}

/// Every run in the shell has a number; ctrl+c stops all up to the present one.
static RUN: AtomicU64 = AtomicU64::new(0);
static STOPPED: AtomicU64 = AtomicU64::new(0);
thread_local!(static MY_RUN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });

/// ctrl+c while code of the shell runs. The shell goes on at once, the code ends at its next loop.
pub fn interrupt() {
    if let Some(h) = &*HOOK.lock().unwrap() {
        STOPPED.store(RUN.load(Relaxed), Relaxed);
        h("stopped".into());
    }
}
fn stopping() -> bool {
    // The compiler and the commands inside of kin.exe look at ctrl+c themselves.
    MY_RUN.get() <= STOPPED.load(Relaxed) && !host::here()
}
pub extern "C" fn check_stop() {
    if stopping() {
        loop {
            std::thread::park();
        }
    }
}

pub fn flush() {
    let mut o = OUT.lock().unwrap();
    let mut s = std::io::stdout().lock();
    // Only a terminal with pictures needs more than the bytes as they are.
    let _ = match std::str::from_utf8(&o) {
        Ok(t) if !SHAPES.lock().unwrap().is_empty() => {
            drop(s);
            let t = sixel::out(t);
            s = std::io::stdout().lock();
            s.write_all(t.as_bytes())
        }
        _ => s.write_all(&o),
    };
    let _ = s.flush();
    o.clear();
}

pub fn fail(code: &str, pos: i64, msg: &str) -> ! {
    screen::restore();
    flush();
    // The upper bits of the line number select the file.
    let line = pos >> 32;
    let files = FILE.lock().unwrap().clone();
    let file = files.split('\t').nth((line >> 20) as usize).unwrap_or("");
    let text = format!("{code} {file}:{}:{} {msg}{}", line & 0xf_ffff, pos & 0xffff_ffff, debug::way());
    if host::broke(&text) {
        // The compiler itself, not a program.
    } else if page::broke(&text) {
        // Only one visitor of a website is concerned.
    } else if let Some(h) = &*HOOK.lock().unwrap() {
        h(text);
    } else {
        eprintln!("{text}");
        window::alert(&text);
        std::process::exit(1);
    }
    loop {
        std::thread::park();
    }
}

/// Compiled code does not check the stack itself. The guard page does, and this
/// turns the exception into a normal error message.
#[cfg(windows)]
mod stack {
    #[repr(C)]
    pub struct Pointers {
        pub record: *const u32,
        context: *const u8,
    }
    unsafe extern "system" {
        fn AddVectoredExceptionHandler(first: u32, h: extern "system" fn(*const Pointers) -> i32) -> usize;
        fn SetThreadStackGuarantee(n: *mut u32) -> i32;
    }
    extern "system" fn handler(p: *const Pointers) -> i32 {
        const STACK_OVERFLOW: u32 = 0xC000_00FD;
        if unsafe { *(*p).record } == STACK_OVERFLOW {
            crate::fail("R05", 0, "recursion is too deep");
        }
        0
    }
    pub fn prepare() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| unsafe {
            AddVectoredExceptionHandler(1, handler);
        });
        // Keeps enough stack in reserve for the handler to run.
        unsafe { SetThreadStackGuarantee(&mut (256 << 10)) };
    }
}
#[cfg(unix)]
mod stack {
    extern "C" fn handler(sig: libc::c_int, info: *mut libc::siginfo_t, _: *mut libc::c_void) {
        unsafe {
            let at = (*info).si_addr() as usize;
            let low = LOW.with(|l| l.get());
            if at + (1 << 20) >= low && at < low + (1 << 16) {
                crate::fail("R05", 0, "recursion is too deep");
            }
            // Not ours: fall back to the default action.
            libc::signal(sig, libc::SIG_DFL);
        }
    }
    thread_local!(static LOW: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
    pub fn prepare() {
        unsafe {
            let here = 0u8;
            LOW.with(|l| l.set(&here as *const u8 as usize - crate::STACK));
            const SIZE: usize = 256 << 10;
            let alt = libc::stack_t { ss_sp: Box::leak(vec![0u8; SIZE].into_boxed_slice()).as_mut_ptr().cast(), ss_flags: 0, ss_size: SIZE };
            libc::sigaltstack(&alt, std::ptr::null_mut());
            let mut a: libc::sigaction = std::mem::zeroed();
            a.sa_sigaction = handler as *const () as usize;
            a.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
            libc::sigaction(libc::SIGSEGV, &a, std::ptr::null_mut());
            libc::sigaction(libc::SIGBUS, &a, std::ptr::null_mut());
        }
    }
}
fn prepare_thread() {
    MY_RUN.set(RUN.load(Relaxed));
    stack::prepare();
}

/// Whether this processor can run the faster version of a built program.
fn modern() -> i64 {
    #[cfg(target_arch = "x86_64")]
    return (is_x86_feature_detected!("avx2")
            && is_x86_feature_detected!("bmi1")
            && is_x86_feature_detected!("bmi2")
            && is_x86_feature_detected!("fma")
            && is_x86_feature_detected!("lzcnt")
            && is_x86_feature_detected!("movbe")
            && is_x86_feature_detected!("f16c")) as i64;
    #[cfg(not(target_arch = "x86_64"))]
    0
}

/// Runs compiled code on this thread.
fn start(f: usize) {
    prepare_thread();
    let f: extern "C" fn(i64) = unsafe { std::mem::transmute(f) };
    f(modern());
}

/// Runs compiled code on its own thread, so that its stack size is known.
pub fn run_entry(f: usize) {
    if std::env::var_os("KIN_LEAKS").is_some() {
        COUNT_OBJECTS.store(true, Relaxed);
    }
    RUN.fetch_add(1, Relaxed);
    let h = std::thread::Builder::new().stack_size(STACK).spawn(move || {
        start(f);
    });
    let _ = h.unwrap().join();
    screen::restore();
    flush();
    if COUNT_OBJECTS.load(Relaxed) && HOOK.lock().unwrap().is_none() {
        eprintln!("live objects: {}", LIVE_OBJECTS.load(Relaxed));
    }
}

// ---- objects ----

/// Small objects come from free lists. Every thread has its own, so no locking
/// is needed; an object may be freed on another thread than the one that made it.
const SMALL: usize = 32;
struct Pool {
    free: [P; SMALL + 1],
    at: P,
    left: usize,
}
thread_local! {
    static POOL: std::cell::UnsafeCell<Pool> =
        const { std::cell::UnsafeCell::new(Pool { free: [std::ptr::null_mut(); SMALL + 1], at: std::ptr::null_mut(), left: 0 }) };
}

unsafe fn raw_obj(words: usize) -> P {
    unsafe {
        if words > SMALL {
            return alloc(Layout::from_size_align_unchecked(words * 8, 8)) as P;
        }
        let pool = &mut *POOL.with(|p| p.get());
        let p = pool.free[words];
        if !p.is_null() {
            pool.free[words] = *p as P;
            return p;
        }
        if pool.left < words {
            const CHUNK: usize = 1 << 13;
            pool.at = alloc(Layout::from_size_align_unchecked(CHUNK * 8, 8)) as P;
            pool.left = if pool.at.is_null() { 0 } else { CHUNK };
            if pool.at.is_null() {
                return pool.at;
            }
        }
        let p = pool.at;
        pool.at = p.add(words);
        pool.left -= words;
        p
    }
}
#[inline]
unsafe fn new_obj(words: usize) -> P {
    if COUNT_OBJECTS.load(Relaxed) {
        LIVE_OBJECTS.fetch_add(1, Relaxed);
    }
    unsafe {
        let p = raw_obj(words);
        if p.is_null() {
            fail("R07", 0, "out of memory");
        }
        *p = 1;
        p
    }
}
/// Count of a freed object in test mode. Positive, so that any use of it shows up.
const FREED: i64 = 0x0DEA_D000_0000_0000;
unsafe fn free_obj(p: P, words: usize) {
    if COUNT_OBJECTS.load(Relaxed) {
        LIVE_OBJECTS.fetch_sub(1, Relaxed);
        // Test mode keeps freed objects around, marked, to catch later use.
        unsafe { std::slice::from_raw_parts_mut(p, words).fill(FREED) };
        return;
    }
    unsafe {
        if words > SMALL {
            return dealloc(p as *mut u8, Layout::from_size_align_unchecked(words * 8, 8));
        }
        let pool = &mut *POOL.with(|p| p.get());
        *p = pool.free[words] as i64;
        pool.free[words] = p;
    }
}
/// Size of a str object. Long ones are rounded up, so that appending rarely moves them.
fn str_words(len: usize) -> usize {
    let n = 2 + len.div_ceil(8);
    if n > SMALL { n.next_power_of_two() } else { n }
}
pub fn mk_str(s: &str) -> P {
    mk_bytes(&[s.as_bytes()])
}
fn mk_bytes(parts: &[&[u8]]) -> P {
    let n: usize = parts.iter().map(|p| p.len()).sum();
    unsafe {
        let p = new_obj(str_words(n));
        *p.add(1) = n as i64;
        let mut d = p.add(2) as *mut u8;
        for s in parts {
            std::ptr::copy_nonoverlapping(s.as_ptr(), d, s.len());
            d = d.add(s.len());
        }
        p
    }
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
fn mk_list(items: &[i64]) -> P {
    unsafe { mk_list_raw(items.as_ptr() as *const u8, items.len(), 8) }
}
unsafe fn mk_list_raw(from: *const u8, n: usize, stride: usize) -> P {
    unsafe {
        let p = new_list(n as i64, stride as i64);
        if n > 0 {
            std::ptr::copy_nonoverlapping(from, *p.add(3) as *mut u8, n * stride);
        }
        *p.add(1) = n as i64;
        p
    }
}
/// Address of element `i`.
unsafe fn elem(p: P, i: usize) -> *mut u8 {
    unsafe { (*p.add(3) as *mut u8).add(i * *p.add(4) as usize) }
}
unsafe fn read(p: P, i: usize) -> i64 {
    unsafe { if *p.add(4) == 1 { *elem(p, i) as i64 } else { *(elem(p, i) as P) } }
}
unsafe fn write(p: P, i: usize, v: i64) {
    unsafe { if *p.add(4) == 1 { *elem(p, i) = v as u8 } else { *(elem(p, i) as P) = v } }
}
/// The elements as slots. Not for lists of bool.
pub unsafe fn items<'a>(p: P) -> &'a [i64] {
    unsafe {
        if *p.add(1) == 0 { &[] } else { std::slice::from_raw_parts(*p.add(3) as P, *p.add(1) as usize) }
    }
}
fn str_list<'a>(it: impl Iterator<Item = &'a str>) -> P {
    mk_list(&it.map(|s| mk_str(s) as i64).collect::<Vec<_>>())
}
unsafe fn retain(v: i64) {
    let p = v as P;
    unsafe {
        if !p.is_null() && *p > 0 {
            *p += 1;
        }
    }
}

extern "C" fn release(p: P, t: i64) {
    // An explicit work list, so long chains cannot overflow the stack.
    let mut one = Some((p, t as usize));
    let mut todo: Vec<(P, usize)> = vec![];
    while let Some((p, t)) = one.take().or_else(|| todo.pop()) {
        unsafe {
            if p.is_null() || *p < 0 {
                continue;
            }
            if (*p - FREED).abs() < 1 << 40 {
                eprintln!("BUG: released a freed object");
                std::process::abort();
            }
            *p -= 1;
            if *p > 0 {
                continue;
            }
            match desc(t as i64) {
                Desc::Str => free_obj(p, str_words(*p.add(1) as usize)),
                Desc::List(e) => {
                    if is_heap(*e) {
                        todo.extend(items(p).iter().map(|v| (*v as P, *e)));
                    }
                    let cap = *p.add(2) as usize;
                    if cap > 0 {
                        dealloc(*p.add(3) as *mut u8, data_layout(cap, *p.add(4)));
                    }
                    free_obj(p, 5);
                }
                Desc::Struct(_, fs) => {
                    for (i, f) in fs.iter().enumerate() {
                        if is_heap(f.1) {
                            todo.push((*p.add(1 + i) as P, f.1));
                        }
                    }
                    free_obj(p, 1 + fs.len());
                }
                Desc::Enum(_, vs) => {
                    let (v, size) = case(p, vs);
                    for (i, f) in v.1.iter().enumerate().filter(|f| is_heap(f.1.1)) {
                        todo.push((*p.add(2 + i) as P, f.1));
                    }
                    free_obj(p, size);
                }
                Desc::Fn => {
                    let v = captured(p);
                    for (i, t) in v.iter().enumerate().filter(|x| is_heap(*x.1)) {
                        todo.push((*p.add(3 + i) as P, *t));
                    }
                    free_obj(p, 3 + v.len());
                }
                Desc::Task => tasks::forget(p),
                Desc::Map(..) => {
                    todo.extend(map::children(p, t as i64));
                    map::free_table(p);
                }
                Desc::Opt(e) if boxed(*e) => {
                    if is_heap(*e) {
                        todo.push((*p.add(1) as P, *e));
                    }
                    free_obj(p, 2);
                }
                Desc::Opt(e) => {
                    // Undo the decrement and free it as the inner type.
                    *p += 1;
                    todo.push((p, *e));
                }
                _ => {}
            }
        }
    }
}

/// Copy on write: gives up one reference to `p` and returns an unshared copy.
extern "C" fn unshare(p: P, t: i64) -> P {
    let new = unsafe { clone(p, t) };
    release(p, t);
    new
}
/// A new list, struct or map that shares its elements with `p`.
unsafe fn clone(p: P, t: i64) -> P {
    unsafe {
        match desc(t) {
            Desc::Map(..) => map::copy(p, t),
            Desc::List(e) => {
                if is_heap(*e) {
                    items(p).iter().for_each(|x| retain(*x));
                }
                mk_list_raw(*p.add(3) as *const u8, *p.add(1) as usize, *p.add(4) as usize)
            }
            Desc::Struct(_, fs) => {
                let n = new_obj(1 + fs.len());
                for (i, f) in fs.iter().enumerate() {
                    let v = *p.add(1 + i);
                    if is_heap(f.1) {
                        retain(v);
                    }
                    *n.add(1 + i) = v;
                }
                n
            }
            Desc::Enum(_, vs) => {
                let (v, size) = case(p, vs);
                let n = new_obj(size);
                for i in 1..size {
                    *n.add(i) = *p.add(i);
                }
                for (i, f) in v.1.iter().enumerate().filter(|f| is_heap(f.1.1)) {
                    let _ = f;
                    retain(*p.add(2 + i));
                }
                n
            }
            Desc::Fn => {
                let v = captured(p);
                let n = new_obj(3 + v.len());
                for i in 1..3 + v.len() {
                    *n.add(i) = *p.add(i);
                }
                for (i, _) in v.iter().enumerate().filter(|x| is_heap(*x.1)) {
                    retain(*p.add(3 + i));
                }
                n
            }
            Desc::Task => tasks::again(p),
            _ => unreachable!("only lists, structs and maps change in place"),
        }
    }
}

extern "C" fn new_struct(n: i64) -> P {
    unsafe { new_obj(1 + n as usize) }
}
fn data_layout(cap: usize, stride: i64) -> Layout {
    match cap.checked_mul(stride as usize).map(|n| Layout::from_size_align(n, 8)) {
        Some(Ok(l)) => l,
        _ => fail("R07", 0, "out of memory"),
    }
}
extern "C" fn new_list(n: i64, stride: i64) -> P {
    unsafe {
        let p = new_obj(5);
        *p.add(1) = 0;
        *p.add(2) = 0;
        *p.add(3) = 0;
        *p.add(4) = stride;
        if n > 0 {
            reserve(p, n as usize);
        }
        p
    }
}
unsafe fn reserve(p: P, cap: usize) {
    unsafe {
        let (old, stride) = (*p.add(2) as usize, *p.add(4));
        let l = data_layout(cap, stride);
        let d = if old == 0 { alloc(l) } else { realloc(*p.add(3) as *mut u8, data_layout(old, stride), l.size()) };
        if d.is_null() {
            fail("R07", 0, "out of memory");
        }
        *p.add(2) = cap as i64;
        *p.add(3) = d as i64;
    }
}
extern "C" fn list_grow(p: P) {
    unsafe { reserve(p, (*p.add(2) as usize * 2).max(4)) }
}
extern "C" fn list_fill(v: i64, n: i64, heap: i64, stride: i64, pos: i64) -> P {
    if n < 0 {
        fail("R03", pos, &format!("list length {n} is negative"));
    }
    let count = n as usize;
    unsafe {
        let p = new_obj(5);
        for (i, x) in [n, n, 0, stride].into_iter().enumerate() {
            *p.add(1 + i) = x;
        }
        if n > 0 {
            let l = data_layout(count, stride);
            // Zeroed memory comes straight from the system, without touching it.
            let d = if v == 0 { std::alloc::alloc_zeroed(l) } else { alloc(l) };
            if d.is_null() {
                fail("R07", pos, "out of memory");
            }
            *p.add(3) = d as i64;
            if v != 0 && stride == 1 {
                std::ptr::write_bytes(d, v as u8, count);
            } else if v != 0 {
                std::slice::from_raw_parts_mut(d as P, count).fill(v);
            }
        }
        if heap != 0 && v != 0 && *(v as P) > 0 {
            // One reference per element; the caller keeps its own.
            *(v as P) += n;
        }
        p
    }
}
fn index_fail(i: i64, len: i64, pos: i64) -> ! {
    fail("R03", pos, &format!("index {i} is outside a list of length {len}"))
}
extern "C" fn panic_index(i: i64, len: i64, pos: i64) {
    index_fail(i, len, pos)
}
extern "C" fn panic(code: i64, pos: i64) {
    match code {
        1 => fail("R01", pos, "integer overflow"),
        2 => fail("R02", pos, "division by zero"),
        4 => fail("R04", pos, "the number does not fit in the new type"),
        6 => fail("R12", pos, "a shift is 0 to 63 bits"),
        _ => fail("R05", pos, "recursion is too deep"),
    }
}
extern "C" fn list_insert(p: P, i: i64, v: i64, pos: i64) {
    unsafe {
        let n = *p.add(1);
        if i < 0 || i > n {
            index_fail(i, n, pos);
        }
        if n == *p.add(2) {
            list_grow(p);
        }
        let i = i as usize;
        std::ptr::copy(elem(p, i), elem(p, i + 1), (n as usize - i) * *p.add(4) as usize);
        write(p, i, v);
        *p.add(1) = n + 1;
    }
}
extern "C" fn list_remove(p: P, i: i64, pos: i64) -> i64 {
    unsafe {
        let n = *p.add(1);
        if i < 0 || i >= n {
            index_fail(i, n, pos);
        }
        let i = i as usize;
        let v = read(p, i);
        std::ptr::copy(elem(p, i + 1), elem(p, i), (n as usize - i - 1) * *p.add(4) as usize);
        *p.add(1) = n - 1;
        v
    }
}
extern "C" fn list_clear(p: P, t: i64) {
    unsafe {
        if is_heap(t as usize) {
            items(p).iter().for_each(|v| release(*v as P, t));
        }
        *p.add(1) = 0;
    }
}
unsafe fn items_mut<'a>(p: P) -> &'a mut [i64] {
    unsafe {
        if *p.add(1) == 0 { &mut [] } else { std::slice::from_raw_parts_mut(*p.add(3) as P, *p.add(1) as usize) }
    }
}
extern "C" fn list_reverse(p: P) {
    unsafe {
        if *p.add(4) == 1 {
            let n = *p.add(1) as usize;
            if n > 0 {
                std::slice::from_raw_parts_mut(elem(p, 0), n).reverse();
            }
        } else {
            items_mut(p).reverse();
        }
    }
}
extern "C" fn list_sort(p: P, elem: i64) {
    unsafe {
        let v = items_mut(p);
        match desc(elem) {
            Desc::U64 => v.sort_unstable_by_key(|x| *x as u64),
            Desc::F64 => v.sort_unstable_by(|a, b| f64::from_bits(*a as u64).total_cmp(&f64::from_bits(*b as u64))),
            Desc::Str => v.sort_by(|a, b| st(*a as P).cmp(st(*b as P))),
            _ => v.sort_unstable(),
        }
    }
}
fn order(a: i64, b: i64, t: i64) -> std::cmp::Ordering {
    match desc(t) {
        Desc::U64 => (a as u64).cmp(&(b as u64)),
        Desc::F64 => f64::from_bits(a as u64).total_cmp(&f64::from_bits(b as u64)),
        Desc::Str => unsafe { st(a as P).cmp(st(b as P)) },
        _ => a.cmp(&b),
    }
}
/// Puts `p` in the order of its keys; equal ones keep their places.
extern "C" fn list_sort_by(p: P, keys: P, t: i64) {
    unsafe {
        let n = *p.add(1) as usize;
        if n != *keys.add(1) as usize || n < 2 {
            return;
        }
        let mut at: Vec<(i64, usize)> = (0..n).map(|i| (read(keys, i), i)).collect();
        at.sort_by(|a, b| order(a.0, b.0, t));
        let v: Vec<i64> = at.iter().map(|x| read(p, x.1)).collect();
        for (i, x) in v.into_iter().enumerate() {
            if *p.add(4) == 1 {
                *(elem(p, i) as *mut u8) = x as u8;
            } else {
                *(elem(p, i) as P) = x;
            }
        }
    }
}
extern "C" fn list_sum(p: P, unsigned: i64, pos: i64) -> i64 {
    let v = unsafe { items(p) };
    let r = if unsigned != 0 {
        v.iter().try_fold(0u64, |a, b| a.checked_add(*b as u64)).map(|x| x as i64)
    } else {
        v.iter().try_fold(0i64, |a, b| a.checked_add(*b))
    };
    r.unwrap_or_else(|| fail("R01", pos, "integer overflow"))
}
extern "C" fn list_sum_f(p: P) -> f64 {
    unsafe { items(p).iter().map(|x| f64::from_bits(*x as u64)).fold(0.0, |a, b| a + b) }
}
/// The smallest or largest element, or none.
extern "C" fn list_top(p: P, t: i64, max: i64) -> P {
    let v = unsafe { items(p) };
    let best = if max != 0 { v.iter().max_by(|a, b| order(**a, **b, t)) } else { v.iter().min_by(|a, b| order(**a, **b, t)) };
    match best {
        None => std::ptr::null_mut(),
        Some(x) if boxed(t as usize) => some(*x),
        Some(x) => {
            unsafe { retain(*x) };
            *x as P
        }
    }
}
extern "C" fn list_contains(p: P, v: i64, t: i64) -> i64 {
    unsafe { (0..*p.add(1) as usize).any(|i| eq(read(p, i), v, t) != 0) as i64 }
}
extern "C" fn list_index(p: P, v: i64, t: i64) -> P {
    unsafe { (0..*p.add(1) as usize).find(|i| eq(read(p, *i), v, t) != 0).map_or(std::ptr::null_mut(), |i| some(i as i64)) }
}
extern "C" fn list_end(p: P, t: i64, last: i64) -> P {
    unsafe {
        let n = *p.add(1) as usize;
        if n == 0 {
            return std::ptr::null_mut();
        }
        let v = read(p, if last != 0 { n - 1 } else { 0 });
        if is_heap(t as usize) {
            retain(v);
        }
        if boxed(t as usize) { some(v) } else { v as P }
    }
}
/// The first of all equal elements.
extern "C" fn list_unique(p: P, t: i64) -> P {
    unsafe {
        let mut kept: Vec<i64> = vec![];
        let mut seen = std::collections::HashSet::new();
        for i in 0..*p.add(1) as usize {
            let v = read(p, i);
            // Text and whole numbers are found fast; the rest is compared one by one.
            let new = match desc(t) {
                Desc::Str => seen.insert(st(v as P).as_bytes().to_vec()),
                Desc::I64 | Desc::U64 | Desc::Bool => seen.insert(v.to_le_bytes().to_vec()),
                _ => !kept.iter().any(|k| eq(*k, v, t) != 0),
            };
            if new {
                kept.push(v);
            }
        }
        if is_heap(t as usize) {
            kept.iter().for_each(|v| retain(*v));
        }
        if *p.add(4) == 1 {
            let b: Vec<u8> = kept.iter().map(|v| *v as u8).collect();
            return mk_list_raw(b.as_ptr(), b.len(), 1);
        }
        mk_list(&kept)
    }
}
extern "C" fn list_slice(p: P, a: i64, b: i64, t: i64) -> P {
    unsafe {
        let b = b.clamp(0, *p.add(1)) as usize;
        let a = (a.max(0) as usize).min(b);
        if is_heap(t as usize) {
            items(p)[a..b].iter().for_each(|x| retain(*x));
        }
        mk_list_raw(elem(p, a), b - a, *p.add(4) as usize)
    }
}
/// Adds the elements of `q`, which may be the same list.
extern "C" fn list_extend(p: P, q: P, t: i64) {
    unsafe {
        let (n, m) = (*p.add(1) as usize, *q.add(1) as usize);
        if n + m > *p.add(2) as usize {
            reserve(p, (n + m).max(*p.add(2) as usize * 2));
        }
        if m > 0 {
            std::ptr::copy_nonoverlapping(elem(q, 0), elem(p, n), m * *p.add(4) as usize);
        }
        *p.add(1) = (n + m) as i64;
        if is_heap(t as usize) {
            items(p)[n..].iter().for_each(|x| retain(*x));
        }
    }
}
extern "C" fn list_concat(p: P, q: P, t: i64) -> P {
    let r = list_slice(p, 0, i64::MAX, t);
    list_extend(r, q, t);
    r
}
extern "C" fn list_join(p: P, sep: P) -> P {
    unsafe {
        let mut parts: Vec<&[u8]> = vec![];
        for (i, v) in items(p).iter().enumerate() {
            if i > 0 {
                parts.push(st(sep).as_bytes());
            }
            parts.push(st(*v as P).as_bytes());
        }
        mk_bytes(&parts)
    }
}
extern "C" fn eq(a: i64, b: i64, t: i64) -> i64 {
    let r = unsafe {
        let (p, q) = (a as P, b as P);
        match desc(t) {
            Desc::I64 | Desc::U64 | Desc::Bool | Desc::Env(_) => a == b,
            // The same code with the same values.
            Desc::Fn => a == b || *p.add(1) == *q.add(1) && *p.add(2) == *q.add(2) && captured(p).iter().enumerate().all(|(i, t)| eq(*p.add(3 + i), *q.add(3 + i), *t as i64) != 0),
            Desc::Task => *p.add(1) == *q.add(1),
            Desc::F64 => f64::from_bits(a as u64) == f64::from_bits(b as u64),
            Desc::Str => a == b || st(p) == st(q),
            Desc::List(e) => {
                let n = *p.add(1);
                n == *q.add(1) && (0..n as usize).all(|i| eq(read(p, i), read(q, i), *e as i64) != 0)
            }
            Desc::Struct(_, fs) => {
                fs.iter().enumerate().all(|(i, f)| eq(*p.add(1 + i), *q.add(1 + i), f.1 as i64) != 0)
            }
            Desc::Enum(_, vs) => {
                *p.add(1) == *q.add(1) && case(p, vs).0.1.iter().enumerate().all(|(i, f)| eq(*p.add(2 + i), *q.add(2 + i), f.1 as i64) != 0)
            }
            Desc::Map(..) => map::same(p, q, t),
            Desc::Opt(e) => match (a, b) {
                (0, 0) => true,
                (0, _) | (_, 0) => false,
                _ if boxed(*e) => eq(*p.add(1), *q.add(1), *e as i64) != 0,
                _ => eq(a, b, *e as i64) != 0,
            },
        }
    };
    r as i64
}

// ---- text ----

fn fmt(v: i64, t: i64, quote: bool, out: &mut String) {
    use std::fmt::Write;
    let p = v as P;
    unsafe {
        match desc(t) {
            Desc::I64 => drop(write!(out, "{v}")),
            Desc::U64 => drop(write!(out, "{}", v as u64)),
            Desc::F64 => drop(write!(out, "{:?}", f64::from_bits(v as u64))),
            Desc::Bool => out.push_str(if v != 0 { "true" } else { "false" }),
            Desc::Str if quote => drop(write!(out, "{:?}", st(p))),
            Desc::Str => out.push_str(st(p)),
            Desc::List(e) => {
                out.push('[');
                for i in 0..*p.add(1) as usize {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    fmt(read(p, i), *e as i64, true, out);
                }
                out.push(']');
            }
            // Several results of a function.
            Desc::Struct(n, fs) if n.starts_with('(') => {
                out.push('(');
                for (i, f) in fs.iter().enumerate() {
                    out.push_str(if i > 0 { ", " } else { "" });
                    fmt(*p.add(1 + i), f.1 as i64, true, out);
                }
                out.push(')');
            }
            Desc::Struct(n, fs) => {
                let _ = write!(out, "{n}(");
                for (i, f) in fs.iter().enumerate() {
                    let _ = write!(out, "{}{}: ", if i > 0 { ", " } else { "" }, f.0);
                    fmt(*p.add(1 + i), f.1 as i64, true, out);
                }
                out.push(')');
            }
            Desc::Enum(_, vs) => {
                let v = case(p, vs).0;
                out.push_str(&v.0);
                for (i, f) in v.1.iter().enumerate() {
                    let _ = write!(out, "{}{}: ", if i > 0 { ", " } else { "(" }, f.0);
                    fmt(*p.add(2 + i), f.1 as i64, true, out);
                }
                if !v.1.is_empty() {
                    out.push(')');
                }
            }
            Desc::Fn | Desc::Env(_) => out.push_str("to"),
            Desc::Task => out.push_str(if tasks::task_done(p) != 0 { "bg done" } else { "bg" }),
            Desc::Map(..) => map::show(p, t, out),
            Desc::Opt(_) if v == 0 => out.push_str("none"),
            Desc::Opt(e) => fmt(if boxed(*e) { *p.add(1) } else { v }, *e as i64, quote, out),
        }
    }
}
/// Decimal digits of `v` at the end of a buffer; returns where they start.
fn digits(v: i64, b: &mut [u8; 20]) -> usize {
    let (mut i, mut n) = (20, v.unsigned_abs());
    loop {
        i -= 1;
        b[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    if v < 0 {
        i -= 1;
        b[i] = b'-';
    }
    i
}
/// Characters needed to print `v`.
fn width(v: i64) -> usize {
    (v < 0) as usize + v.unsigned_abs().checked_ilog10().unwrap_or(0) as usize + 1
}
extern "C" fn to_str(v: i64, t: i64, quote: i64) -> P {
    if let Desc::I64 = desc(t) {
        let mut b = [0u8; 20];
        let i = digits(v, &mut b);
        return mk_bytes(&[&b[i..]]);
    }
    let mut s = String::new();
    fmt(v, t, quote != 0, &mut s);
    mk_str(&s)
}
extern "C" fn f64_str(v: f64, prec: i64) -> P {
    mk_str(&format!("{v:.*}", prec as usize))
}
extern "C" fn concat(a: P, b: P) -> P {
    unsafe { mk_bytes(&[st(a).as_bytes(), st(b).as_bytes()]) }
}
/// `a += b` for text: reuses `a` when nobody else holds it. Takes over `a`.
extern "C" fn append(a: P, b: P) -> P {
    unsafe {
        let (n, m) = (*a.add(1) as usize, *b.add(1) as usize);
        if *a == 1 && a != b {
            let (old, new) = (str_words(n), str_words(n + m));
            let p = if new == old {
                a
            } else if old > SMALL {
                let p = realloc(a as *mut u8, Layout::from_size_align_unchecked(old * 8, 8), new * 8) as P;
                if p.is_null() {
                    fail("R07", 0, "out of memory");
                }
                p
            } else {
                let p = new_obj(new);
                std::ptr::copy_nonoverlapping(a.add(1), p.add(1), old - 1);
                free_obj(a, old);
                p
            };
            std::ptr::copy_nonoverlapping(b.add(2) as *const u8, (p.add(2) as *mut u8).add(n), m);
            *p.add(1) = (n + m) as i64;
            return p;
        }
        let r = concat(a, b);
        release_str(a);
        r
    }
}
/// Joins the parts of a temporary array. Bits of `ints` mark plain integers.
extern "C" fn concat_n(p: P, n: i64, ints: i64) -> P {
    unsafe {
        let v = std::slice::from_raw_parts(p, n as usize);
        if v.len() <= 16 {
            // Sizes first, then one pass that writes.
            let mut total = 0;
            for (i, s) in v.iter().enumerate() {
                total += if ints >> i & 1 != 0 { width(*s) } else { *(*s as P).add(1) as usize };
            }
            let p = new_obj(str_words(total));
            *p.add(1) = total as i64;
            let mut d = p.add(2) as *mut u8;
            for (i, s) in v.iter().enumerate() {
                if ints >> i & 1 != 0 {
                    let n = width(*s);
                    let mut left = s.unsigned_abs();
                    for k in (0..n).rev() {
                        *d.add(k) = b'0' + (left % 10) as u8;
                        left /= 10;
                    }
                    if *s < 0 {
                        *d = b'-';
                    }
                    d = d.add(n);
                } else {
                    let n = *(*s as P).add(1) as usize;
                    let from = (*s as P).add(2) as *const u8;
                    if n <= 16 {
                        // Shorter than a call to memcpy.
                        for k in 0..n {
                            *d.add(k) = *from.add(k);
                        }
                    } else {
                        std::ptr::copy_nonoverlapping(from, d, n);
                    }
                    d = d.add(n);
                }
            }
            return p;
        }
        mk_bytes(&v.iter().map(|s| st(*s as P).as_bytes()).collect::<Vec<_>>())
    }
}
/// One step of `for x in s.split(sep)`, `s.lines()` (mode 1) or `s.chars()`
/// (mode 2) without building the list. `at` is the position in `s`, or -1 after
/// the last part. Takes over `prev` and reuses it when nobody kept it.
extern "C" fn str_next(s: P, sep: P, mode: i64, at: P, prev: P) -> P {
    unsafe {
        let text = st(s);
        let b = text.as_bytes();
        let from = *at as usize;
        let mut mode = mode;
        if mode == 0 && *sep.add(1) == 0 {
            mode = 2;
        }
        let part: Option<&[u8]> = if *at < 0 || mode != 0 && from >= b.len() {
            None
        } else if mode == 2 {
            let c = text[from..].chars().next().unwrap().len_utf8();
            *at += c as i64;
            Some(&b[from..from + c])
        } else {
            let q = if mode == 1 { "\n" } else { st(sep) };
            let end = if q.len() == 1 {
                let c = q.as_bytes()[0];
                b[from..].iter().position(|x| *x == c)
            } else {
                text[from..].find(q)
            };
            *at = end.map_or(-1, |e| (from + e + q.len()) as i64);
            let p = &b[from..end.map_or(b.len(), |e| from + e)];
            Some(if mode == 1 && end.is_some() { p.strip_suffix(b"\r").unwrap_or(p) } else { p })
        };
        let Some(part) = part else {
            release_str(prev);
            return std::ptr::null_mut();
        };
        if !prev.is_null() && *prev == 1 && str_words(*prev.add(1) as usize) == str_words(part.len()) {
            *prev.add(1) = part.len() as i64;
            std::ptr::copy_nonoverlapping(part.as_ptr(), prev.add(2) as *mut u8, part.len());
            return prev;
        }
        release_str(prev);
        mk_bytes(&[part])
    }
}
unsafe fn release_str(p: P) {
    unsafe {
        if !p.is_null() && *p > 0 {
            *p -= 1;
            if *p == 0 {
                free_obj(p, str_words(*p.add(1) as usize));
            }
        }
    }
}
extern "C" fn str_cmp(a: P, b: P) -> i64 {
    unsafe { st(a).cmp(st(b)) as i64 }
}
extern "C" fn str_len(a: P) -> i64 {
    unsafe { st(a).chars().count() as i64 }
}
extern "C" fn str_trim(a: P) -> P {
    unsafe { mk_str(st(a).trim()) }
}
extern "C" fn str_upper(a: P) -> P {
    unsafe { mk_str(&st(a).to_uppercase()) }
}
extern "C" fn str_lower(a: P) -> P {
    unsafe { mk_str(&st(a).to_lowercase()) }
}
extern "C" fn str_contains(a: P, b: P) -> i64 {
    unsafe { st(a).contains(st(b)) as i64 }
}
extern "C" fn str_starts(a: P, b: P) -> i64 {
    unsafe { st(a).starts_with(st(b)) as i64 }
}
extern "C" fn str_ends(a: P, b: P) -> i64 {
    unsafe { st(a).ends_with(st(b)) as i64 }
}
fn some(v: i64) -> P {
    unsafe {
        let p = new_obj(2);
        *p.add(1) = v;
        p
    }
}
extern "C" fn str_find(a: P, b: P) -> P {
    unsafe {
        let s = st(a);
        s.find(st(b)).map_or(std::ptr::null_mut(), |i| some(s[..i].chars().count() as i64))
    }
}
extern "C" fn str_replace(a: P, b: P, c: P) -> P {
    unsafe { if st(b).is_empty() { mk_str(st(a)) } else { mk_str(&st(a).replace(st(b), st(c))) } }
}
extern "C" fn str_split(a: P, b: P) -> P {
    unsafe {
        if st(b).is_empty() {
            return str_chars(a);
        }
        str_list(st(a).split(st(b)))
    }
}
extern "C" fn str_lines(a: P) -> P {
    unsafe { str_list(st(a).lines()) }
}
extern "C" fn str_chars(a: P) -> P {
    unsafe {
        let s = st(a);
        str_list(s.char_indices().map(|(i, c)| &s[i..i + c.len_utf8()]))
    }
}
extern "C" fn str_slice(a: P, from: i64, to: i64) -> P {
    unsafe {
        let from = from.max(0);
        let s: String = st(a).chars().skip(from as usize).take((to - from).max(0) as usize).collect();
        mk_str(&s)
    }
}
extern "C" fn str_repeat(a: P, n: i64, pos: i64) -> P {
    let s = unsafe { st(a) };
    match s.len().checked_mul(n.max(0) as usize) {
        Some(t) if t < 1 << 40 => mk_str(&s.repeat(n.max(0) as usize)),
        _ => fail("R07", pos, "out of memory"),
    }
}
fn pad(a: P, n: i64, left: bool) -> P {
    let s = unsafe { st(a) };
    let fill = " ".repeat((n.clamp(0, 1 << 30) as usize).saturating_sub(s.chars().count()));
    mk_str(&if left { fill + s } else { s.to_string() + &fill })
}
extern "C" fn str_pad_left(a: P, n: i64) -> P {
    pad(a, n, true)
}
extern "C" fn str_pad_right(a: P, n: i64) -> P {
    pad(a, n, false)
}

// ---- input, output, files ----

extern "C" fn print(s: P) {
    static TTY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let full = {
        let mut o = OUT.lock().unwrap();
        o.extend_from_slice(unsafe { st(s) }.as_bytes());
        o.push(b'\n');
        o.len() > 1 << 16 || *TTY.get_or_init(|| std::io::stdout().is_terminal())
    };
    if full {
        flush();
    }
}
/// Shapes that were sent to the terminal, with their letters.
pub(crate) static SHAPES: std::sync::Mutex<Vec<(String, char)>> = std::sync::Mutex::new(vec![]);

/// An icon as text: `size` lines high and twice as many cells wide.
/// Our terminal learns the shape of a private letter, others get a picture for it if they can
/// (`sixel`), and the rest shows `other`. A letter
/// depends only on the shape and the line, so that an icon printed long ago stays what it was.
/// The lines, which line of it and how many it has, for a letter that stands for an icon.
pub fn icon_shape(c: char) -> Option<(String, usize, usize)> {
    if !('\u{e000}'..'\u{f770}').contains(&c) {
        return None;
    }
    let v = SHAPES.lock().unwrap();
    let mut p = v.iter().find(|x| x.1 == c)?.0.splitn(3, ';');
    Some((p.next()?.into(), p.next()?.parse().ok()?, p.next()?.parse().ok()?))
}
pub fn icon_text(paths: &str, other: &str, size: i64) -> String {
    let how = sixel::how();
    let size = size.clamp(1, 20) as usize;
    // A window draws the letters itself.
    if how == sixel::How::Text && !app::has_window() {
        let n = unicode_width::UnicodeWidthStr::width(other);
        let line = |i| if i == (size - 1) / 2 { format!("{other}{}", " ".repeat((2 * size).saturating_sub(n))) } else { " ".repeat(2 * size) };
        return (0..size).map(line).collect::<Vec<_>>().join("\n");
    }
    let paths: String = paths.chars().filter(|c| *c >= ' ' && *c != ';').collect();
    let mut v = SHAPES.lock().unwrap();
    let mut out = vec![];
    for i in 0..size {
        let name = format!("{paths};{i};{size}");
        let c = match v.iter().find(|x| x.0 == name) {
            Some(x) => x.1,
            None => {
                let mut n = name.bytes().fold(0u32, |h, b| h.wrapping_mul(16777619) ^ b as u32) % 6000;
                // With all letters taken the oldest one gets a new shape.
                if v.len() >= 5000 {
                    v.remove(0);
                }
                while v.iter().any(|x| x.1 as u32 == 0xe000 + n) {
                    n = (n + 1) % 6000;
                }
                let c = char::from_u32(0xe000 + n).unwrap();
                if how == sixel::How::Ours {
                    let mut o = std::io::stdout().lock();
                    let _ = write!(o, "\x1b]7777;{c};{name}\x07");
                    let _ = o.flush();
                }
                v.push((name, c));
                if how == sixel::How::Script {
                    sixel::OTHERS.lock().unwrap().insert(c, if i == (size - 1) / 2 { other.into() } else { String::new() });
                }
                c
            }
        };
        out.push(format!("{c}{}", " ".repeat(2 * size - 1)));
    }
    out.join("\n")
}
extern "C" fn icon(paths: P, other: P, size: i64) -> P {
    flush();
    let v: Vec<&str> = unsafe { items(paths) }.iter().map(|p| unsafe { st(*p as P) }).collect();
    mk_str(&icon_text(&v.join("|"), unsafe { st(other) }, size))
}
extern "C" fn env(name: P) -> P {
    let n = unsafe { st(name) };
    let bad = n.is_empty() || n.contains(['=', '\0']);
    if bad { None } else { std::env::var(n).ok() }.map_or(std::ptr::null_mut(), |s| mk_str(&s))
}
extern "C" fn set_env(name: P, value: P) {
    let (n, v) = unsafe { (st(name), st(value)) };
    if !n.is_empty() && !n.contains(['=', '\0']) && !v.contains('\0') {
        unsafe { std::env::set_var(n, v) };
    }
}
extern "C" fn input(prompt: P, pos: i64) -> P {
    OUT.lock().unwrap().extend_from_slice(unsafe { st(prompt) }.as_bytes());
    flush();
    let mut s = String::new();
    match std::io::stdin().lock().read_line(&mut s) {
        Ok(n) if n > 0 => mk_str(s.trim_end_matches(['\n', '\r'])),
        _ => fail("R06", pos, "input has ended"),
    }
}
extern "C" fn parse_i64(s: P) -> P {
    unsafe { st(s) }.trim().parse::<i64>().map_or(std::ptr::null_mut(), some)
}
extern "C" fn parse_f64(s: P) -> P {
    match unsafe { st(s) }.trim().parse::<f64>() {
        Ok(v) if v.is_finite() => some(v.to_bits() as i64),
        _ => std::ptr::null_mut(),
    }
}
extern "C" fn random(lo: i64, hi: i64, pos: i64) -> i64 {
    static SEED: AtomicU64 = AtomicU64::new(0);
    if hi < lo {
        fail("R04", pos, &format!("empty random range {lo} to {hi}"));
    }
    let mut x = SEED.load(Relaxed);
    if x == 0 {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
        x = t.as_nanos() as u64;
    }
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    SEED.store(x, Relaxed);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let span = (hi as i128 - lo as i128 + 1) as u128;
    (lo as i128 + (z as u128 % span) as i128) as i64
}
pub fn now_ms() -> f64 {
    static T: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
}
/// Time in a scripted window, where every frame takes 16 ms. 0 means real time.
static SCRIPTED: AtomicU64 = AtomicU64::new(0);
pub fn pass_time(ms: f64) {
    SCRIPTED.store((f64::from_bits(SCRIPTED.load(Relaxed)) + ms).to_bits(), Relaxed);
}
/// The letter with a number; an empty text if there is none.
extern "C" fn chr(n: i64) -> P {
    mk_str(&u32::try_from(n).ok().and_then(char::from_u32).map(String::from).unwrap_or_default())
}
extern "C" fn ord(s: P) -> i64 {
    unsafe { st(s) }.chars().next().map_or(-1, |c| c as i64)
}
extern "C" fn num_bits(x: f64) -> i64 {
    x.to_bits() as i64
}
extern "C" fn bits_num(x: i64) -> f64 {
    f64::from_bits(x as u64)
}
extern "C" fn str_bytes(s: P) -> P {
    mk_list(&unsafe { st(s) }.bytes().map(|b| b as i64).collect::<Vec<_>>())
}
extern "C" fn bytes_text(l: P) -> P {
    let b: Option<Vec<u8>> = unsafe { items(l) }.iter().map(|x| u8::try_from(*x).ok()).collect();
    b.and_then(|b| String::from_utf8(b).ok()).map_or(std::ptr::null_mut(), |s| mk_str(&s))
}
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
extern "C" fn str_columns(a: P) -> i64 {
    unsafe { st(a) }.chars().map(|c| unicode_width::UnicodeWidthChar::width(c).unwrap_or(0) as i64).sum()
}
extern "C" fn clock() -> f64 {
    let t = SCRIPTED.load(Relaxed);
    if t != 0 { f64::from_bits(t) } else { now_ms() }
}
extern "C" fn sleep(ms: i64) {
    flush();
    std::thread::sleep(std::time::Duration::from_millis(ms.max(0) as u64));
    check_stop();
}
extern "C" fn args() -> P {
    str_list(ARGS.lock().unwrap().iter().map(|s| s.as_str()))
}
extern "C" fn exit(code: i64) {
    screen::restore();
    flush();
    std::process::exit(code as i32)
}
fn path<'a>(p: P) -> &'a str {
    unsafe { st(p) }
}
extern "C" fn read_file(p: P) -> P {
    match std::fs::read(path(p)) {
        Ok(b) => mk_str(&String::from_utf8_lossy(&b)),
        Err(e) => {
            why_io(path(p), &e);
            std::ptr::null_mut()
        }
    }
}
/// `kin agent` tries out programs with KIN_TRIAL=1. They may then change files
/// only inside the directory they run in.
fn may_change(p: P) -> bool {
    if std::env::var_os("KIN_TRIAL").is_none() {
        return true;
    }
    let p = std::path::Path::new(path(p));
    let here = std::env::current_dir().unwrap_or_default();
    here.join(p).starts_with(&here) && !p.components().any(|c| c == std::path::Component::ParentDir)
}
extern "C" fn write_file(p: P, s: P) -> i64 {
    if !may_change(p) {
        return 0;
    }
    done(path(p), std::fs::write(path(p), path(s)))
}
extern "C" fn append_file(p: P, s: P) -> i64 {
    if !may_change(p) {
        return 0;
    }
    let f = std::fs::OpenOptions::new().append(true).create(true).open(path(p));
    done(path(p), f.and_then(|mut f| f.write_all(path(s).as_bytes())))
}
/// Directories first, then by name without regard to case.
extern "C" fn list_dir(p: P) -> P {
    let rd = match std::fs::read_dir(path(p)) {
        Ok(rd) => rd,
        Err(e) => {
            why_io(path(p), &e);
            return std::ptr::null_mut();
        }
    };
    let mut v: Vec<(bool, String, u64)> = rd
        .flatten()
        .map(|e| {
            let is_dir = std::fs::metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false);
            (is_dir, e.file_name().to_string_lossy().into_owned(), e.metadata().map(|m| m.len()).unwrap_or(0))
        })
        .collect();
    v.sort_by_cached_key(|e| (!e.0, e.1.to_lowercase()));
    let objs: Vec<i64> = v
        .iter()
        .map(|(d, n, s)| unsafe {
            let o = new_obj(4);
            *o.add(1) = mk_str(n) as i64;
            *o.add(2) = *d as i64;
            *o.add(3) = if *d { 0 } else { *s as i64 };
            o as i64
        })
        .collect();
    mk_list(&objs)
}
extern "C" fn make_dir(p: P) -> i64 {
    if !may_change(p) {
        return 0;
    }
    done(path(p), std::fs::create_dir_all(path(p)))
}
extern "C" fn rename_file(a: P, b: P) -> i64 {
    if !may_change(a) || !may_change(b) {
        return 0;
    }
    // Never overwrites: the caller deletes the old file first if that is wanted.
    if std::path::Path::new(path(b)).exists() {
        why(format!("{}: it already exists", path(b)));
        return 0;
    }
    done(path(a), std::fs::rename(path(a), path(b)))
}
/// Deletes a file or an empty directory.
extern "C" fn delete_file(p: P) -> i64 {
    if !may_change(p) {
        return 0;
    }
    let p = path(p);
    let dir = std::path::Path::new(p).is_dir();
    done(p, if dir { std::fs::remove_dir(p) } else { std::fs::remove_file(p) })
}
extern "C" fn file_exists(p: P) -> i64 {
    std::path::Path::new(path(p)).exists() as i64
}
/// The file of the running program.
extern "C" fn program_path() -> P {
    mk_str(&std::env::current_exe().unwrap_or_default().to_string_lossy())
}
extern "C" fn current_dir() -> P {
    mk_str(&std::env::current_dir().unwrap_or_default().to_string_lossy())
}
extern "C" fn join_path(a: P, b: P) -> P {
    mk_str(&std::path::Path::new(path(a)).join(path(b)).to_string_lossy())
}
extern "C" fn parent_dir(a: P) -> P {
    let p = std::path::Path::new(path(a));
    mk_str(&p.parent().unwrap_or(p).to_string_lossy())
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

/// The functions that are still written here.
/// `i` is an integer or pointer, `f` a float; the result follows `>`.
pub fn own_symbols() -> Vec<Symbol> {
    macro_rules! t { ($($n:ident $s:literal)*) => { vec![$((stringify!($n), $s, $n as *const () as usize)),*] } }
    t! {
        release "ii>" unshare "ii>i" new_struct "i>i" new_list "ii>i" list_grow "i>" list_fill "iiiii>i"
        panic "ii>" panic_index "iii>" list_insert "iiii>" list_remove "iii>i" list_clear "ii>" list_reverse "i>"
        list_sort "ii>" list_sort_by "iii>" list_sum "iii>i" list_sum_f "i>f" list_top "iii>i" list_contains "iii>i" list_index "iii>i" list_end "iii>i" list_unique "ii>i" list_slice "iiii>i" list_extend "iii>" list_concat "iii>i" list_join "ii>i" eq "iii>i"
        to_str "iii>i" f64_str "fi>i" append "ii>i" concat "ii>i" concat_n "iii>i" str_next "iiiii>i" str_cmp "ii>i" str_len "i>i"
        str_trim "i>i" str_upper "i>i" str_lower "i>i" str_contains "ii>i" str_starts "ii>i" str_ends "ii>i"
        str_find "ii>i" str_replace "iii>i" str_split "ii>i" str_lines "i>i" str_chars "i>i" str_slice "iii>i"
        str_repeat "iii>i" str_pad_left "ii>i" str_pad_right "ii>i" print "i>" input "ii>i" parse_i64 "i>i"
        parse_f64 "i>i" random "iii>i" clock ">f" sleep "i>" args ">i" exit "i>" read_file "i>i"
        write_file "ii>i" append_file "ii>i" list_dir "i>i" make_dir "i>i" rename_file "ii>i" delete_file "i>i"
        file_exists "i>i" program_path ">i" current_dir ">i" join_path "ii>i" parent_dir "i>i" pow "ff>f" fmod "ff>f"
        screen_open "i>" screen_close ">" screen_show ">" screen_width ">i" screen_height ">i" screen_key ">i"
        screen_text "iiii>" screen_fill "iiiii>" screen_window "iiiiii>" screen_table "iiiiiiii>"
        screen_progress "iiif>" screen_edit "ii>i" screen_ease "ifi>f" screen_spinner ">i" screen_clicked ">i"
        screen_move "ffi>f" screen_picture "iiii>" screen_icon "iiiiii>"
        chr "i>i" ord "i>i" num_bits "f>i" bits_num "i>f" str_bytes "i>i" str_trim_start "i>i" str_trim_end "i>i" str_is_letters "i>i" str_is_digits "i>i" str_count "ii>i" str_find_last "ii>i"
        db_open "i>i" db_close "i>" db_run "iii>i" db_rows "iii>i" db_value "iii>i" db_json "iii>i" db_columns "ii>i" db_last_id "i>i" db_changes "i>i"
 mem_make "i>i" mem_free "i>" mem_free_object "ii>" mem_map_kinds "i>i" mem_no_key "iii>"
        host "ii>i" dll_wide "i>i" dll_plain "i>i" dll_whole "i>i" dll_uint "iiii>i" dll_int "iiii>i" dll_flag "iiii>i" dll_nothing "iiii>" dll_num "iiii>f" dll_text "iiii>i" dll_error ">i" dll_memory "ii>i" dll_free "i>" dll_read "iii>i" dll_write "iiii>" dll_read_text "iii>i" debug_enter "i>" debug_leave ">" debug_round ">" debug_line "i>i" debug_var "ii>" debug_wait ">"
        hash_text "iii>i" hash_file "iii>i" hash_sign "ii>i" hash_secret "i>i" to_base64 "i>i" from_base64 "i>i" from_url "i>i"
        net_open "ii>i" net_listen "i>i" net_accept "i>i" net_send "ii>i" net_line "i>i" net_close "i>" bytes_text "i>i" sin "f>f" cos "f>f" tan "f>f" atan2 "ff>f" exp "f>f" log "f>f" round "f>f" ceil "f>f" str_columns "i>i"
        window_open_bare "iff>" window_drag_area "ffff>" window_minimize ">" window_maximize ">" window_maximized ">i"
        window_right_clicked ">i" window_pointer "i>" window_open "iff>" window_show ">i" window_close ">" window_title "i>" window_width ">f" window_height ">f"
        window_key ">i" window_held "i>i" window_mouse_x ">f" window_mouse_y ">f" window_clicked ">i"
        window_pressed ">i" window_wheel ">f" window_focused ">i" clipboard_get ">i" clipboard_set "i>i"
        draw_canvas "fff>" draw_clear "i>" draw_rect "ffffi>" draw_round "fffffi>" draw_circle "fffi>" draw_line "fffffi>"
        app_open "iff>" app_show ">i" app_close ">" app_theme "i>" app_accent "i>" app_title "i>" app_text "i>" app_space "f>" app_line ">"
        app_button "i>i" app_link "i>i" app_input "ii>i" app_area "iii>i" app_check "ii>i" app_toggle "ii>i"
        app_slider "ifff>f" app_choose "iii>i" app_tabs "ii>i" app_list "iiif>i" app_table "iiiif>i"
        app_progress "f>" app_message "i>" app_row ">" app_card ">" app_side "f>" app_end ">"
        draw_start "ff>" draw_to "ff>" draw_curve "ffffff>" draw_close ">" draw_fill "i>" draw_stroke "fi>"
        draw_text "ffifi>" draw_text_width "ifi>f" draw_text_height "fi>f" draw_font "i>i" draw_snap "f>f" draw_push ">" draw_pop ">" draw_shift "ff>"
        draw_icon "fffii>" draw_path "i>" draw_picture "ffffi>i" draw_turn "f>" draw_scale "f>" draw_save "i>i" draw_look "i>i"
        scene_start "i>i" scene_camera "ffffff>i" scene_zoom "f>i" scene_light "ffff>i" scene_glow "f>i" scene_lamp "ffffi>i"
        scene_box "fffi>i" scene_ball "fi>i" scene_tube "ffi>i" scene_cone "ffi>i" scene_ring "ffi>i" scene_floor "fii>i"
        scene_triangle "fffffffffi>i" scene_mesh "iii>i" scene_line "fffffffi>i"
        scene_push ">i" scene_pop ">i" scene_shift "fff>i" scene_turn_x "f>i" scene_turn_y "f>i" scene_turn_z "f>i" scene_scale "f>i"
        scene_shine "f>i" scene_smooth "i>i" scene_see "f>i" scene_shadow "i>i" scene_draw ">i"
        scene_pick "ff>i" scene_name "i>i" scene_save "i>i" scene_load "i>i" scene_model "ii>i"
        scene_open "i>" scene_sky "i>" scene_view "fff>" scene_watch "i>" scene_add "ifffi>i" scene_show ">i" scene_play ">"
        scene_solid_at "ifff>" scene_solid_go "ifffi>" scene_solid_moving "i>i" scene_solid_turn "ifff>" scene_solid_spin "if>" scene_solid_jump "ifi>"
        scene_solid_follow "iif>" scene_solid_join "ii>" scene_solid_size "if>" scene_solid_color "ii>" scene_solid_remove "i>" scene_solid_over "i>i"
        scene_solid_clicked "i>i" scene_solid_hits "ii>i" scene_solid_x "i>f" scene_solid_y "i>f" scene_solid_z "i>f"
        bg_run "i>i" bg_ask "iiii>i" bg_find "ii>i" bg_read "i>i" bg_running "i>i" bg_code "i>i" bg_stop "i>"
        cli_about "i>" cli_option "iii>i" cli_on "ii>i" cli_rest ">i" diff "ii>i" delete_folder "i>i"
        process_run "i>i" process_code ">i" process_start "iii>i" process_read "i>i" process_write "ii>"
        process_resize "iii>" process_running "i>i" process_stop "i>"
        const_get "i>i" const_set "iii>i" 
        parallel "iiiii>i"
        screen_mouse_x ">i" screen_mouse_y ">i" screen_row_at "iii>i"
        check_stop ">" web_open "i>i" web_open_all "i>i" web_next ">i" web_method ">i" web_path ">i" web_query "i>i" web_form "i>i"
        web_body ">i" web_header "i>i" web_cookie "i>i" web_part "i>i" web_match "i>i"
        web_html "i>" web_text "i>" web_json "i>" web_file "i>i" web_redirect "i>" web_status "i>"
        web_set_cookie "ii>" web_escape "i>i" web_url "i>i" web_page "ii>i" web_live ">i" web_close ">" web_get "i>i" web_save "ii>i" web_ask "iiii>i"
        app_window "iff>" app_columns "iii>" app_stack "iii>" app_pane "ii>" app_menu "iii>i" app_context "iii>i" app_commands "ii>i" app_tip "ii>" app_key "ii>i" app_focus "ii>" app_pop "ii>" app_palette "iiii>i" app_results "iiii>i" app_typed "ii>i" app_confirm "iiii>i" app_question "iiii>i" app_files "iii>i" app_closed "i>i" app_quit "i>i" app_code "iiifi>i" app_mark "iiii>" app_suggest "iii>" app_word "ii>i" app_picked "ii>i" app_insert "iii>" app_line_at "ii>i" app_gutter "ii>i" app_column_at "ii>i" app_go "iiii>" app_changes "iiiifi>" app_shell "iifi>i" app_send "iii>" app_stop "ii>" app_ready "ii>i"
        app_terminal "i>" app_style "iii>" app_box "ii>" app_bubble "ii>" app_markdown "i>" app_steps "iiii>i" app_prompt "ii>i" app_sent ">i" app_status "ii>" app_picture "if>i" app_chart "if>" app_tree "iiif>i" icon "iii>i" command "ii>" env "i>i" set_env "ii>" error ">i" json_write "ii>i" json_read "ii>i" json_get "ii>i" json_items "ii>i" expect_failed "ii>" none_failed "i>" task_start "iiii>i" task_done "i>i" task_join "i>" task_wait "i>i"
        time_now ">i" time_text "ii>i" time_read "ii>i" time_add "iiii>i" time_part "iii>i"
        read_bytes "i>i" write_bytes "ii>i" copy_file "ii>i" file_size "i>i" file_time "i>i"
        str_fits "iii>i" str_groups "iii>i" str_find_all "iii>i" str_replace_all "iiii>i"
        page_run "iii>i" page_run_all "iii>i" page_write "iii>i" page_show ">i" page_path ">i" page_go "i>" page_refresh "f>" page_message "i>" page_name "i>" page_save "ii>" page_saved "i>i" page_theme "i>" page_accent "i>" page_back "i>" page_wide ">" page_bar ">" page_contents ">" page_tile "i>" page_title "i>" page_heading "i>" page_text "i>" page_note "i>" page_code "ii>" page_line ">" page_space "f>" page_list "i>" page_table "ii>" page_progress "f>" page_link "ii>" page_image "if>" page_file "ii>" page_icon "fii>" page_html "i>" page_button "i>i" page_input "ii>i" page_password "ii>i" page_area "iii>i" page_check "ii>i" page_toggle "ii>i" page_slider "ifff>f" page_choose "iii>i" page_tabs "ii>i" page_search "i>" page_row ">" page_card ">" page_columns "i>" page_side ">" page_end ">" page_motion "ii>" page_box "ii>" page_style "iii>" page_drawing "f>"
        shell_color "ii>i" shell_clear ">" shell_table "ii>" shell_progress "if>" shell_choose "ii>i" shared_file "i>i" shared_get "i>i" shared_set "ii>" shared_add "ii>i" shared_push "ii>" shared_list "i>i" shared_remove "ii>i"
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
    }
    Some(match n {
        "memcpy" => memcpy as *const () as usize,
        "memmove" => memmove as *const () as usize,
        "memset" => memset as *const () as usize,
        "memcmp" => memcmp as *const () as usize,
        "fmod" => fmod as *const () as usize,
        _ => return None,
    })
}
