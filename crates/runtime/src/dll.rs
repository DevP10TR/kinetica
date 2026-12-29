//! Functions from `.dll` files of Windows and of other languages. `to f(a:int)->int from "x.dll"`
//! is a function that puts its values into 64-bit places and calls one of these.

use crate::stack::Pointers;
use crate::{P, fail, mk_str, st};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: usize, how: u32) -> usize;
    fn GetProcAddress(lib: *mut c_void, name: *const u8) -> *mut c_void;
    fn GetLastError() -> u32;
    fn AddVectoredExceptionHandler(first: u32, f: extern "system" fn(*const Pointers) -> i32) -> usize;
}

// Puts every value where whole numbers go and where fractions go, so it fits any function of C:
// kin_dll_call(address, values, count).
std::arch::global_asm!(
    ".globl kin_dll_call",
    ".def kin_dll_call; .scl 2; .type 32; .endef",
    ".seh_proc kin_dll_call",
    "kin_dll_call:",
    "push rbp",
    ".seh_pushreg rbp",
    "push rsi",
    ".seh_pushreg rsi",
    "push rdi",
    ".seh_pushreg rdi",
    "mov rbp, rsp",
    ".seh_setframe rbp, 0",
    ".seh_endprologue",
    "mov r10, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    "lea rax, [r8 + 5]",
    "and rax, -2",
    "shl rax, 3",
    "sub rsp, rax",
    "mov rdi, rsp",
    "cld",
    "rep movsq",
    "mov rcx, [rsp]",
    "mov rdx, [rsp + 8]",
    "mov r8, [rsp + 16]",
    "mov r9, [rsp + 24]",
    "movsd xmm0, qword ptr [rsp]",
    "movsd xmm1, qword ptr [rsp + 8]",
    "movsd xmm2, qword ptr [rsp + 16]",
    "movsd xmm3, qword ptr [rsp + 24]",
    "call r10",
    "mov rsp, rbp",
    "pop rdi",
    "pop rsi",
    "pop rbp",
    "ret",
    ".seh_endproc",
);
unsafe extern "C" {
    fn kin_dll_call(f: usize, values: *const i64, n: usize) -> i64;
}

