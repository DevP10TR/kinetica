//! Register code -> optimized object code, through LLVM.

use crate::kir::{BinOp, Fun, I, Kind, Mem, Program, UnOp};
use std::fmt::Write;

/// Every function exists twice: for any 64-bit processor of the last 15 years,
/// and for those with AVX2. The program picks one when it starts.
const LEVELS: [&str; 2] = ["x86-64-v2", "x86-64-v3"];

fn name(s: &str, level: usize) -> String {
    let mut o = format!("@\"k{level}_");
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'_' { o.push(b as char) } else { let _ = write!(o, "\\{b:02X}"); }
    }
    o + "\""
}
fn ty(k: Kind) -> &'static str {
    if k == Kind::F { "double" } else { "i64" }
}

/// The program as LLVM's text form.
pub fn ir(p: &Program) -> String {
    let mut o = String::from("target triple = \"x86_64-pc-windows-msvc\"\n");
    for (n, sig, _) in kinrt::symbols() {
        let (a, r) = sig.split_once('>').unwrap();
        let t = |c| if c == 'f' { "double" } else { "i64" };
        let args = a.chars().map(t).collect::<Vec<_>>().join(", ");
        let ret = r.chars().next().map_or("void", t);
        let attr = if n.starts_with("panic") { "cold noreturn nounwind" } else { "nounwind" };
        let _ = writeln!(o, "declare dllimport {ret} @rt_{n}({args}) {attr}");
    }
    for (i, s) in p.lits.iter().enumerate() {
        let w: Vec<String> = kinrt::literal(s).chunks(8).map(|c| format!("i64 {}", i64::from_le_bytes(c.try_into().unwrap()))).collect();
        let _ = writeln!(o, "@lit{i} = private unnamed_addr constant [{} x i64] [{}], align 8", w.len(), w.join(", "));
    }
    for level in 0..LEVELS.len() {
        for f in &p.funs {
            fun(f, p, level, &mut o);
        }
    }
    let _ = writeln!(
        o,
        "define void @kin_entry(i64 %m) nounwind {{\n  %c = icmp ne i64 %m, 0\n  br i1 %c, label %new, label %old\nnew:\n  call fastcc void {}()\n  ret void\nold:\n  call fastcc void {}()\n  ret void\n}}",
        name(&p.entry, 1),
        name(&p.entry, 0)
    );
    for op in ["sadd", "ssub", "smul", "uadd", "usub", "umul"] {
        let _ = writeln!(o, "declare {{i64, i1}} @llvm.{op}.with.overflow.i64(i64, i64)");
    }
    o += "declare double @llvm.sqrt.f64(double)\ndeclare double @llvm.floor.f64(double)\ndeclare double @llvm.fabs.f64(double)\n";
    o += "!0 = !{!\"kinetica\"}\n!1 = !{!\"head\", !0, i64 0}\n!2 = !{!\"elem\", !0, i64 0}\n!3 = !{!\"field\", !0, i64 0}\n!4 = !{!\"var\", !0, i64 0}\n!5 = !{!\"byte\", !0, i64 0}\n";
    o += "!11 = !{!1, !1, i64 0}\n!12 = !{!2, !2, i64 0}\n!13 = !{!3, !3, i64 0}\n!14 = !{!4, !4, i64 0}\n!15 = !{!5, !5, i64 0}\n!20 = !{!\"branch_weights\", i32 1, i32 100000}\n";
    o
}

