//! Ready machine code that is a part of the file: the compiler, and the library in Kinetica
//! (folder `library`), whose functions take the place of those here.

use crate::Symbol;
use std::sync::OnceLock;

/// Made with `kin parts library library/all.kin library/kin.library`.
const LIBRARY: &[u8] = include_bytes!("../../../library/kin.library");

unsafe extern "system" {
    fn VirtualAlloc(at: *mut u8, size: usize, how: u32, access: u32) -> *mut u8;
    fn VirtualProtect(at: *mut u8, size: usize, access: u32, old: *mut u32) -> i32;
}

/// Puts the code into memory and gives the address of its start,
/// its types and the first line of its names.
pub fn load<'a>(seed: &'a [u8], known: &dyn Fn(&str) -> Option<usize>) -> Option<(usize, &'a [u8], &'a str)> {
    let f = |i: usize| Some(u32::from_le_bytes(seed.get(4 * i..4 * i + 4)?.try_into().ok()?) as usize);
    let (entry, types, names, data, imports) = (f(0)?, seed.get(f(1)?..f(1)? + f(2)?)?, seed.get(f(3)?..f(3)? + f(4)?)?, f(5)?, f(6)?);
    let mut table = vec![];
    let mut late = vec![];
    for n in std::str::from_utf8(names).ok()?.split('\n').skip(1).filter(|n| !n.is_empty()) {
        let own = n.strip_prefix("rt_").unwrap_or("");
        table.push(match own.split_once('!') {
            // It must not change the error that it is asked about.
            Some((file, "GetLastError")) => search(file, "GetLastError"),
            Some((file, name)) => {
                late.push((table.len(), file.to_string(), name.to_string()));
                0
            }
            None => crate::plain_symbol(n).or_else(|| known(own))?,
        });
    }
    if table.len() != imports || data < seed.len() {
        return None;
    }
    let base = unsafe {
        let base = VirtualAlloc(std::ptr::null_mut(), data + 8 * imports.max(1), 0x3000, 0x04);
        if base.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(seed.as_ptr(), base, seed.len());
        let mut code = vec![];
        let page = VirtualAlloc(std::ptr::null_mut(), 32 * late.len().max(1), 0x3000, 0x04);
        if page.is_null() {
            return None;
        }
        for (i, file, name) in late {
            // mov r10, entry of the table; mov r11, `find it`; jmp r11
            let slot = base.add(data) as usize + 8 * i;
            table[i] = page as usize + code.len();
            LATE.lock().unwrap().push((slot, file, name));
            code.extend([0x49, 0xba]);
            code.extend(slot.to_le_bytes());
            code.extend([0x49, 0xbb]);
            code.extend((kin_find_late as *const () as usize).to_le_bytes());
            code.extend([0x41, 0xff, 0xe3]);
            code.resize(code.len().next_multiple_of(32), 0xcc);
        }
        std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len());
        VirtualProtect(page, code.len().max(1), 0x20, &mut 0);
        std::ptr::copy_nonoverlapping(table.as_ptr(), base.add(data).cast(), table.len());
        let mut old = 0;
        // From now on the code can run, but nothing can change it.
        if VirtualProtect(base, data, 0x20, &mut old) == 0 {
            return None;
        }
        base as usize
    };
    Some((base + entry, types, std::str::from_utf8(names).ok()?.split('\n').next()?))
}

// A function of Windows is looked for when it is called for the first time, so that starting costs
// nothing. Its entry in the table leads here until then.
std::arch::global_asm!(
    ".globl kin_find_late",
    ".def kin_find_late; .scl 2; .type 32; .endef",
    ".seh_proc kin_find_late",
    "kin_find_late:",
    "push rcx",
    ".seh_pushreg rcx",
    "push rdx",
    ".seh_pushreg rdx",
    "push r8",
    ".seh_pushreg r8",
    "push r9",
    ".seh_pushreg r9",
    "sub rsp, 104",
    ".seh_stackalloc 104",
    ".seh_endprologue",
    "movups [rsp + 32], xmm0",
    "movups [rsp + 48], xmm1",
    "movups [rsp + 64], xmm2",
    "movups [rsp + 80], xmm3",
    "mov rcx, r10",
    "call {find}",
    "movups xmm0, [rsp + 32]",
    "movups xmm1, [rsp + 48]",
    "movups xmm2, [rsp + 64]",
    "movups xmm3, [rsp + 80]",
    "add rsp, 104",
    "pop r9",
    "pop r8",
    "pop rdx",
    "pop rcx",
    "jmp rax",
    ".seh_endproc",
    find = sym find_late,
);
unsafe extern "C" {
    fn kin_find_late();
}
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: usize, how: u32) -> usize;
    fn GetProcAddress(lib: *mut std::ffi::c_void, name: *const u8) -> *mut std::ffi::c_void;
}
/// The names of these functions, by the address of their entries.
static LATE: std::sync::Mutex<Vec<(usize, String, String)>> = std::sync::Mutex::new(vec![]);
extern "C" fn find_late(slot: *mut usize) -> usize {
    let g = LATE.lock().unwrap_or_else(|e| e.into_inner());
    let (_, file, name) = g.iter().find(|l| l.0 == slot as usize).expect("a function of Windows");
    let f = search(file, name);
    if f == 0 {
        eprintln!("this Windows has no {name} in {file}");
        std::process::exit(2);
    }
    unsafe { std::sync::atomic::AtomicUsize::from_ptr(slot) }.store(f, std::sync::atomic::Ordering::Release);
    f
}
fn search(file: &str, name: &str) -> usize {
    let w: Vec<u16> = file.encode_utf16().chain([0]).collect();
    // Only from the folder of Windows.
    unsafe { GetProcAddress(LoadLibraryExW(w.as_ptr(), 0, 0x800) as _, format!("{name}\0").as_ptr()) as usize }
}

/// The functions of the library, which is loaded at the first question.
pub fn library() -> &'static [Symbol] {
    static ALL: OnceLock<Vec<Symbol>> = OnceLock::new();
    ALL.get_or_init(|| {
        if LIBRARY.is_empty() {
            return vec![];
        }
        let own = crate::own_symbols();
        let (start, types, names) = load(LIBRARY, &|n| own.iter().find(|s| s.0 == n).map(|s| s.2)).expect("the library in this file is damaged");
        let names: Vec<(&str, &str)> = names.split('\t').filter_map(|n| n.split_once(' ')).collect();
        let mut table = vec![0usize; names.len()];
        let fill: extern "C" fn(i64, *mut usize) = unsafe { std::mem::transmute(start) };
        fill(crate::modern(), table.as_mut_ptr());
        // The library has numbers of its own for its types, from twice `OWN` on.
        let read = names.iter().position(|n| n.0 == "types_read").expect("a library that reads types");
        let read: extern "C" fn(i64, i64) = unsafe { std::mem::transmute(table[read]) };
        read(crate::stay(types), 2);
        names.iter().zip(table).map(|(n, a)| (n.0, n.1, a)).collect()
    })
}
/// The address of one of them, for the runtime itself.
pub fn function(name: &str) -> usize {
    library().iter().find(|s| s.0 == name).unwrap_or_else(|| panic!("the library has no {name}")).2
}
/// `lib!(map_new() -> P)` calls a function of the library.
#[macro_export]
macro_rules! lib {
    ($n:ident($($a:expr => $t:ty),*) -> $r:ty) => {{
        static AT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let f = *AT.get_or_init(|| $crate::loader::function(stringify!($n)));
        let f: extern "C" fn($($t),*) -> $r = unsafe { std::mem::transmute(f) };
        f($($a),*)
    }};
}