thread_local! {
    /// Texts that the function reads; they live until it has ended.
    static KEEP: RefCell<Vec<Vec<u16>>> = const { RefCell::new(vec![]) };
    static FLOOR: Cell<usize> = const { Cell::new(0) };
    static ERROR: Cell<i64> = const { Cell::new(0) };
    /// The place of the call that runs, with its name.
    static NOW: RefCell<(i64, String)> = const { RefCell::new((0, String::new())) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn keep(v: Vec<u16>) -> i64 {
    KEEP.with_borrow_mut(|k| {
        k.push(v);
        k.last().unwrap().as_ptr() as i64
    })
}
pub extern "C" fn dll_wide(t: P) -> i64 {
    keep(wide(unsafe { st(t) }))
}
pub extern "C" fn dll_plain(t: P) -> i64 {
    let b = unsafe { st(t) }.as_bytes();
    // Two zeros at the end, or one: C stops at the first.
    let v = b.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).chain([0]).collect();
    keep(v)
}
pub extern "C" fn dll_whole(n: i64) -> i64 {
    n
}

/// A mistake inside of the library, such as a wrong address, ends the program with its place.
extern "system" fn broken(p: *const Pointers) -> i32 {
    let code = unsafe { *(*p).record };
    // Wrong memory, a wrong instruction, a division by zero. Others are for the library itself.
    if !matches!(code, 0xC000_0005 | 0xC000_001D | 0xC000_0094) {
        return 0;
    }
    if let Ok((pos, name)) = NOW.try_with(|n| n.try_borrow().map(|n| n.clone()).unwrap_or_default())
        && pos != 0
    {
        let why = if code == 0xC000_0005 { "it used memory that is not its own; compare the types with its description".into() } else { format!("code 0x{code:X}") };
        fail("R14", pos, &format!("{name} failed: {why}"));
    }
    0
}

/// Files of Windows first, then next to the program; never the folder one happens to be in.
fn open(file: &str) -> Result<usize, String> {
    const ONLY_SYSTEM: u32 = 0x800;
    const ITS_FOLDER_AND_SYSTEM: u32 = 0x100 | 0x800;
    if !file.contains(['/', '\\', ':']) {
        let h = unsafe { LoadLibraryExW(wide(file).as_ptr(), 0, ONLY_SYSTEM) };
        if h != 0 {
            return Ok(h);
        }
    }
    let files = crate::FILE.lock().unwrap().clone();
    let source = Path::new(files.split('\t').next().unwrap_or("")).parent().map(PathBuf::from).unwrap_or_default();
    let own = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default();
    for d in [own, source] {
        let Ok(p) = std::path::absolute(d.join(file)) else { continue };
        if p.exists() {
            let h = unsafe { LoadLibraryExW(wide(&p.to_string_lossy()).as_ptr(), 0, ITS_FOLDER_AND_SYSTEM) };
            if h != 0 {
                return Ok(h);
            }
            let e = unsafe { GetLastError() };
            return Err(if e == 193 { format!("{file} is not for 64-bit programs") } else { format!("cannot open {file}: {}", std::io::Error::from_raw_os_error(e as i32)) });
        }
    }
    Err(format!("{file} is neither in Windows nor next to the program"))
}
fn find(file: &str, name: &str) -> Result<usize, String> {
    static KNOWN: Mutex<Option<HashMap<(String, String), usize>>> = Mutex::new(None);
    let mut g = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let known = g.get_or_insert_with(|| {
        unsafe { AddVectoredExceptionHandler(0, broken) };
        HashMap::new()
    });
    let key = (file.to_string(), name.to_string());
    if let Some(f) = known.get(&key) {
        return Ok(*f);
    }
    let f = unsafe { GetProcAddress(open(file)? as *mut c_void, format!("{name}\0").as_ptr()) } as usize;
    if f == 0 {
        return Err(format!("{file} has no function {name}"));
    }
    known.insert(key, f);
    Ok(f)
}

/// The call around this one, when a library calls a function of the program: how many texts
/// it keeps, its place and its name.
type Around = (usize, i64, String);
fn ready(file: P, name: P, v: P, pos: i64) -> (usize, *const i64, usize, Around) {
    let (file, name) = unsafe { (st(file), st(name)) };
    let f = find(file, name).unwrap_or_else(|e| fail("R14", pos, &e));
    // The library may write to the terminal too.
    crate::flush();
    let old = NOW.replace((pos, name.into()));
    let old = (FLOOR.replace(KEEP.with_borrow(|k| k.len())), old.0, old.1);
    let n = unsafe { *v.add(1) } as usize;
    (f, unsafe { *v.add(3) } as *const i64, n, old)
}
fn done(old: Around) {
    ERROR.set(unsafe { GetLastError() } as i64);
    NOW.set((old.1, old.2));
    FLOOR.set(old.0);
    KEEP.with_borrow_mut(|k| k.truncate(old.0));
}

/// 64 bits: an address, a handle, a size.
pub extern "C" fn dll_uint(file: P, name: P, v: P, pos: i64) -> i64 {
    let (f, v, n, old) = ready(file, name, v, pos);
    let r = unsafe { kin_dll_call(f, v, n) };
    done(old);
    r
}
/// `int` of C has 32 bits; what stands above them means nothing.
pub extern "C" fn dll_int(file: P, name: P, v: P, pos: i64) -> i64 {
    dll_uint(file, name, v, pos) as i32 as i64
}
pub extern "C" fn dll_flag(file: P, name: P, v: P, pos: i64) -> i64 {
    // `bool` has only 8 bits, BOOL has 32; nobody returns 256.
    (dll_uint(file, name, v, pos) as u8 != 0) as i64
}
pub extern "C" fn dll_nothing(file: P, name: P, v: P, pos: i64) {
    dll_uint(file, name, v, pos);
}
pub extern "C" fn dll_num(file: P, name: P, v: P, pos: i64) -> f64 {
    let (f, v, n, old) = ready(file, name, v, pos);
    // The same code; only the place of the answer is another.
    let call: unsafe extern "C" fn(usize, *const i64, usize) -> f64 = unsafe { std::mem::transmute(kin_dll_call as *const ()) };
    let r = unsafe { call(f, v, n) };
    done(old);
    r
}
pub extern "C" fn dll_text(file: P, name: P, v: P, pos: i64) -> P {
    let wide = unsafe { st(name) }.ends_with('W');
    let (f, v, n, old) = ready(file, name, v, pos);
    let r = unsafe { kin_dll_call(f, v, n) };
    // Before the end: it may be a part of a text that was given.
    let t = text_at(r, wide);
    done(old);
    mk_str(&t)
}
fn text_at(at: i64, wide: bool) -> String {
    if at == 0 {
        return String::new();
    }
    unsafe {
        if wide {
            let p = at as *const u16;
            let n = (0..).take_while(|i| p.add(*i).read_unaligned() != 0).count();
            String::from_utf16_lossy(&(0..n).map(|i| p.add(i).read_unaligned()).collect::<Vec<_>>())
        } else {
            String::from_utf8_lossy(std::ffi::CStr::from_ptr(at as *const _).to_bytes()).into_owned()
        }
    }
}

/// Why the last function did not work, as Windows says it.
pub extern "C" fn dll_error() -> i64 {
    ERROR.get()
}

// ---- memory for functions that write into it ----

static BLOCKS: Mutex<Vec<Box<[u64]>>> = Mutex::new(vec![]);

pub extern "C" fn dll_memory(size: i64, pos: i64) -> i64 {
    if !(1..=1 << 32).contains(&size) {
        fail("R04", pos, &format!("memory of {size} bytes"));
    }
    let b = vec![0u64; (size as usize).div_ceil(8)].into_boxed_slice();
    let at = b.as_ptr() as i64;
    BLOCKS.lock().unwrap().push(b);
    at
}
pub extern "C" fn dll_free(at: i64) {
    BLOCKS.lock().unwrap().retain(|b| b.as_ptr() as i64 != at);
}
/// Memory from `dll_memory` is checked. An address from a library cannot be.
fn inside(at: i64, size: i64, pos: i64) {
    let g = BLOCKS.lock().unwrap();
    let block = g.iter().find(|b| (b.as_ptr() as i64..=b.as_ptr() as i64 + 8 * b.len() as i64).contains(&at));
    let wrong = match block {
        Some(b) => at + size > b.as_ptr() as i64 + 8 * b.len() as i64,
        None => (0..65536).contains(&at),
    };
    drop(g);
    if wrong {
        fail("R14", pos, "this place is outside of the memory");
    }
}
fn size(n: i64, pos: i64) -> i64 {
    if !matches!(n, 1 | 2 | 4 | 8) {
        fail("R04", pos, "a number in memory has 1, 2, 4 or 8 bytes");
    }
    n
}
pub extern "C" fn dll_read(at: i64, n: i64, pos: i64) -> i64 {
    inside(at, size(n, pos), pos);
    let p = at as *const u8;
    unsafe {
        match n {
            1 => *p as i64,
            2 => (p as *const i16).read_unaligned() as i64,
            4 => (p as *const i32).read_unaligned() as i64,
            _ => (p as *const i64).read_unaligned(),
        }
    }
}
pub extern "C" fn dll_write(at: i64, n: i64, v: i64, pos: i64) {
    inside(at, size(n, pos), pos);
    unsafe { std::ptr::copy_nonoverlapping(v.to_le_bytes().as_ptr(), at as *mut u8, n as usize) }
}
/// Up to its zero: UTF-16 as Windows writes it, or UTF-8.
pub extern "C" fn dll_read_text(at: i64, wide: i64, pos: i64) -> P {
    inside(at, 1, pos);
    mk_str(&text_at(at, wide != 0))
}
