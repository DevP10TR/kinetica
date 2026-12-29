//! Register code -> machine code in memory, through Cranelift. Starts fast.

use crate::kir::{BinOp, Fun, I, Kind, Mem, Program, R, UnOp};
use cranelift::codegen::ir::{BlockArg, FuncRef, StackSlot};
use cranelift::prelude::*;
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module};
use std::collections::HashMap;

fn ty(k: Kind) -> Type {
    if k == Kind::F { types::F64 } else { types::I64 }
}

/// Compiles the program and returns where each of its functions begins.
/// The code stays in memory for the life of the process.
pub fn compile(p: &Program) -> HashMap<String, usize> {
    let mut flags = settings::builder();
    flags.set("opt_level", "speed").unwrap();
    flags.set("use_colocated_libcalls", "false").unwrap();
    flags.set("is_pic", "false").unwrap();
    // Large frames touch every page, so that the guard page is never skipped.
    flags.set("enable_probestack", "true").unwrap();
    flags.set("probestack_strategy", "inline").unwrap();
    let isa = cranelift_native::builder().unwrap().finish(settings::Flags::new(flags)).unwrap();
    let mut jb = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    // Only what the program calls.
    let used: std::collections::HashSet<&str> = p.funs.iter().flat_map(|f| f.blocks.iter().flatten()).filter_map(|i| if let I::Rt(_, n, _) = i { Some(*n) } else { None }).collect();
    let syms: Vec<kinrt::Symbol> = used.iter().map(|n| kinrt::symbols()[n]).collect();
    for (n, _, a) in &syms {
        jb.symbol(format!("rt_{n}"), *a as *const u8);
    }
    let mut m = JITModule::new(jb);
    let mut rt: HashMap<&str, FuncId> = HashMap::new();
    for (n, sig, _) in &syms {
        let mut s = m.make_signature();
        let (a, r) = sig.split_once('>').unwrap();
        let t = |c| if c == 'f' { types::F64 } else { types::I64 };
        s.params.extend(a.chars().map(|c| AbiParam::new(t(c))));
        s.returns.extend(r.chars().map(|c| AbiParam::new(t(c))));
        rt.insert(n, m.declare_function(&format!("rt_{n}"), Linkage::Import, &s).unwrap());
    }
    let lits: Vec<i64> = p
        .lits
        .iter()
        .map(|s| {
            // Copied into words so that the count and length are aligned.
            let w: Vec<u64> = kinrt::literal(s).chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
            Box::leak(w.into_boxed_slice()).as_ptr() as i64
        })
        .collect();
    let mut ids = HashMap::new();
    for f in &p.funs {
        let mut s = m.make_signature();
        s.params.extend(f.params.iter().map(|r| AbiParam::new(ty(f.regs[*r as usize]))));
        s.returns.extend(f.ret.map(|k| AbiParam::new(ty(k))));
        ids.insert(f.name.as_str(), (m.declare_function(&f.name, Linkage::Local, &s).unwrap(), s));
    }
    let mut fbc = FunctionBuilderContext::new();
    let mut ctx = m.make_context();
    for f in &p.funs {
        ctx.func.signature = ids[f.name.as_str()].1.clone();
        let b = FunctionBuilder::new(&mut ctx.func, &mut fbc);
        body(f, b, &mut m, &rt, &ids, &lits);
        if std::env::var_os("KIN_DUMP").is_some() {
            eprintln!("{}\n{}", f.name, ctx.func.display());
        }
        m.define_function(ids[f.name.as_str()].0, &mut ctx).unwrap_or_else(|e| panic!("{}: {e:?}", f.name));
        m.clear_context(&mut ctx);
    }
    m.finalize_definitions().unwrap();
    let a = ids.iter().map(|(n, f)| (n.to_string(), m.get_finalized_function(f.0) as usize)).collect();
    std::mem::forget(m);
    a
}

