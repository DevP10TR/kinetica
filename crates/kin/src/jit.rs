//! Register code, which the compiler in Kinetica writes -> machine code in memory, through
//! Cranelift. Starts fast. One line is one instruction; `compiler/code.kin` writes them.

use cranelift::codegen::ir::{BlockArg, FuncRef, Inst, StackSlot};
use cranelift::prelude::*;
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module};
use std::collections::HashMap;
use std::sync::Mutex;

type Places = HashMap<String, usize>;

/// Where the function `entry` of the program begins, or 0. `names` and `table` are the functions
/// of the library. The tests of a file come one after another with the same code, which is made
/// only once; it stays in memory.
pub extern "C" fn code(p: *const u8, n: usize, names: *const u8, names_n: usize, table: *const usize, entry: *const u8, entry_n: usize) -> usize {
    static LAST: Mutex<Option<(String, Places)>> = Mutex::new(None);
    let (code, names, entry) = unsafe { (crate::text(p, n), crate::text(names, names_n), crate::text(entry, entry_n)) };
    let mut last = LAST.lock().unwrap();
    if last.as_ref().is_none_or(|l| l.0 != code) {
        let known = names.split('\t').enumerate().filter_map(|(i, s)| s.split_once(' ').map(|s| (s.0, (s.1, unsafe { *table.add(i) })))).collect();
        *last = compile(code, &known).map(|c| (code.into(), c));
    }
    last.as_ref().and_then(|l| l.1.get(entry).copied()).unwrap_or(0)
}

fn kind(c: char) -> Type {
    if c == 'f' { types::F64 } else { types::I64 }
}

/// A function as it stands in the text.
#[derive(Default)]
struct Fun<'a> {
    name: &'a str,
    gives: &'a str,
    regs: Vec<Type>,
    params: Vec<usize>,
    slots: Vec<u32>,
    blocks: Vec<Vec<&'a str>>,
}

fn numbers<T: std::str::FromStr>(s: &str) -> Option<Vec<T>> {
    s.split_ascii_whitespace().map(|x| x.parse().ok()).collect()
}

fn compile(code: &str, known: &HashMap<&str, (&str, usize)>) -> Option<Places> {
    // ---- read ----
    let mut funs: Vec<Fun> = vec![];
    let mut lits: Vec<i64> = vec![];
    // Only what the program calls.
    let mut used: HashMap<&str, (&str, usize)> = HashMap::new();
    for l in code.lines() {
        let (w, rest) = l.split_once(' ').unwrap_or((l, ""));
        match w {
            "text" => lits.push(literal(rest)?),
            "fun" => {
                let mut v = rest.splitn(3, ' ');
                let gives = v.next()?;
                v.next()?;
                funs.push(Fun { gives: if gives == "-" { "" } else { gives }, name: v.next()?, ..Default::default() });
            }
            "regs" => funs.last_mut()?.regs = rest.chars().map(kind).collect(),
            "params" => funs.last_mut()?.params = numbers(rest)?,
            "slots" => funs.last_mut()?.slots = numbers(rest)?,
            "block" => funs.last_mut()?.blocks.push(vec![]),
            _ => {
                if w == "rt" {
                    let n = rest.split_once(" : ")?.1;
                    used.insert(n, *known.get(n)?);
                }
                funs.last_mut()?.blocks.last_mut()?.push(l);
            }
        }
    }

    // ---- what the code can call ----
    let mut flags = settings::builder();
    flags.set("opt_level", "speed").unwrap();
    flags.set("use_colocated_libcalls", "false").unwrap();
    flags.set("is_pic", "false").unwrap();
    // Large frames touch every page, so that the guard page is never skipped.
    flags.set("enable_probestack", "true").unwrap();
    flags.set("probestack_strategy", "inline").unwrap();
    let isa = cranelift_native::builder().unwrap().finish(settings::Flags::new(flags)).unwrap();
    let mut jb = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    for (n, (_, at)) in &used {
        jb.symbol(format!("rt_{n}"), *at as *const u8);
    }
    let mut m = JITModule::new(jb);
    let mut outside = HashMap::new();
    for (n, (sig, _)) in &used {
        let mut s = m.make_signature();
        let (a, r) = sig.split_once('>')?;
        s.params.extend(a.chars().map(|c| AbiParam::new(kind(c))));
        s.returns.extend(r.chars().map(|c| AbiParam::new(kind(c))));
        outside.insert(*n, m.declare_function(&format!("rt_{n}"), Linkage::Import, &s).unwrap());
    }
    let mut own = HashMap::new();
    for f in &funs {
        let mut s = m.make_signature();
        s.params.extend(f.params.iter().map(|r| AbiParam::new(f.regs[*r])));
        s.returns.extend(f.gives.chars().map(|c| AbiParam::new(kind(c))));
        own.insert(f.name, (m.declare_function(f.name, Linkage::Local, &s).unwrap(), s));
    }

    // ---- write ----
    let mut fbc = FunctionBuilderContext::new();
    let mut ctx = m.make_context();
    for f in &funs {
        ctx.func.signature = own[f.name].1.clone();
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut fbc);
        let mut w = Writer {
            vars: f.regs.iter().map(|k| b.declare_var(*k)).collect(),
            slots: f.slots.iter().map(|n| b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, *n * 8, 3))).collect(),
            blocks: f.blocks.iter().map(|_| b.create_block()).collect(),
            refs: HashMap::new(),
            f,
            b,
            m: &mut m,
            outside: &outside,
            own: &own,
            lits: &lits,
        };
        for (n, lines) in f.blocks.iter().enumerate() {
            let block = w.blocks[n];
            w.b.switch_to_block(block);
            if n == 0 {
                w.b.append_block_params_for_function_params(block);
                for (i, r) in f.params.iter().enumerate() {
                    let v = w.b.block_params(block)[i];
                    w.b.def_var(w.vars[*r], v);
                }
            }
            let mut ended = false;
            for l in lines {
                ended |= w.instruction(l)?;
            }
            if !ended {
                w.b.ins().trap(TrapCode::unwrap_user(2));
            }
        }
        w.b.seal_all_blocks();
        let config = w.m.target_config();
        w.b.finalize(config);
        if std::env::var_os("KIN_DUMP").is_some() {
            eprintln!("{}\n{}", f.name, ctx.func.display());
        }
        m.define_function(own[f.name].0, &mut ctx).unwrap_or_else(|e| panic!("{}: {e:?}", f.name));
        m.clear_context(&mut ctx);
    }
    m.finalize_definitions().unwrap();
    let places = own.iter().map(|(n, f)| (n.to_string(), m.get_finalized_function(f.0) as usize)).collect();
    std::mem::forget(m);
    Some(places)
}