fn fun(f: &Fun, p: &Program, level: usize, o: &mut String) {
    let ret = f.ret.map_or("void", ty);
    let params: Vec<String> = f.params.iter().enumerate().map(|(i, r)| format!("{} %a{i}", ty(f.regs[*r as usize]))).collect();
    let _ = writeln!(o, "define internal {}{ret} {}({}) nounwind \"no-stack-arg-probe\" \"target-cpu\"=\"{}\" {{\nentry:", if f.outside { "" } else { "fastcc " }, name(&f.name, level), params.join(", "), LEVELS[level]);
    for (i, k) in f.regs.iter().enumerate() {
        let _ = writeln!(o, "  %r{i} = alloca {}", ty(*k));
    }
    for (i, n) in f.slots.iter().enumerate() {
        let _ = writeln!(o, "  %s{i} = alloca [{n} x i64], align 8");
    }
    for (i, r) in f.params.iter().enumerate() {
        let _ = writeln!(o, "  store {} %a{i}, ptr %r{r}", ty(f.regs[*r as usize]));
    }
    o.push_str("  br label %b0\n");
    let mut n = 0;
    for (bi, code) in f.blocks.iter().enumerate() {
        let _ = writeln!(o, "b{bi}:");
        let mut ended = false;
        for i in code {
            let mut t = || {
                n += 1;
                format!("%t{n}")
            };
            macro_rules! w { ($($a:tt)*) => { let _ = writeln!(o, $($a)*); } }
            macro_rules! get { ($r:expr) => {{ let v = t(); w!("  {v} = load {}, ptr %r{}", ty(f.regs[*$r as usize]), $r); v }} }
            macro_rules! put { ($r:expr, $v:expr) => { w!("  store {} {}, ptr %r{}", ty(f.regs[*$r as usize]), $v, $r) } }
            match i {
                I::Int(d, v) => {
                    put!(d, v);
                }
                I::Float(d, v) => {
                    put!(d, format!("0x{:016X}", v.to_bits()));
                }
                I::Lit(d, l) => {
                    debug_assert!(*l < p.lits.len());
                    put!(d, format!("ptrtoint (ptr @lit{l} to i64)"));
                }
                I::Mov(d, s) => {
                    let v = get!(s);
                    put!(d, v);
                }
                I::Bin(op, d, a, b) => {
                    use BinOp::*;
                    let (a, b, v) = (get!(a), get!(b), t());
                    let (s, cmp) = match op {
                        Add => ("add i64", false),
                        Sub => ("sub i64", false),
                        Mul => ("mul i64", false),
                        SDiv => ("sdiv i64", false),
                        UDiv => ("udiv i64", false),
                        SRem => ("srem i64", false),
                        URem => ("urem i64", false),
                        And => ("and i64", false),
                        Or => ("or i64", false),
                        Xor => ("xor i64", false),
                        Shl => ("shl i64", false),
                        AShr => ("ashr i64", false),
                        LShr => ("lshr i64", false),
                        FAdd => ("fadd double", false),
                        FSub => ("fsub double", false),
                        FMul => ("fmul double", false),
                        FDiv => ("fdiv double", false),
                        Eq => ("icmp eq i64", true),
                        Ne => ("icmp ne i64", true),
                        SLt => ("icmp slt i64", true),
                        SLe => ("icmp sle i64", true),
                        ULt => ("icmp ult i64", true),
                        ULe => ("icmp ule i64", true),
                        FEq => ("fcmp oeq double", true),
                        FNe => ("fcmp une double", true),
                        FLt => ("fcmp olt double", true),
                        FLe => ("fcmp ole double", true),
                    };
                    w!("  {v} = {s} {a}, {b}");
                    if cmp {
                        let z = t();
                        w!("  {z} = zext i1 {v} to i64");
                        put!(d, z);
                    } else {
                        put!(d, v);
                    }
                }
                I::Over(op, signed, d, a, b, c) => {
                    let (a, b, r, v, x, z) = (get!(a), get!(b), t(), t(), t(), t());
                    let s = match op {
                        BinOp::Add => "add",
                        BinOp::Sub => "sub",
                        _ => "mul",
                    };
                    let u = if *signed { "s" } else { "u" };
                    w!("  {r} = call {{i64, i1}} @llvm.{u}{s}.with.overflow.i64(i64 {a}, i64 {b})");
                    w!("  {v} = extractvalue {{i64, i1}} {r}, 0\n  {x} = extractvalue {{i64, i1}} {r}, 1\n  {z} = zext i1 {x} to i64");
                    put!(d, v);
                    put!(c, z);
                }
                I::Un(op, d, a) => {
                    let (a, v) = (get!(a), t());
                    let s = match op {
                        UnOp::Sqrt => format!("call double @llvm.sqrt.f64(double {a})"),
                        UnOp::Floor => format!("call double @llvm.floor.f64(double {a})"),
                        UnOp::FAbs => format!("call double @llvm.fabs.f64(double {a})"),
                        UnOp::FNeg => format!("fneg double {a}"),
                        UnOp::I2F => format!("sitofp i64 {a} to double"),
                        UnOp::U2F => format!("uitofp i64 {a} to double"),
                        UnOp::F2I => format!("fptosi double {a} to i64"),
                        UnOp::F2U => format!("fptoui double {a} to i64"),
                        UnOp::FBits => format!("bitcast double {a} to i64"),
                        UnOp::BitsF => format!("bitcast i64 {a} to double"),
                    };
                    w!("  {v} = {s}");
                    put!(d, v);
                }
                I::Load(m, d, b, off) => {
                    let (b, q, a, v) = (get!(b), t(), t(), t());
                    w!("  {q} = inttoptr i64 {b} to ptr\n  {a} = getelementptr i8, ptr {q}, i64 {off}");
                    if *m == Mem::Byte {
                        let z = t();
                        w!("  {v} = load i8, ptr {a}, !tbaa {}\n  {z} = zext i8 {v} to i64", tag(*m));
                        put!(d, z);
                    } else {
                        w!("  {v} = load {}, ptr {a}, align 8, !tbaa {}", ty(f.regs[*d as usize]), tag(*m));
                        put!(d, v);
                    }
                }
                I::Store(m, b, off, s) => {
                    let (b, v, q, a) = (get!(b), get!(s), t(), t());
                    w!("  {q} = inttoptr i64 {b} to ptr\n  {a} = getelementptr i8, ptr {q}, i64 {off}");
                    if *m == Mem::Byte {
                        let z = t();
                        w!("  {z} = trunc i64 {v} to i8\n  store i8 {z}, ptr {a}, !tbaa {}", tag(*m));
                    } else {
                        w!("  store {} {v}, ptr {a}, align 8, !tbaa {}", ty(f.regs[*s as usize]), tag(*m));
                    }
                }
                I::Elem(d, b, x, size) => {
                    let (b, x, q, a, v) = (get!(b), get!(x), t(), t(), t());
                    w!("  {q} = inttoptr i64 {b} to ptr\n  {a} = getelementptr {}, ptr {q}, i64 {x}\n  {v} = ptrtoint ptr {a} to i64", if *size == 1 { "i8" } else { "i64" });
                    put!(d, v);
                }
                I::Slot(d, s) => {
                    let v = t();
                    w!("  {v} = ptrtoint ptr %s{s} to i64");
                    put!(d, v);
                }
                I::Addr(d, n) => {
                    put!(d, format!("ptrtoint (ptr {} to i64)", name(n, level)));
                }
                I::Call(d, _, a) | I::Rt(d, _, a) => {
                    let args: Vec<String> = a.iter().map(|r| format!("{} {}", ty(f.regs[*r as usize]), get!(r))).collect();
                    let callee = match i {
                        I::Call(_, n, _) => name(n, level),
                        I::Rt(_, n, _) => format!("@rt_{n}"),
                        _ => unreachable!(),
                    };
                    let cc = if matches!(i, I::Call(..)) { "fastcc " } else { "" };
                    let args = args.join(", ");
                    // The declared result, even when it is not used.
                    let rt = match i {
                        I::Call(_, n, _) => p.funs.iter().find(|f| f.name == *n).unwrap().ret.map_or("void", ty),
                        _ => d.map_or("void", |d| ty(f.regs[d as usize])),
                    };
                    if let Some(d) = d {
                        let v = t();
                        w!("  {v} = call {cc}{rt} {callee}({args})");
                        put!(d, v);
                    } else {
                        w!("  call {cc}{rt} {callee}({args})");
                    }
                }
                I::CallPtr(d, q, a) => {
                    let args: Vec<String> = a.iter().map(|r| format!("{} {}", ty(f.regs[*r as usize]), get!(r))).collect();
                    let (q, x) = (get!(q), t());
                    let args = args.join(", ");
                    w!("  {x} = inttoptr i64 {q} to ptr");
                    if let Some(d) = d {
                        let v = t();
                        w!("  {v} = call fastcc {} {x}({args})", ty(f.regs[*d as usize]));
                        put!(d, v);
                    } else {
                        w!("  call fastcc void {x}({args})");
                    }
                }
                I::Jmp(b) => {
                    w!("  br label %b{b}");
                    ended = true;
                }
                I::Br(c, a, b, cold) => {
                    let (c, v) = (get!(c), t());
                    w!("  {v} = icmp ne i64 {c}, 0\n  br i1 {v}, label %b{a}, label %b{b}{}", if *cold { ", !prof !20" } else { "" });
                    ended = true;
                }
                I::Ret(None) => {
                    w!("  ret void");
                    ended = true;
                }
                I::Ret(Some(r)) => {
                    let v = get!(r);
                    w!("  ret {ret} {v}");
                    ended = true;
                }
                I::Unreachable => {
                    w!("  unreachable");
                    ended = true;
                }
            }
        }
        if !ended {
            o.push_str("  unreachable\n");
        }
    }
    o.push_str("}\n");
}

fn tag(m: Mem) -> &'static str {
    match m {
        Mem::Head => "!11",
        Mem::Elem => "!12",
        Mem::Field => "!13",
        Mem::Var => "!14",
        Mem::Byte => "!15",
    }
}

#[cfg(not(llvm))]
pub fn object(_: &str) -> Result<Vec<u8>, String> {
    Err("this kin was built without LLVM, so it can only `run`".into())
}

#[cfg(llvm)]
pub fn object(ir: &str) -> Result<Vec<u8>, String> {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::ptr::null_mut;
    type V = *mut c_void;
    unsafe extern "C" {
        fn LLVMInitializeX86TargetInfo();
        fn LLVMInitializeX86Target();
        fn LLVMInitializeX86TargetMC();
        fn LLVMInitializeX86AsmPrinter();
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
        // Aggressive optimization, position independent, small code model.
        let tm = LLVMCreateTargetMachine(t, triple, c"x86-64-v2".as_ptr(), c"".as_ptr(), 3, 2, 3);
        let e = LLVMRunPasses(m, c"default<O3>".as_ptr(), tm, LLVMCreatePassBuilderOptions());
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