fn body(
    f: &Fun,
    mut b: FunctionBuilder,
    m: &mut JITModule,
    rt: &HashMap<&str, FuncId>,
    ids: &HashMap<&str, (FuncId, Signature)>,
    lits: &[i64],
) {
    let vars: Vec<Variable> = f.regs.iter().map(|k| b.declare_var(ty(*k))).collect();
    let slots: Vec<StackSlot> = f
        .slots
        .iter()
        .map(|n| b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, *n as u32 * 8, 3)))
        .collect();
    let blocks: Vec<Block> = f.blocks.iter().map(|_| b.create_block()).collect();
    let mut refs: HashMap<FuncId, FuncRef> = HashMap::new();
    let none: [BlockArg; 0] = [];
    let mem = MemFlagsData::trusted();
    // It may stand at an odd address.
    let any = MemFlagsData::new();
    for (n, code) in f.blocks.iter().enumerate() {
        b.switch_to_block(blocks[n]);
        if n == 0 {
            b.append_block_params_for_function_params(blocks[0]);
            for (i, r) in f.params.iter().enumerate() {
                let v = b.block_params(blocks[0])[i];
                b.def_var(vars[*r as usize], v);
            }
        }
        let mut ended = false;
        for i in code {
            let u = |b: &mut FunctionBuilder, r: &R| b.use_var(vars[*r as usize]);
            match i {
                I::Int(d, v) => {
                    let v = b.ins().iconst(types::I64, *v);
                    b.def_var(vars[*d as usize], v);
                }
                I::Float(d, v) => {
                    let v = b.ins().f64const(*v);
                    b.def_var(vars[*d as usize], v);
                }
                I::Lit(d, n) => {
                    let v = b.ins().iconst(types::I64, lits[*n]);
                    b.def_var(vars[*d as usize], v);
                }
                I::Mov(d, s) => {
                    let v = u(&mut b, s);
                    b.def_var(vars[*d as usize], v);
                }
                I::Bin(op, d, x, y) => {
                    let (x, y) = (u(&mut b, x), u(&mut b, y));
                    let v = bin(&mut b, *op, x, y);
                    b.def_var(vars[*d as usize], v);
                }
                I::Over(op, signed, d, x, y, c) => {
                    let (x, y) = (u(&mut b, x), u(&mut b, y));
                    let i = b.ins();
                    let (v, o) = match (op, signed) {
                        (BinOp::Add, true) => i.sadd_overflow(x, y),
                        (BinOp::Sub, true) => i.ssub_overflow(x, y),
                        (_, true) => i.smul_overflow(x, y),
                        (BinOp::Add, _) => i.uadd_overflow(x, y),
                        (BinOp::Sub, _) => i.usub_overflow(x, y),
                        _ => i.umul_overflow(x, y),
                    };
                    let o = b.ins().uextend(types::I64, o);
                    b.def_var(vars[*d as usize], v);
                    b.def_var(vars[*c as usize], o);
                }
                I::Un(op, d, x) => {
                    let x = u(&mut b, x);
                    let i = b.ins();
                    let v = match op {
                        UnOp::Sqrt => i.sqrt(x),
                        UnOp::Floor => i.floor(x),
                        UnOp::FAbs => i.fabs(x),
                        UnOp::FNeg => i.fneg(x),
                        UnOp::I2F => i.fcvt_from_sint(types::F64, x),
                        UnOp::U2F => i.fcvt_from_uint(types::F64, x),
                        UnOp::F2I => i.fcvt_to_sint_sat(types::I64, x),
                        UnOp::F2U => i.fcvt_to_uint_sat(types::I64, x),
                        UnOp::FBits => i.bitcast(types::I64, MemFlagsData::new(), x),
                        UnOp::BitsF => i.bitcast(types::F64, MemFlagsData::new(), x),
                    };
                    b.def_var(vars[*d as usize], v);
                }
                I::Load(m, d, p, off) => {
                    let p = u(&mut b, p);
                    let v = match m {
                        Mem::Byte | Mem::Raw1 => b.ins().uload8(types::I64, mem, p, *off),
                        Mem::Raw2 => b.ins().uload16(types::I64, any, p, *off),
                        Mem::Raw4 => b.ins().uload32(any, p, *off),
                        Mem::RawF => {
                            let v = b.ins().load(types::F32, any, p, *off);
                            b.ins().fpromote(types::F64, v)
                        }
                        Mem::Raw => b.ins().load(ty(f.regs[*d as usize]), any, p, *off),
                        _ => b.ins().load(ty(f.regs[*d as usize]), mem, p, *off),
                    };
                    b.def_var(vars[*d as usize], v);
                }
                I::Store(m, p, off, v) => {
                    let (p, v) = (u(&mut b, p), u(&mut b, v));
                    match m {
                        Mem::Byte | Mem::Raw1 => b.ins().istore8(mem, v, p, *off),
                        Mem::Raw2 => b.ins().istore16(any, v, p, *off),
                        Mem::Raw4 => b.ins().istore32(any, v, p, *off),
                        Mem::RawF => {
                            let v = b.ins().fdemote(types::F32, v);
                            b.ins().store(any, v, p, *off)
                        }
                        Mem::Raw => b.ins().store(any, v, p, *off),
                        _ => b.ins().store(mem, v, p, *off),
                    };
                }
                I::Elem(d, p, i, size) => {
                    let (p, i) = (u(&mut b, p), u(&mut b, i));
                    let three = b.ins().iconst(types::I64, if *size == 1 { 0 } else { 3 });
                    let o = b.ins().ishl(i, three);
                    let v = b.ins().iadd(p, o);
                    b.def_var(vars[*d as usize], v);
                }
                I::Slot(d, s) => {
                    let v = b.ins().stack_addr(types::I64, slots[*s], 0);
                    b.def_var(vars[*d as usize], v);
                }
                I::Addr(d, n) => {
                    let id = ids[n.as_str()].0;
                    let fr = *refs.entry(id).or_insert_with(|| m.declare_func_in_func(id, b.func));
                    let v = b.ins().func_addr(types::I64, fr);
                    b.def_var(vars[*d as usize], v);
                }
                I::Call(d, _, a) | I::Rt(d, _, a) => {
                    let id = match i {
                        I::Call(_, n, _) => ids[n.as_str()].0,
                        I::Rt(_, n, _) => rt[n],
                        _ => unreachable!(),
                    };
                    let fr = *refs.entry(id).or_insert_with(|| m.declare_func_in_func(id, b.func));
                    let a: Vec<Value> = a.iter().map(|r| u(&mut b, r)).collect();
                    let c = b.ins().call(fr, &a);
                    if let Some(d) = d {
                        let v = b.inst_results(c)[0];
                        b.def_var(vars[*d as usize], v);
                    }
                }
                I::CallPtr(d, p, a) => {
                    let mut s = m.make_signature();
                    s.params.extend(a.iter().map(|r| AbiParam::new(ty(f.regs[*r as usize]))));
                    s.returns.extend(d.map(|d| AbiParam::new(ty(f.regs[d as usize]))));
                    let s = b.import_signature(s);
                    let p = u(&mut b, p);
                    let a: Vec<Value> = a.iter().map(|r| u(&mut b, r)).collect();
                    let c = b.ins().call_indirect(s, p, &a);
                    if let Some(d) = d {
                        let v = b.inst_results(c)[0];
                        b.def_var(vars[*d as usize], v);
                    }
                }
                I::Jmp(t) => {
                    b.ins().jump(blocks[*t as usize], &none);
                    ended = true;
                }
                I::Br(c, t, e, cold) => {
                    let c = u(&mut b, c);
                    if *cold {
                        b.set_cold_block(blocks[*t as usize]);
                    }
                    b.ins().brif(c, blocks[*t as usize], &none, blocks[*e as usize], &none);
                    ended = true;
                }
                I::Ret(r) => {
                    let v: Vec<Value> = r.iter().map(|r| u(&mut b, r)).collect();
                    b.ins().return_(&v);
                    ended = true;
                }
                I::Unreachable => {
                    b.ins().trap(TrapCode::unwrap_user(1));
                    ended = true;
                }
            }
        }
        if !ended {
            b.ins().trap(TrapCode::unwrap_user(2));
        }
    }
    b.seal_all_blocks();
    let cfg = m.target_config();
    b.finalize(cfg);
}