/// A text of the program as the library keeps it: a count that never changes, the length, the letters.
fn literal(s: &str) -> Option<i64> {
    let mut o = String::with_capacity(s.len());
    let mut it = s.strip_prefix('"')?.strip_suffix('"')?.chars();
    while let Some(c) = it.next() {
        o.push(match c {
            '\\' => match it.next()? {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                's' => '\x01',
                'f' => '\x02',
                c => c,
            },
            c => c,
        });
    }
    let mut w = vec![1 << 63, o.len() as u64];
    let mut b = o.into_bytes();
    b.resize(b.len().next_multiple_of(8), 0);
    w.extend(b.chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())));
    Some(w.leak().as_ptr() as i64)
}

struct Writer<'a, 'b> {
    f: &'a Fun<'a>,
    b: FunctionBuilder<'b>,
    m: &'a mut JITModule,
    vars: Vec<Variable>,
    slots: Vec<StackSlot>,
    blocks: Vec<Block>,
    refs: HashMap<FuncId, FuncRef>,
    outside: &'a HashMap<&'a str, FuncId>,
    own: &'a HashMap<&'a str, (FuncId, Signature)>,
    lits: &'a [i64],
}

impl Writer<'_, '_> {
    fn get(&mut self, r: &str) -> Option<Value> {
        let v = *self.vars.get(r.parse::<usize>().ok()?)?;
        Some(self.b.use_var(v))
    }
    fn set(&mut self, r: &str, v: Value) -> Option<()> {
        let to = *self.vars.get(r.parse::<usize>().ok()?)?;
        self.b.def_var(to, v);
        Some(())
    }
    fn all(&mut self, v: &[&str]) -> Option<Vec<Value>> {
        v.iter().map(|r| self.get(r)).collect()
    }
    fn block(&self, n: &str) -> Option<Block> {
        self.blocks.get(n.parse::<usize>().ok()?).copied()
    }
    fn reference(&mut self, id: FuncId) -> FuncRef {
        let (m, f) = (&mut self.m, &mut self.b.func);
        *self.refs.entry(id).or_insert_with(|| m.declare_func_in_func(id, f))
    }
    fn gives(&mut self, call: Inst, to: &str) -> Option<()> {
        if to == "-" {
            return Some(());
        }
        let v = *self.b.inst_results(call).first()?;
        self.set(to, v)
    }

