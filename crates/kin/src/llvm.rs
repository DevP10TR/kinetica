//! LLVM text, which the compiler in Kinetica writes -> optimized object code.

/// Gives the object file, or why there is none; then the result is 1. It stays in memory.
pub extern "C" fn object(p: *const u8, n: usize, out: *mut usize) -> i64 {
    let r = make(unsafe { crate::text(p, n) });
    let bad = r.is_err() as i64;
    let b = r.unwrap_or_else(|e| e.into_bytes()).leak();
    unsafe {
        out.write(b.as_ptr() as usize);
        out.add(1).write(b.len());
    }
    bad
}

#[cfg(not(llvm))]
fn make(_: &str) -> Result<Vec<u8>, String> {
    Err("this kin was built without LLVM, so it can only `run`".into())
}

#[cfg(llvm)]
fn make(ir: &str) -> Result<Vec<u8>, String> {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::ptr::null_mut;
    type V = *mut c_void;
    unsafe extern "C" {
        fn LLVMInitializeX86TargetInfo();
        fn LLVMInitializeX86Target();
        fn LLVMInitializeX86TargetMC();
        fn LLVMInitializeX86AsmPrinter();
        fn LLVMInitializeX86AsmParser();
        fn LLVMContextCreate() -> V;
        fn LLVMCreateMemoryBufferWithMemoryRangeCopy(p: *const c_char, n: usize, name: *const c_char) -> V;
        fn LLVMParseIRInContext(c: V, b: V, m: *mut V, e: *mut *mut c_char) -> c_int;
        fn LLVMGetTargetFromTriple(t: *const c_char, o: *mut V, e: *mut *mut c_char) -> c_int;
        fn LLVMCreateTargetMachine(t: V, tr: *const c_char, cpu: *const c_char, f: *const c_char, l: c_int, r: c_int, m: c_int) -> V;
        fn LLVMCreatePassBuilderOptions() -> V;
        fn LLVMRunPasses(m: V, p: *const c_char, tm: V, o: V) -> V;
        fn LLVMGetErrorMessage(e: V) -> *mut c_char;
        fn LLVMTargetMachineEmitToMemoryBuffer(tm: V, m: V, kind: c_int, e: *mut *mut c_char, o: *mut V) -> c_int;
        fn LLVMGetBufferStart(b: V) -> *const u8;
        fn LLVMGetBufferSize(b: V) -> usize;
    }
    let text = |p: *mut c_char| unsafe { if p.is_null() { "LLVM failed".into() } else { CStr::from_ptr(p).to_string_lossy().into_owned() } };
    unsafe {
        LLVMInitializeX86TargetInfo();
        LLVMInitializeX86Target();
        LLVMInitializeX86TargetMC();
        LLVMInitializeX86AsmPrinter();
        LLVMInitializeX86AsmParser();
        let mut err = null_mut();
        let src = CString::new(ir).unwrap();
        let buf = LLVMCreateMemoryBufferWithMemoryRangeCopy(src.as_ptr(), ir.len(), c"kin".as_ptr());
        let mut m = null_mut();
        if LLVMParseIRInContext(LLVMContextCreate(), buf, &mut m, &mut err) != 0 {
            return Err(text(err));
        }
        let triple = c"x86_64-pc-windows-msvc".as_ptr();
        let mut t = null_mut();
        if LLVMGetTargetFromTriple(triple, &mut t, &mut err) != 0 {
            return Err(text(err));
        }
        // The second round keeps in registers what the first one, by unrolling loops, showed to be
        // the same place at every turn, and puts equal steps side by side.
        const PASSES: &std::ffi::CStr = c"default<O3>,function(loop-mssa(licm),sroa,gvn,instcombine,slp-vectorizer,instcombine)";
        // Aggressive optimization, position independent, small code model.
        let tm = LLVMCreateTargetMachine(t, triple, c"x86-64-v2".as_ptr(), c"".as_ptr(), 3, 2, 3);
        let e = LLVMRunPasses(m, PASSES.as_ptr(), tm, LLVMCreatePassBuilderOptions());
        if !e.is_null() {
            return Err(text(LLVMGetErrorMessage(e)));
        }
        let mut out = null_mut();
        if LLVMTargetMachineEmitToMemoryBuffer(tm, m, 1, &mut err, &mut out) != 0 {
            return Err(text(err));
        }
        Ok(std::slice::from_raw_parts(LLVMGetBufferStart(out), LLVMGetBufferSize(out)).to_vec())
    }
}

/// LLVM's support library refers to zlib and zstd for compressed debug data,
/// which Kinetica never produces. If that ever changes, stop loudly.
#[cfg(llvm)]
mod unused {
    macro_rules! stop { ($($n:ident)*) => { $(
        #[unsafe(no_mangle)]
        extern "C" fn $n() {
            eprintln!(concat!("internal error: LLVM called ", stringify!($n)));
            std::process::abort();
        }
    )* } }
    stop! { compressBound compress2 uncompress ZSTD_createCCtx ZSTD_CCtx_setParameter ZSTD_isError ZSTD_compressBound
    ZSTD_compress2 ZSTD_freeCCtx ZSTD_decompress ZSTD_getErrorName }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn crc32(crc: u32, p: *const u8, n: u32) -> u32 {
        if p.is_null() {
            return 0;
        }
        let mut c = !crc;
        for b in unsafe { std::slice::from_raw_parts(p, n as usize) } {
            c ^= *b as u32;
            for _ in 0..8 {
                c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
            }
        }
        !c
    }
}