fn bin(b: &mut FunctionBuilder, op: BinOp, x: Value, y: Value) -> Value {
    use BinOp::*;
    let i = match op {
        Add => return b.ins().iadd(x, y),
        Sub => return b.ins().isub(x, y),
        Mul => return b.ins().imul(x, y),
        High => return b.ins().umulhi(x, y),
        SDiv => return b.ins().sdiv(x, y),
        UDiv => return b.ins().udiv(x, y),
        SRem => return b.ins().srem(x, y),
        URem => return b.ins().urem(x, y),
        And => return b.ins().band(x, y),
        Or => return b.ins().bor(x, y),
        Xor => return b.ins().bxor(x, y),
        Shl => return b.ins().ishl(x, y),
        AShr => return b.ins().sshr(x, y),
        LShr => return b.ins().ushr(x, y),
        FAdd => return b.ins().fadd(x, y),
        FSub => return b.ins().fsub(x, y),
        FMul => return b.ins().fmul(x, y),
        FDiv => return b.ins().fdiv(x, y),
        FEq => b.ins().fcmp(FloatCC::Equal, x, y),
        FNe => b.ins().fcmp(FloatCC::NotEqual, x, y),
        FLt => b.ins().fcmp(FloatCC::LessThan, x, y),
        FLe => b.ins().fcmp(FloatCC::LessThanOrEqual, x, y),
        Eq => b.ins().icmp(IntCC::Equal, x, y),
        Ne => b.ins().icmp(IntCC::NotEqual, x, y),
        SLt => b.ins().icmp(IntCC::SignedLessThan, x, y),
        SLe => b.ins().icmp(IntCC::SignedLessThanOrEqual, x, y),
        ULt => b.ins().icmp(IntCC::UnsignedLessThan, x, y),
        ULe => b.ins().icmp(IntCC::UnsignedLessThanOrEqual, x, y),
    };
    b.ins().uextend(types::I64, i)
}