    /// Whether it ends the block; none when it cannot be read.
    fn instruction(&mut self, l: &str) -> Option<bool> {
        let none: [BlockArg; 0] = [];
        // What comes after ` : ` is a name, which can have spaces.
        let (nums, name) = l.split_once(" : ").unwrap_or((l, ""));
        let v: Vec<&str> = nums.split(' ').filter(|x| !x.is_empty()).collect();
        let n = |i: usize| v.get(i).copied();
        match v[0] {
            "int" => {
                let x = self.b.ins().iconst(types::I64, n(2)?.parse::<i64>().ok()?);
                self.set(n(1)?, x)?;
            }
            "float" => {
                let x = self.b.ins().f64const(f64::from_bits(n(2)?.parse().ok()?));
                self.set(n(1)?, x)?;
            }
            "lit" => {
                let x = self.b.ins().iconst(types::I64, *self.lits.get(n(2)?.parse::<usize>().ok()?)?);
                self.set(n(1)?, x)?;
            }
            "mov" => {
                let x = self.get(n(2)?)?;
                self.set(n(1)?, x)?;
            }
            "bin" => {
                let (x, y) = (self.get(n(3)?)?, self.get(n(4)?)?);
                let r = self.two(n(1)?, x, y)?;
                self.set(n(2)?, r)?;
            }
            // Signed or not, the result, two values, and where it says that there was no room.
            "over" => {
                let (x, y) = (self.get(n(4)?)?, self.get(n(5)?)?);
                let i = self.b.ins();
                let (r, o) = match (n(1)?, n(2)? == "1") {
                    ("Add", true) => i.sadd_overflow(x, y),
                    ("Sub", true) => i.ssub_overflow(x, y),
                    ("Mul", true) => i.smul_overflow(x, y),
                    ("Add", _) => i.uadd_overflow(x, y),
                    ("Sub", _) => i.usub_overflow(x, y),
                    ("Mul", _) => i.umul_overflow(x, y),
                    _ => return None,
                };
                let o = self.b.ins().uextend(types::I64, o);
                self.set(n(3)?, r)?;
                self.set(n(6)?, o)?;
            }
            "un" => {
                let x = self.get(n(3)?)?;
                let i = self.b.ins();
                let r = match n(1)? {
                    "Sqrt" => i.sqrt(x),
                    "Floor" => i.floor(x),
                    "FAbs" => i.fabs(x),
                    "FNeg" => i.fneg(x),
                    "I2F" => i.fcvt_from_sint(types::F64, x),
                    "U2F" => i.fcvt_from_uint(types::F64, x),
                    "F2I" => i.fcvt_to_sint_sat(types::I64, x),
                    "F2U" => i.fcvt_to_uint_sat(types::I64, x),
                    "FBits" => i.bitcast(types::I64, MemFlagsData::new(), x),
                    "BitsF" => i.bitcast(types::F64, MemFlagsData::new(), x),
                    "F32" => {
                        let y = i.fdemote(types::F32, x);
                        self.b.ins().fpromote(types::F64, y)
                    }
                    _ => return None,
                };
                self.set(n(2)?, r)?;
            }
            // `Raw` memory may stand at an odd address.
            "load" => {
                let p = self.get(n(3)?)?;
                let off: i32 = n(4)?.parse().ok()?;
                let ty = *self.f.regs.get(n(2)?.parse::<usize>().ok()?)?;
                let (good, any) = (MemFlagsData::trusted(), MemFlagsData::new());
                let i = self.b.ins();
                let r = match n(1)? {
                    "Byte" | "Raw1" => i.uload8(types::I64, good, p, off),
                    "Raw2" => i.uload16(types::I64, any, p, off),
                    "Raw4" | "U4" => i.uload32(any, p, off),
                    "S2" => i.sload16(types::I64, good, p, off),
                    "U2" => i.uload16(types::I64, good, p, off),
                    "S4" => i.sload32(good, p, off),
                    "RawF" | "F4" => {
                        let x = i.load(types::F32, any, p, off);
                        self.b.ins().fpromote(types::F64, x)
                    }
                    "Raw" => i.load(ty, any, p, off),
                    _ => i.load(ty, good, p, off),
                };
                self.set(n(2)?, r)?;
            }
            "store" => {
                let (p, x) = (self.get(n(2)?)?, self.get(n(4)?)?);
                let off: i32 = n(3)?.parse().ok()?;
                let (good, any) = (MemFlagsData::trusted(), MemFlagsData::new());
                let i = self.b.ins();
                match n(1)? {
                    "Byte" | "Raw1" => i.istore8(good, x, p, off),
                    "Raw2" | "S2" | "U2" => i.istore16(any, x, p, off),
                    "Raw4" | "S4" | "U4" => i.istore32(any, x, p, off),
                    "RawF" | "F4" => {
                        let x = i.fdemote(types::F32, x);
                        self.b.ins().store(any, x, p, off)
                    }
                    "Raw" => i.store(any, x, p, off),
                    _ => i.store(good, x, p, off),
                };
            }
            // The place of an element: where they begin, its number, the size of one.
            "elem" => {
                let (p, i) = (self.get(n(2)?)?, self.get(n(3)?)?);
                let o = self.b.ins().imul_imm_s(i, n(4)?.parse::<i64>().ok()?);
                let r = self.b.ins().iadd(p, o);
                self.set(n(1)?, r)?;
            }
            "slot" => {
                let s = *self.slots.get(n(2)?.parse::<usize>().ok()?)?;
                let r = self.b.ins().stack_addr(types::I64, s, 0);
                self.set(n(1)?, r)?;
            }
            "addr" => {
                let (to, name) = l.strip_prefix("addr ")?.split_once(' ')?;
                let f = self.reference(self.own.get(name)?.0);
                let r = self.b.ins().func_addr(types::I64, f);
                self.set(to, r)?;
            }
            "call" | "rt" => {
                let id = if v[0] == "rt" { *self.outside.get(name)? } else { self.own.get(name)?.0 };
                let f = self.reference(id);
                let a = self.all(v.get(2..)?)?;
                let c = self.b.ins().call(f, &a);
                self.gives(c, n(1)?)?;
            }
            "callptr" => {
                let ty = |r: &str| self.f.regs.get(r.parse::<usize>().ok()?).copied();
                let mut s = self.m.make_signature();
                for r in v.get(3..)? {
                    s.params.push(AbiParam::new(ty(r)?));
                }
                if n(1)? != "-" {
                    s.returns.push(AbiParam::new(ty(n(1)?)?));
                }
                let s = self.b.import_signature(s);
                let p = self.get(n(2)?)?;
                let a = self.all(v.get(3..)?)?;
                let c = self.b.ins().call_indirect(s, p, &a);
                self.gives(c, n(1)?)?;
            }
            "jmp" => {
                let to = self.block(n(1)?)?;
                self.b.ins().jump(to, &none);
                return Some(true);
            }
            // The last one tells that the first way is rare.
            "br" => {
                let (c, yes, no) = (self.get(n(1)?)?, self.block(n(2)?)?, self.block(n(3)?)?);
                if n(4)? == "1" {
                    self.b.set_cold_block(yes);
                }
                self.b.ins().brif(c, yes, &none, no, &none);
                return Some(true);
            }
            "ret" => {
                let r = if n(1)? == "-" { vec![] } else { vec![self.get(n(1)?)?] };
                self.b.ins().return_(&r);
                return Some(true);
            }
            "unreachable" => {
                self.b.ins().trap(TrapCode::unwrap_user(1));
                return Some(true);
            }
            _ => return None,
        }
        Some(false)
    }

