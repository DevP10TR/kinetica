//! Where the variables of the library stand, and the few steps that it cannot write itself.

use crate::*;

unsafe extern "system" {
    fn GetProcessHeap() -> usize;
    fn HeapAlloc(heap: usize, how: u32, size: usize) -> *mut u8;
    fn HeapFree(heap: usize, how: u32, p: *mut u8) -> i32;
}

/// Variables of the library, all 0 at the start: one place for all threads, and one for each.
/// `library/base.kin` says what stands where.
pub extern "C" fn mem_shared() -> i64 {
    static ALL: [std::sync::atomic::AtomicI64; 512] = [const { std::sync::atomic::AtomicI64::new(0) }; 512];
    ALL.as_ptr() as i64
}
/// One of them.
pub fn shared(at: i64) -> &'static std::sync::atomic::AtomicI64 {
    unsafe { &*((mem_shared() + at) as *const std::sync::atomic::AtomicI64) }
}
pub extern "C" fn mem_thread() -> i64 {
    unsafe { TlsGetValue(SLOT.load(Relaxed)) }
}

// Every thread, also one that Windows starts, gets a block for the variables of the library. Its
// address stands in a slot at a fixed place of what Windows keeps about a thread (gs:0x1480 and on),
// so that compiled code needs one instruction for it.
unsafe extern "system" {
    fn TlsAlloc() -> u32;
    fn TlsGetValue(i: u32) -> i64;
    fn TlsSetValue(i: u32, v: i64) -> i32;
}
const BLOCK: usize = 2048;
static SLOT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
unsafe extern "system" fn thread_changes(_: usize, why: u32, _: usize) {
    unsafe {
        if why == 1 {
            let i = TlsAlloc();
            // The first 64 slots stand there.
            assert!(i < 64);
            SLOT.store(i, Relaxed);
        }
        let i = SLOT.load(Relaxed);
        match why {
            1 | 2 => drop(TlsSetValue(i, HeapAlloc(GetProcessHeap(), 8, BLOCK) as i64)),
            3 => {
                let p = TlsGetValue(i);
                TlsSetValue(i, 0);
                HeapFree(GetProcessHeap(), 0, p as *mut u8);
            }
            _ => {}
        }
    }
}
#[used]
#[unsafe(link_section = ".CRT$XLA5")]
static THREAD_CHANGES: unsafe extern "system" fn(usize, u32, usize) = thread_changes;
/// Where the slot stands.
pub fn slot() -> usize {
    0x1480 + 8 * SLOT.load(Relaxed) as usize
}

/// Calls a function of the program at an address. LLVM does it without this one.
pub extern "C" fn mem_call(f: extern "C" fn(i64, i64, i64), a: i64, b: i64, c: i64) {
    f(a, b, c)
}

// LLVM writes these itself.
pub extern "C" fn mem_copy(to: *mut u8, from: *const u8, n: i64) {
    unsafe { std::ptr::copy_nonoverlapping(from, to, n as usize) }
}
pub extern "C" fn mem_move(to: *mut u8, from: *const u8, n: i64) {
    unsafe { std::ptr::copy(from, to, n as usize) }
}
pub extern "C" fn mem_fill(to: *mut u8, v: i64, n: i64) {
    unsafe { std::ptr::write_bytes(to, v as u8, n as usize) }
}
pub extern "C" fn mem_compare(a: *const u8, b: *const u8, n: i64) -> i64 {
    unsafe { std::slice::from_raw_parts(a, n as usize).cmp(std::slice::from_raw_parts(b, n as usize)) as i64 }
}
/// Tells those who run a part of a program about its error: 0 the compiler, 1 the shell or a test.
/// Gives whether somebody listens.
pub extern "C" fn mem_broke(t: P, who: i64) -> i64 {
    let t = unsafe { st(t) };
    if who == 0 {
        return host::broke(t) as i64;
    }
    let h = HOOK.lock().unwrap();
    if let Some(h) = &*h {
        h(t.into());
    }
    h.is_some() as i64
}
