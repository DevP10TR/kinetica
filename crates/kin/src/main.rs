//! kin.exe: what holds Cranelift and LLVM. Everything else is written in Kinetica: the compiler
//! (folder `compiler`), what the command `kin` does (folder `commands`) and what programs run on
//! (folder `library`). They are ready machine code, which is put into memory here and begins.

mod jit;
mod llvm;

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Made with `kin parts library library/all.kin library/kin.library`; how it is packed says
/// `commands/image.kin`.
const LIBRARY: &[u8] = include_bytes!("../../../library/kin.library");
/// The compiler and the commands: `kin parts seed compiler/seed.kin compiler/kin.seed`.
const SEED: &[u8] = include_bytes!("../../../compiler/kin.seed");
/// The guide and other texts: `kin parts texts compiler/kin.texts`.
const TEXTS: &[u8] = include_bytes!("../../../compiler/kin.texts");

unsafe extern "system" {
    fn VirtualAlloc(at: *mut u8, size: usize, how: u32, access: u32) -> *mut u8;
    fn VirtualProtect(at: *mut u8, size: usize, access: u32, old: *mut u32) -> i32;
    fn GetModuleHandleA(name: *const u8) -> *mut u8;
    fn GetProcAddress(file: *mut u8, name: *const u8) -> usize;
}

/// Where the library is entered: 3 a thread begins or ends, 4 kin.exe begins.
static LIBRARY_AT: AtomicUsize = AtomicUsize::new(0);
fn enter(what: usize, with: usize) {
    let at = LIBRARY_AT.load(Relaxed);
    if at != 0 {
        let f: extern "C" fn(usize, usize) = unsafe { std::mem::transmute(at) };
        f(what, with);
    }
}

/// Windows calls it for every thread, also for those that it starts itself.
unsafe extern "system" fn thread_changes(_: usize, why: u32, _: usize) {
    if why != 0 {
        enter(3, why as usize);
    }
}
#[used]
#[unsafe(link_section = ".CRT$XLA5")]
static THREAD_CHANGES: unsafe extern "system" fn(usize, u32, usize) = thread_changes;

fn main() {
    let at = |b: &[u8]| (b.as_ptr() as usize, b.len());
    let (s, t, l) = (at(SEED), at(TEXTS), at(LIBRARY));
    let given = [s.0, s.1, t.0, t.1, l.0, l.1, jit::code as *const () as usize, llvm::object as *const () as usize];
    // On Linux the library is there already: `library/engine.kin` has begun this program.
    let there = unsafe { GetProcAddress(GetModuleHandleA(c"kernel32.dll".as_ptr().cast()), c"kin_commands".as_ptr().cast()) };
    if there != 0 {
        let f: extern "C" fn(usize) = unsafe { std::mem::transmute(there) };
        return f(given.as_ptr() as usize);
    }
    let word = |i: usize| u32::from_le_bytes(LIBRARY[4 * i..4 * i + 4].try_into().unwrap()) as usize;
    let (names, table, count) = (&LIBRARY[word(3)..word(3) + word(4)], word(5), word(6));
    unsafe {
        let base = VirtualAlloc(std::ptr::null_mut(), table + 8 * count + word(9), 0x3000, 0x04);
        assert!(!base.is_null(), "no memory");
        std::ptr::copy_nonoverlapping(LIBRARY.as_ptr(), base, LIBRARY.len());
        // Only what Windows has loaded for every program; the library looks for the rest.
        for (i, n) in names.split(|b| *b == b'\n').skip(1).enumerate() {
            let n = std::str::from_utf8(n).unwrap();
            if let Some((file @ ("kernel32.dll" | "ntdll.dll"), n)) = n.split_once('!') {
                let f = GetProcAddress(GetModuleHandleA(format!("{file}\0").as_ptr()), format!("{n}\0").as_ptr());
                (base.add(table + 8 * i) as *mut usize).write(f);
            }
        }
        // From now on the code can run, but nothing can change it.
        VirtualProtect(base, table, 0x20, &mut 0);
        LIBRARY_AT.store(base as usize + word(0), Relaxed);
    }
    enter(3, 1);
    enter(4, given.as_ptr() as usize);
}

/// The letters that Kinetica gives.
unsafe fn text<'a>(p: *const u8, n: usize) -> &'a str {
    unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(p, n)) }
}