    fn two(&mut self, op: &str, x: Value, y: Value) -> Option<Value> {
        let i = self.b.ins();
        let r = match op {
            "Add" => return Some(i.iadd(x, y)),
            "Sub" => return Some(i.isub(x, y)),
            "Mul" => return Some(i.imul(x, y)),
            "High" => return Some(i.umulhi(x, y)),
            "SDiv" => return Some(i.sdiv(x, y)),
            "UDiv" => return Some(i.udiv(x, y)),
            "SRem" => return Some(i.srem(x, y)),
            "URem" => return Some(i.urem(x, y)),
            "And" => return Some(i.band(x, y)),
            "Or" => return Some(i.bor(x, y)),
            "Xor" => return Some(i.bxor(x, y)),
            "Shl" => return Some(i.ishl(x, y)),
            "AShr" => return Some(i.sshr(x, y)),
            "LShr" => return Some(i.ushr(x, y)),
            "FAdd" => return Some(i.fadd(x, y)),
            "FSub" => return Some(i.fsub(x, y)),
            "FMul" => return Some(i.fmul(x, y)),
            "FDiv" => return Some(i.fdiv(x, y)),
            "FEq" => i.fcmp(FloatCC::Equal, x, y),
            "FNe" => i.fcmp(FloatCC::NotEqual, x, y),
            "FLt" => i.fcmp(FloatCC::LessThan, x, y),
            "FLe" => i.fcmp(FloatCC::LessThanOrEqual, x, y),
            "Eq" => i.icmp(IntCC::Equal, x, y),
            "Ne" => i.icmp(IntCC::NotEqual, x, y),
            "SLt" => i.icmp(IntCC::SignedLessThan, x, y),
            "SLe" => i.icmp(IntCC::SignedLessThanOrEqual, x, y),
            "ULt" => i.icmp(IntCC::UnsignedLessThan, x, y),
            "ULe" => i.icmp(IntCC::UnsignedLessThanOrEqual, x, y),
            _ => return None,
        };
        Some(self.b.ins().uextend(types::I64, r))
    }
}
