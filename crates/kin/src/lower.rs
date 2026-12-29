//! Checked program -> register code, including reference counting.
//!
//! Every expression yields a register and says whether the caller now owns a
//! reference. Values read from variables are borrowed; results of calls are owned.

use crate::ast::Op;
use crate::check::{Env, TE, TFunc, TK, TS, pack};
use crate::kir::{B, BinOp, Fun, I, Kind, Mem, Program, R, UnOp};
use crate::types::{Ty, TypeTable};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
enum Loc {
    Reg(R),
    Slot(usize),
    /// A `mut` parameter: the register holds the address.
    Ptr(R),
}
#[derive(Clone, Copy)]
enum Place {
    Reg(R),
    Addr(Mem, R, i32),
}

struct Lw<'a> {
    prog: &'a mut Program,
    lit_ids: &'a mut HashMap<String, usize>,
    types: &'a mut TypeTable,
    f: Fun,
    cur: B,
    vars: Vec<(Loc, Ty)>,
    /// Heap registers released when the function returns.
    held: Vec<(Loc, Ty)>,
    loops: Vec<(B, B)>,
    ret: Option<R>,
    exit: B,
    /// Lists whose header cannot change in the current loop.
    pins: Vec<(usize, Pin)>,
    /// Index expressions proved to be in range by a check before the loop.
    /// If the element is a struct, the register may already hold its address.
    safe: HashMap<*const TE, Option<R>>,
    /// Fields kept in registers during a loop, by object address and number.
    kept: HashMap<(R, usize), R>,
}

#[derive(Clone, Copy)]
struct Pin {
    len: R,
    data: R,
    /// Nobody else holds the list, so it can change in place.
    unique: bool,
}

/// Memory class and size of the elements of a list.
fn elem_mem(t: &Ty) -> (Mem, i64) {
    if *t == Ty::Bool { (Mem::Byte, 1) } else { (Mem::Elem, 8) }
}

/// What a loop body does with local variables.
#[derive(Default)]
struct Uses {
    /// Mentions of a variable, and those that only touch its elements or length.
    all: HashMap<usize, u32>,
    good: HashMap<usize, u32>,
    /// Mentions that only touch plain fields of the elements, or the length.
    scalar: HashMap<usize, u32>,
    /// Lists with an element that is assigned or passed as `mut`.
    changed: HashSet<usize>,
    /// Variables that get a value in the body.
    set: HashSet<usize>,
    has_loop: bool,
}

fn uses(b: &[TS]) -> Uses {
    fn root_list(e: &TE) -> Option<usize> {
        match &e.k {
            TK::Index(b, _) | TK::Field(b, _) => match b.k {
                TK::Local(i) => Some(i),
                _ => root_list(b),
            },
            _ => None,
        }
    }
    fn stmts(b: &[TS], u: &mut Uses) {
        for s in b {
            match s {
                TS::Set(t, ..) => match t.k {
                    TK::Local(i) => {
                        u.set.insert(i);
                    }
                    _ => u.changed.extend(root_list(t)),
                },
                TS::If(_, a, b) => {
                    stmts(a, u);
                    stmts(b, u);
                }
                TS::IfLet(i, _, a, b) => {
                    u.set.insert(*i);
                    stmts(a, u);
                    stmts(b, u);
                }
                TS::While(_, b) => {
                    u.has_loop = true;
                    stmts(b, u);
                }
                TS::ForRange(i, _, _, _, b) | TS::ForList(i, _, b) => {
                    u.has_loop = true;
                    u.set.insert(*i);
                    stmts(b, u);
                }
                TS::ForMap(k, v, _, b) => {
                    u.has_loop = true;
                    u.set.insert(*k);
                    u.set.extend(v);
                    stmts(b, u);
                }
                TS::Drop(v) => u.set.extend(v),
                _ => {}
            }
        }
    }
    let mut u = Uses::default();
    stmts(b, &mut u);
    walk_stmts(b, &mut |e| match &e.k {
        TK::Local(i) => *u.all.entry(*i).or_default() += 1,
        TK::Index(b, _) => {
            if let TK::Local(i) = b.k {
                *u.good.entry(i).or_default() += 1;
            }
        }
        TK::Inline("list_len", a) => {
            if let TK::Local(i) = a[0].k {
                *u.good.entry(i).or_default() += 1;
                *u.scalar.entry(i).or_default() += 1;
            }
        }
        TK::Field(b, _) => {
            if let TK::Index(b, _) = &b.k
                && let TK::Local(i) = b.k
                && !e.ty.is_heap()
            {
                *u.scalar.entry(i).or_default() += 1;
            }
        }
        TK::MutArg(a) => match a.k {
            TK::Local(i) => {
                u.set.insert(i);
            }
            _ => u.changed.extend(root_list(a)),
        },
        TK::ListOp(_, a) => u.changed.extend(root_list(&a[0])),
        TK::Each(k, a, i, _) => {
            u.has_loop = true;
            u.set.insert(*i);
            if *k == "sort" {
                u.changed.extend(root_list(a));
            }
        }
        _ => {}
    });
    u
}

pub fn lower(env: &Env, funcs: &[TFunc], entry: &str, types: &mut TypeTable) -> Program {
    let mut prog = Program { entry: entry.into(), ..Default::default() };
    let mut lit_ids = HashMap::new();
    for f in funcs {
        let fun = unroll(lower_fn(&mut prog, &mut lit_ids, types, f));
        prog.funs.push(fun);
    }
    prog.types = types.encode(&env.structs, &env.enums);
    prog
}

pub fn walk(e: &TE, v: &mut dyn FnMut(&TE)) {
    v(e);
    match &e.k {
        TK::Const(_, x) => walk(x, v),
        TK::Int(_) | TK::Float(_) | TK::Bool(_) | TK::Str(_) | TK::None | TK::Local(_) | TK::FnRef(_) | TK::Captured(_) => {}
        TK::Some(a) | TK::Neg(a) | TK::Not(a) | TK::MutArg(a) | TK::Field(a, _) | TK::ToStr(a, ..) | TK::Try(a) => walk(a, v),
        TK::CallPtr(f, x) => {
            walk(f, v);
            x.iter().for_each(|a| walk(a, v));
        }
        TK::Pick(a, b, c) => {
            walk(a, v);
            walk(b, v);
            walk(c, v);
        }
        TK::Fill(a, b) | TK::Bin(_, a, b) | TK::Index(a, b) | TK::Each(_, a, _, b) => {
            walk(a, v);
            walk(b, v);
        }
        TK::List(x) | TK::Map(x) | TK::Struct(x) | TK::Variant(_, x, _) | TK::Parallel(_, x) | TK::Call(_, x) | TK::Rt(_, x) | TK::Inline(_, x) | TK::ListOp(_, x) | TK::Concat(x) | TK::Closure(_, x) => {
            x.iter().for_each(|a| walk(a, v));
        }
    }
}
pub fn walk_stmts(b: &[TS], v: &mut dyn FnMut(&TE)) {
    for s in b {
        match s {
            TS::Set(a, _, b) => {
                walk(a, v);
                walk(b, v);
            }
            TS::If(c, a, b) | TS::IfLet(_, c, a, b) => {
                walk(c, v);
                walk_stmts(a, v);
                walk_stmts(b, v);
            }
            TS::While(c, b) | TS::ForList(_, c, b) | TS::ForMap(_, _, c, b) => {
                walk(c, v);
                walk_stmts(b, v);
            }
            TS::ForRange(_, a, z, _, b) => {
                walk(a, v);
                walk(z, v);
                walk_stmts(b, v);
            }
            TS::Return(Some(e), _) | TS::Expr(e) => walk(e, v),
            TS::Return(None, _) | TS::Break | TS::Continue | TS::Drop(_) => {}
        }
    }
}
/// Whether evaluating `e` can change a variable in place.
pub fn mutates(e: &TE) -> bool {
    let mut y = false;
    walk(e, &mut |x| y |= matches!(x.k, TK::MutArg(_) | TK::ListOp(..) | TK::Each("sort", ..)));
    y
}

/// Copies a function that calls itself into its own body a few times. Each real
/// call then does the work of several, which matters most for small functions.
fn unroll(f: Fun) -> Fun {
    let size = |f: &Fun| f.blocks.iter().map(|b| b.len()).sum::<usize>();
    let calls = |f: &Fun| f.blocks.iter().flatten().filter(|i| matches!(i, I::Call(_, n, _) if *n == f.name)).count();
    let mut out = f.clone();
    for _ in 0..4 {
        if calls(&out) == 0 || size(&out) + calls(&out) * size(&f) > 1200 {
            break;
        }
        let mut n = Fun { blocks: vec![], ..out.clone() };
        n.blocks.resize(out.blocks.len(), vec![]);
        for (bi, code) in out.blocks.iter().enumerate() {
            let mut cur = bi;
            for i in code {
                let I::Call(ret, name, args) = i else {
                    n.blocks[cur].push(i.clone());
                    continue;
                };
                if *name != f.name {
                    n.blocks[cur].push(i.clone());
                    continue;
                }
                let (r0, s0, b0) = (n.regs.len() as R, n.slots.len(), n.blocks.len() as B);
                n.regs.extend(&f.regs);
                n.slots.extend(&f.slots);
                for (p, a) in f.params.iter().zip(args) {
                    n.blocks[cur].push(I::Mov(r0 + p, *a));
                }
                n.blocks[cur].push(I::Jmp(b0));
                let after = b0 + f.blocks.len() as B;
                for code in &f.blocks {
                    let mut v = vec![];
                    for i in code {
                        if let I::Ret(r) = i {
                            if let (Some(to), Some(r)) = (ret, r) {
                                v.push(I::Mov(*to, r0 + r));
                            }
                            v.push(I::Jmp(after));
                        } else {
                            v.push(shift(i, r0, s0, b0));
                        }
                    }
                    n.blocks.push(v);
                }
                n.blocks.push(vec![]);
                cur = after as usize;
            }
        }
        out = n;
    }
    out
}
/// The instruction with all registers, slots and blocks renumbered.
fn shift(i: &I, r: R, s: usize, b: B) -> I {
    let v = |a: &Vec<R>| a.iter().map(|x| x + r).collect();
    match i {
        I::Int(d, x) => I::Int(d + r, *x),
        I::Float(d, x) => I::Float(d + r, *x),
        I::Lit(d, x) => I::Lit(d + r, *x),
        I::Mov(d, x) => I::Mov(d + r, x + r),
        I::Bin(o, d, x, y) => I::Bin(*o, d + r, x + r, y + r),
        I::Over(o, g, d, x, y, c) => I::Over(*o, *g, d + r, x + r, y + r, c + r),
        I::Un(o, d, x) => I::Un(*o, d + r, x + r),
        I::Load(m, d, x, o) => I::Load(*m, d + r, x + r, *o),
        I::Store(m, x, o, y) => I::Store(*m, x + r, *o, y + r),
        I::Elem(d, x, y, z) => I::Elem(d + r, x + r, y + r, *z),
        I::Slot(d, x) => I::Slot(d + r, x + s),
        I::Addr(d, n) => I::Addr(d + r, n.clone()),
        I::Call(d, n, a) => I::Call(d.map(|d| d + r), n.clone(), v(a)),
        I::CallPtr(d, p, a) => I::CallPtr(d.map(|d| d + r), p + r, v(a)),
        I::Rt(d, n, a) => I::Rt(d.map(|d| d + r), n, v(a)),
        I::Jmp(x) => I::Jmp(x + b),
        I::Br(c, x, y, k) => I::Br(c + r, x + b, y + b, *k),
        I::Ret(d) => I::Ret(d.map(|d| d + r)),
        I::Unreachable => I::Unreachable,
    }
}

fn plain(op: Op) -> BinOp {
    match op {
        Op::Add => BinOp::Add,
        Op::Sub => BinOp::Sub,
        _ => BinOp::Mul,
    }
}
/// A text that is equal for equal index expressions.
fn shape(e: &TE) -> String {
    match &e.k {
        TK::Bin(op, a, b) => format!("({} {} {})", shape(a), op.text(), shape(b)),
        TK::Int(n) => format!("{n}"),
        TK::Local(v) => format!("v{v}"),
        _ => format!("{:p}", e),
    }
}
fn kind(t: &Ty) -> Kind {
    if *t == Ty::F64 { Kind::F } else { Kind::I }
}
fn boxed(inner: &Ty) -> bool {
    !matches!(inner, Ty::Str | Ty::List(_) | Ty::Struct(_) | Ty::Enum(_) | Ty::Map(..) | Ty::Fn(..) | Ty::Task(_))
}

fn lower_fn(prog: &mut Program, lits: &mut HashMap<String, usize>, types: &mut TypeTable, f: &TFunc) -> Fun {
    let mut addressed = HashSet::new();
    walk_stmts(&f.body, &mut |e| {
        if let TK::MutArg(a) = &e.k
            && let TK::Local(i) = a.k
        {
            addressed.insert(i);
        }
    });
    let fun = Fun {
        name: f.name.clone(),
        params: vec![],
        ret: (f.ret != Ty::Unit).then(|| kind(&f.ret)),
        regs: vec![],
        slots: vec![],
        // 0: set-up, 1: exit, 2: first real block.
        blocks: vec![vec![], vec![], vec![]],
        outside: false,
    };
    let mut l = Lw { prog, lit_ids: lits, types, f: fun, cur: 0, vars: vec![], held: vec![], loops: vec![], ret: None, exit: 1, pins: vec![], safe: HashMap::new(), kept: HashMap::new() };
    for (i, v) in f.locals.iter().enumerate() {
        let r = l.reg(if v.is_mut_param { Kind::I } else { kind(&v.ty) });
        if i < f.nparams {
            l.f.params.push(r);
            l.vars.push((if v.is_mut_param { Loc::Ptr(r) } else { Loc::Reg(r) }, v.ty.clone()));
            continue;
        }
        let loc = if addressed.contains(&i) {
            l.f.slots.push(1);
            Loc::Slot(l.f.slots.len() - 1)
        } else {
            Loc::Reg(r)
        };
        l.vars.push((loc, v.ty.clone()));
        if v.ty.is_heap() {
            l.held.push((loc, v.ty.clone()));
        }
    }
    if f.ret != Ty::Unit {
        l.ret = Some(l.reg(kind(&f.ret)));
    }
    l.cur = 2;
    l.block(&f.body);
    l.emit(I::Jmp(1));
    l.cur = 1;
    for (loc, ty) in l.held.clone() {
        let p = l.place(loc);
        let r = l.get(p, &ty);
        l.release(r, &ty);
    }
    let ret = l.ret;
    l.emit(I::Ret(ret));
    // Set-up: every register that is not a parameter starts at zero.
    l.cur = 0;
    let inits: Vec<(Loc, Ty)> = l.vars[f.nparams..].iter().cloned().chain(l.held.clone()).collect();
    for (loc, ty) in inits {
        let z = l.zero(kind(&ty));
        let p = l.place(loc);
        l.set(p, z);
    }
    if let Some(r) = ret {
        let z = l.zero(l.f.regs[r as usize]);
        l.emit(I::Mov(r, z));
    }
    l.emit(I::Jmp(2));
    l.f
}

/// An index expression that can be checked before the loop.
struct Cand<'e> {
    e: &'e TE,
    i: &'e TE,
    list: usize,
    pin: Pin,
    at: At<'e>,
    /// The element is a struct whose address can be kept.
    object: bool,
}
#[derive(Clone, Copy)]
enum At<'e> {
    Var,
    Plus(&'e TE),
    Minus(&'e TE),
    Fixed(&'e TE),
}

impl Lw<'_> {
    fn reg(&mut self, k: Kind) -> R {
        self.f.regs.push(k);
        self.f.regs.len() as R - 1
    }
    fn new_block(&mut self) -> B {
        self.f.blocks.push(vec![]);
        self.f.blocks.len() as B - 1
    }
    /// Adds an instruction; code after a terminator goes to a fresh, dead block.
    fn emit(&mut self, i: I) {
        let b = &self.f.blocks[self.cur as usize];
        if matches!(b.last(), Some(I::Jmp(_) | I::Br(..) | I::Ret(_) | I::Unreachable)) {
            self.cur = self.new_block();
        }
        self.f.blocks[self.cur as usize].push(i);
    }
    fn int(&mut self, v: i64) -> R {
        let r = self.reg(Kind::I);
        self.emit(I::Int(r, v));
        r
    }
    fn zero(&mut self, k: Kind) -> R {
        if k == Kind::I {
            return self.int(0);
        }
        let r = self.reg(k);
        self.emit(I::Float(r, 0.0));
        r
    }
    fn bin(&mut self, op: BinOp, a: R, b: R) -> R {
        use BinOp::*;
        let k = if matches!(op, FAdd | FSub | FMul | FDiv) { Kind::F } else { Kind::I };
        let r = self.reg(k);
        self.emit(I::Bin(op, r, a, b));
        r
    }
    fn un(&mut self, op: UnOp, a: R) -> R {
        let k = if matches!(op, UnOp::F2I | UnOp::F2U | UnOp::FBits) { Kind::I } else { Kind::F };
        let r = self.reg(k);
        self.emit(I::Un(op, r, a));
        r
    }
    fn load(&mut self, m: Mem, k: Kind, b: R, off: i32) -> R {
        let r = self.reg(k);
        self.emit(I::Load(m, r, b, off));
        r
    }
    fn rt(&mut self, n: &'static str, a: Vec<R>) -> R {
        let r = self.reg(Kind::I);
        self.emit(I::Rt(Some(r), n, a));
        r
    }
    fn rt0(&mut self, n: &'static str, a: Vec<R>) {
        self.emit(I::Rt(None, n, a));
    }
    fn tid(&mut self, t: &Ty) -> R {
        let i = self.types.id(t) as i64;
        self.int(i)
    }
    /// The value as an untyped slot.
    fn bits(&mut self, r: R) -> R {
        if self.f.regs[r as usize] == Kind::F { self.un(UnOp::FBits, r) } else { r }
    }
    /// `if c { then }`, marking `then` as unlikely when `cold`.
    fn when(&mut self, c: R, cold: bool, then: impl FnOnce(&mut Self)) {
        let (t, e) = (self.new_block(), self.new_block());
        self.emit(I::Br(c, t, e, cold));
        self.cur = t;
        then(self);
        self.emit(I::Jmp(e));
        self.cur = e;
    }
    fn panic_if(&mut self, c: R, code: i64, pos: i64) {
        self.when(c, true, |l| {
            let (a, b) = (l.int(code), l.int(pos));
            l.rt0("panic", vec![a, b]);
            l.emit(I::Unreachable);
        });
    }

    // ---- reference counts ----

    fn retain(&mut self, r: R, ty: &Ty) {
        if !ty.is_heap() {
            return;
        }
        let one = |l: &mut Self| {
            let rc = l.load(Mem::Head, Kind::I, r, 0);
            let k = l.int(1);
            let inc = |l: &mut Self| {
                let n = l.bin(BinOp::Add, rc, k);
                l.emit(I::Store(Mem::Head, r, 0, n));
            };
            // Literals and objects shared between threads have a negative count,
            // which stays untouched.
            let z = l.int(0);
            let c = l.bin(BinOp::SLt, z, rc);
            l.when(c, false, inc);
        };
        if matches!(ty, Ty::Opt(_)) {
            self.when(r, false, one);
        } else {
            one(self);
        }
    }
    fn release(&mut self, r: R, ty: &Ty) {
        if !ty.is_heap() {
            return;
        }
        self.when(r, false, |l| {
            let rc = l.load(Mem::Head, Kind::I, r, 0);
            let k = l.int(1);
            let c = l.bin(BinOp::SLt, k, rc);
            let (dec, free, end) = (l.new_block(), l.new_block(), l.new_block());
            l.emit(I::Br(c, dec, free, false));
            l.cur = dec;
            let n = l.bin(BinOp::Sub, rc, k);
            l.emit(I::Store(Mem::Head, r, 0, n));
            l.emit(I::Jmp(end));
            l.cur = free;
            let t = l.tid(ty);
            l.rt0("release", vec![r, t]);
            l.emit(I::Jmp(end));
            l.cur = end;
        });
    }
    fn drop_if(&mut self, v: (R, bool), ty: &Ty) {
        if v.1 {
            self.release(v.0, ty);
        }
    }
    /// Evaluates to a register that owns its reference.
    fn own(&mut self, e: &TE) -> R {
        let (r, o) = self.expr(e);
        if !o {
            self.retain(r, &e.ty);
        }
        r
    }
    /// Evaluates in order. A borrowed value is kept alive if a later operand
    /// may change the variable it came from.
    fn all(&mut self, v: &[&TE]) -> Vec<(R, bool)> {
        let mut out = vec![];
        for (i, e) in v.iter().enumerate() {
            let (r, mut o) = self.expr(e);
            if e.ty.is_heap() && !o && v[i + 1..].iter().any(|x| mutates(x)) {
                self.retain(r, &e.ty);
                o = true;
            }
            out.push((r, o));
        }
        out
    }

    // ---- places ----

    fn place(&mut self, l: Loc) -> Place {
        match l {
            Loc::Reg(r) => Place::Reg(r),
            Loc::Ptr(r) => Place::Addr(Mem::Var, r, 0),
            Loc::Slot(s) => {
                let r = self.reg(Kind::I);
                self.emit(I::Slot(r, s));
                Place::Addr(Mem::Var, r, 0)
            }
        }
    }
    fn get(&mut self, p: Place, ty: &Ty) -> R {
        match p {
            Place::Reg(r) => r,
            Place::Addr(m, b, o) => self.load(m, kind(ty), b, o),
        }
    }
    fn set(&mut self, p: Place, v: R) {
        self.emit(match p {
            Place::Reg(r) => I::Mov(r, v),
            Place::Addr(m, b, o) => I::Store(m, b, o, v),
        });
    }
    /// The object in a place, copied first if it is shared.
    fn unique(&mut self, p: Place, ty: &Ty) -> R {
        let v = self.get(p, ty);
        let r = self.reg(Kind::I);
        self.emit(I::Mov(r, v));
        let rc = self.load(Mem::Head, Kind::I, r, 0);
        let k = self.int(1);
        let c = self.bin(BinOp::Ne, rc, k);
        self.when(c, true, |l| {
            let t = l.tid(ty);
            let n = l.rt("unshare", vec![r, t]);
            l.set(p, n);
            l.emit(I::Mov(r, n));
        });
        r
    }
    /// Resolves something that can be assigned, unsharing objects on the way.
    fn place_of(&mut self, e: &TE) -> Place {
        match &e.k {
            TK::Local(i) => {
                let l = self.vars[*i].0;
                self.place(l)
            }
            TK::Field(b, i) => {
                if let Some(Some(r)) = self.safe.get(&(&**b as *const TE)) {
                    if let Some(q) = self.kept.get(&(*r, *i)) {
                        return Place::Reg(*q);
                    }
                    return Place::Addr(Mem::Field, *r, 8 + 8 * *i as i32);
                }
                let p = self.place_of(b);
                let b = self.unique(p, &b.ty);
                Place::Addr(Mem::Field, b, 8 + 8 * *i as i32)
            }
            TK::Index(b, _) if matches!(b.ty, Ty::Map(..)) => self.map_place(e, false),
            TK::Index(b, i) => {
                let m = elem_mem(&e.ty).0;
                if let Some(p) = self.pin(b)
                    && p.unique
                {
                    return Place::Addr(m, self.pinned_elem(p, e, i), 0);
                }
                let (i, _) = self.expr(i);
                let p = self.place_of(b);
                let b = self.unique(p, &b.ty);
                let a = self.elem_addr(b, i, pack(e.pos), &e.ty);
                Place::Addr(m, a, 0)
            }
            _ => unreachable!("checked: not a place"),
        }
    }
    /// The value of a map entry, ready to be changed; `add` creates a missing one.
    fn map_place(&mut self, e: &TE, add: bool) -> Place {
        let TK::Index(b, i) = &e.k else { unreachable!() };
        let key = self.expr(i);
        let p = self.place_of(b);
        let m = self.unique(p, &b.ty);
        let t = self.tid(&b.ty);
        let a = if add && i.ty != Ty::Str {
            self.rt("map_put", vec![m, key.0])
        } else if add {
            self.rt("map_slot", vec![m, key.0, t])
        } else {
            let p = self.int(pack(e.pos));
            self.rt("map_at", vec![m, key.0, t, p])
        };
        self.drop_if(key, &i.ty);
        Place::Addr(Mem::Elem, a, 0)
    }
    fn pin(&self, b: &TE) -> Option<Pin> {
        let TK::Local(v) = b.k else { return None };
        self.pins.iter().rev().find(|p| p.0 == v).map(|p| p.1)
    }
    fn pinned_elem(&mut self, p: Pin, e: &TE, i: &TE) -> R {
        let size = elem_mem(&e.ty).1;
        let r = self.reg(Kind::I);
        if self.safe.contains_key(&(e as *const TE)) {
            let i = self.unchecked(i);
            self.emit(I::Elem(r, p.data, i, size));
            return r;
        }
        let (i, _) = self.expr(i);
        self.bounds(i, p.len, pack(e.pos));
        self.emit(I::Elem(r, p.data, i, size));
        r
    }
    /// Integer arithmetic that is known not to overflow.
    fn unchecked(&mut self, e: &TE) -> R {
        match &e.k {
            TK::Bin(op, a, b) => {
                let (a, b) = (self.unchecked(a), self.unchecked(b));
                self.bin(plain(*op), a, b)
            }
            _ => self.expr(e).0,
        }
    }

    /// Prepares the lists a loop uses but never resizes, replaces or shares:
    /// their length and data address are read once, before the loop.
    fn pin_lists(&mut self, u: &Uses) -> usize {
        let before = self.pins.len();
        let mut vars: Vec<usize> = u.good.keys().copied().collect();
        vars.sort();
        for v in vars {
            let (loc, ty) = self.vars[v].clone();
            if !matches!(ty, Ty::List(_)) || u.all.get(&v) != u.good.get(&v) || u.set.contains(&v) || self.pins.iter().any(|p| p.0 == v) {
                continue;
            }
            let place = self.place(loc);
            let unique = u.changed.contains(&v);
            let p = if unique { self.unique(place, &ty) } else { self.get(place, &ty) };
            let len = self.load(Mem::Head, Kind::I, p, 8);
            let data = self.load(Mem::Head, Kind::I, p, 24);
            self.pins.push((v, Pin { len, data, unique }));
        }
        before
    }

    /// Index expressions `i`, `i + x`, `x + i`, `i - x` or `x` into pinned lists that
    /// run on every pass, where `x` does not change in the loop.
    fn candidates<'e>(&self, id: usize, b: &'e [TS], u: &Uses) -> Vec<Cand<'e>> {
        fn fixed(e: &TE, id: usize, u: &Uses, slots: &[(Loc, Ty)]) -> bool {
            match &e.k {
                TK::Int(_) => true,
                TK::Local(v) => e.ty == Ty::I64 && *v != id && !u.set.contains(v) && matches!(slots[*v].0, Loc::Reg(_)),
                TK::Bin(Op::Add | Op::Sub | Op::Mul, a, b) => fixed(a, id, u, slots) && fixed(b, id, u, slots),
                _ => false,
            }
        }
        let mut out: Vec<Cand<'e>> = vec![];
        let mut look = |e: &'e TE| {
            let TK::Index(l, i) = &e.k else { return };
            let Some(pin) = self.pin(l) else { return };
            let TK::Local(list) = l.k else { return };
            let is_var = |x: &TE| matches!(x.k, TK::Local(v) if v == id) && x.ty == Ty::I64;
            let fixed = |e: &TE| fixed(e, id, u, &self.vars);
            let at = match &i.k {
                _ if is_var(i) => At::Var,
                _ if i.ty == Ty::I64 && fixed(i) => At::Fixed(i),
                TK::Bin(Op::Add, a, b) if is_var(a) && fixed(b) => At::Plus(b),
                TK::Bin(Op::Add, a, b) if is_var(b) && fixed(a) => At::Plus(a),
                TK::Bin(Op::Sub, a, b) if is_var(a) && fixed(b) => At::Minus(b),
                _ => return,
            };
            // When the loop touches only plain fields of the elements, nothing
            // can start sharing them, so one look at each struct is enough.
            let object = matches!(e.ty, Ty::Struct(_)) && u.scalar.get(&list) == u.all.get(&list);
            if !out.iter().any(|c| std::ptr::eq(c.e, e)) {
                out.push(Cand { e, i, list, pin, at, object });
            }
        };
        fn always<'e>(e: &'e TE, f: &mut dyn FnMut(&'e TE)) {
            f(e);
            match &e.k {
                // The right side may not run.
                TK::Bin(Op::And | Op::Or | Op::Else, a, _) | TK::Pick(a, ..) | TK::Each(_, a, ..) => always(a, f),
                TK::Some(a) | TK::Neg(a) | TK::Not(a) | TK::MutArg(a) | TK::Field(a, _) | TK::ToStr(a, ..) => always(a, f),
                TK::Fill(a, b) | TK::Bin(_, a, b) | TK::Index(a, b) => {
                    always(a, f);
                    always(b, f);
                }
                TK::List(x) | TK::Map(x) | TK::Struct(x) | TK::Variant(_, x, _) | TK::Parallel(_, x) | TK::Call(_, x) | TK::Rt(_, x) | TK::Inline(_, x) | TK::ListOp(_, x) | TK::Concat(x) => {
                    x.iter().for_each(|a| always(a, f));
                }
                _ => {}
            }
        }
        for s in b {
            match s {
                TS::Set(a, _, b) => {
                    always(a, &mut look);
                    always(b, &mut look);
                }
                TS::Expr(e) => always(e, &mut look),
                TS::If(c, ..) => always(c, &mut look),
                _ => {}
            }
            // After a possible exit nothing is certain any more.
            if !matches!(s, TS::Set(..) | TS::Expr(_) | TS::Drop(_)) {
                break;
            }
        }
        out
    }

    /// Like `unchecked`, but reports overflow in `bad` instead of assuming it away.
    fn flagged(&mut self, e: &TE, bad: R) -> R {
        match &e.k {
            TK::Bin(op, a, b) => {
                let (a, b) = (self.flagged(a, bad), self.flagged(b, bad));
                self.over(plain(*op), a, b, bad)
            }
            _ => self.expr(e).0,
        }
    }
    fn over(&mut self, op: BinOp, a: R, b: R, bad: R) -> R {
        let (r, c) = (self.reg(Kind::I), self.reg(Kind::I));
        self.emit(I::Over(op, true, r, a, b, c));
        let n = self.bin(BinOp::Or, bad, c);
        self.emit(I::Mov(bad, n));
        r
    }

    fn bounds(&mut self, i: R, len: R, pos: i64) {
        let c = self.bin(BinOp::ULe, len, i);
        self.when(c, true, |l| {
            let p = l.int(pos);
            l.rt0("panic_index", vec![i, len, p]);
            l.emit(I::Unreachable);
        });
    }
    fn elem_addr(&mut self, list: R, i: R, pos: i64, ty: &Ty) -> R {
        let len = self.load(Mem::Head, Kind::I, list, 8);
        self.bounds(i, len, pos);
        let d = self.load(Mem::Head, Kind::I, list, 24);
        let r = self.reg(Kind::I);
        self.emit(I::Elem(r, d, i, elem_mem(ty).1));
        r
    }
    // ---- statements ----

    fn block(&mut self, b: &[TS]) {
        for s in b {
            self.stmt(s);
        }
    }
    fn stmt(&mut self, s: &TS) {
        match s {
            TS::Expr(e) => {
                if e.ty == Ty::Unit {
                    self.unit(e);
                } else {
                    let v = self.expr(e);
                    self.drop_if(v, &e.ty);
                }
            }
            TS::Set(t, None, v) => {
                let r = self.own(v);
                let new = matches!(&t.k, TK::Index(b, _) if matches!(b.ty, Ty::Map(..)));
                let p = if new { self.map_place(t, true) } else { self.place_of(t) };
                if !t.ty.is_heap() {
                    return self.set(p, r);
                }
                let old = self.get(p, &t.ty);
                // `old` may be the variable's own register, so keep its value.
                let o = self.reg(Kind::I);
                self.emit(I::Mov(o, old));
                self.set(p, r);
                self.release(o, &t.ty);
            }
            TS::Set(t, Some(op), v) => {
                let r = self.expr(v);
                let p = self.place_of(t);
                let old = self.get(p, &t.ty);
                if t.ty == Ty::Str {
                    let n = self.rt("append", vec![old, r.0]);
                    self.set(p, n);
                    self.drop_if(r, &Ty::Str);
                } else if let Ty::List(elem) = &t.ty {
                    let l = self.unique(p, &t.ty);
                    let e = self.tid(elem);
                    self.rt0("list_extend", vec![l, r.0, e]);
                    self.drop_if(r, &t.ty);
                } else {
                    let n = self.arith(*op, old, r.0, &t.ty, pack(v.pos), v);
                    self.set(p, n);
                }
            }
            TS::If(c, a, b) => {
                let (c, _) = self.expr(c);
                let (t, e, end) = (self.new_block(), self.new_block(), self.new_block());
                self.emit(I::Br(c, t, e, false));
                self.cur = t;
                self.block(a);
                self.emit(I::Jmp(end));
                self.cur = e;
                self.block(b);
                self.emit(I::Jmp(end));
                self.cur = end;
            }
            TS::IfLet(id, o, a, b) => {
                let v = self.expr(o);
                let (t, e, end) = (self.new_block(), self.new_block(), self.new_block());
                self.emit(I::Br(v.0, t, e, false));
                self.cur = t;
                let x = self.unwrap(v, &o.ty);
                let p = self.place(self.vars[*id].0);
                self.set(p, x);
                self.block(a);
                self.emit(I::Jmp(end));
                self.cur = e;
                self.block(b);
                self.emit(I::Jmp(end));
                self.cur = end;
            }
            TS::While(c, b) => {
                let mut u = uses(b);
                walk(c, &mut |e| {
                    // The condition runs in the loop too; any other use of a list there rules it out.
                    if let TK::Local(i) = e.k {
                        *u.all.entry(i).or_default() += 1;
                    }
                    let base = match &e.k {
                        TK::Index(b, _) => Some(&**b),
                        TK::Inline("list_len", a) => a.first(),
                        TK::MutArg(a) => {
                            if let TK::Local(i) = a.k {
                                u.set.insert(i);
                            }
                            None
                        }
                        _ => None,
                    };
                    if let Some(TK::Local(i)) = base.map(|b| &b.k) {
                        *u.good.entry(*i).or_default() += 1;
                    }
                });
                if mutates(c) {
                    u.good.clear();
                }
                let pins = self.pin_lists(&u);
                let (head, body, end) = (self.new_block(), self.new_block(), self.new_block());
                self.emit(I::Jmp(head));
                self.cur = head;
                let (c, _) = self.expr(c);
                self.emit(I::Br(c, body, end, false));
                self.cur = body;
                self.loops.push((end, head));
                self.block(b);
                self.loops.pop();
                self.emit(I::Jmp(head));
                self.cur = end;
                self.pins.truncate(pins);
            }
            TS::ForRange(id, from, z, inclusive, b) => {
                let (a, _) = self.expr(from);
                let i = self.reg(Kind::I);
                self.emit(I::Mov(i, a));
                let (z0, _) = self.expr(z);
                let end_v = self.reg(Kind::I);
                self.emit(I::Mov(end_v, z0));
                let signed = z.ty == Ty::I64;
                let u = uses(b);
                let pins = self.pin_lists(&u);
                // An innermost loop gets a second version without index checks,
                // used when one test up front shows that every index fits.
                let cand = if u.has_loop || !signed || b.len() > 40 { vec![] } else { self.candidates(*id, b, &u) };
                if cand.is_empty() {
                    self.range_loop(*id, i, end_v, signed, *inclusive, b, &[]);
                } else {
                    let bad = self.reg(Kind::I);
                    let zero = self.int(0);
                    self.emit(I::Mov(bad, zero));
                    let last = if *inclusive {
                        end_v
                    } else {
                        let one = self.int(1);
                        self.over(BinOp::Sub, end_v, one, bad)
                    };
                    // An empty loop may take the checked version.
                    let empty = self.bin(BinOp::SLt, last, i);
                    let n = self.bin(BinOp::Or, bad, empty);
                    self.emit(I::Mov(bad, n));
                    for c in &cand {
                        let (lo, hi) = match c.at {
                            At::Var => (i, last),
                            At::Fixed(x) => {
                                let x = self.flagged(x, bad);
                                (x, x)
                            }
                            At::Plus(x) | At::Minus(x) => {
                                let x = self.flagged(x, bad);
                                let op = if matches!(c.at, At::Minus(_)) { BinOp::Sub } else { BinOp::Add };
                                (self.over(op, i, x, bad), self.over(op, last, x, bad))
                            }
                        };
                        // Since lo <= hi, both ends inside means all inside.
                        let zero = self.int(0);
                        let a = self.bin(BinOp::SLt, lo, zero);
                        let b = self.bin(BinOp::SLe, c.pin.len, hi);
                        let c = self.bin(BinOp::Or, a, b);
                        let n = self.bin(BinOp::Or, bad, c);
                        self.emit(I::Mov(bad, n));
                    }
                    let (slow, fast, done) = (self.new_block(), self.new_block(), self.new_block());
                    self.emit(I::Br(bad, slow, fast, true));
                    self.cur = fast;
                    self.safe.extend(cand.iter().map(|c| (c.e as *const TE, None)));
                    let (before, inside): (Vec<&Cand>, Vec<&Cand>) = cand.iter().filter(|c| c.object).partition(|c| matches!(c.at, At::Fixed(_)));
                    self.objects(&before);
                    let changed = self.keep(from, b, &cand);
                    self.range_loop(*id, i, end_v, signed, *inclusive, b, &inside);
                    for (r, i, q) in changed {
                        self.emit(I::Store(Mem::Field, r, 8 + 8 * i as i32, q));
                    }
                    self.kept.clear();
                    for c in &cand {
                        self.safe.remove(&(c.e as *const TE));
                    }
                    self.emit(I::Jmp(done));
                    self.cur = slow;
                    self.range_loop(*id, i, end_v, signed, *inclusive, b, &[]);
                    self.emit(I::Jmp(done));
                    self.cur = done;
                }
                self.pins.truncate(pins);
            }
            // Text is cut while the loop runs, without building a list.
            TS::ForList(id, TE { k: TK::Rt(n @ ("str_split" | "str_lines" | "str_chars"), args), .. }, b) => {
                let mut held = vec![];
                for a in args {
                    let v = self.own(a);
                    let r = self.reg(Kind::I);
                    self.held.push((Loc::Reg(r), Ty::Str));
                    self.emit(I::Mov(r, v));
                    held.push(r);
                }
                let mode = self.int(match *n {
                    "str_split" => 0,
                    "str_lines" => 1,
                    _ => 2,
                });
                let sep = held.get(1).copied().unwrap_or(held[0]);
                self.f.slots.push(1);
                let slot = self.f.slots.len() - 1;
                let at = self.reg(Kind::I);
                self.emit(I::Slot(at, slot));
                let z = self.int(0);
                self.emit(I::Store(Mem::Var, at, 0, z));
                let mut u = uses(b);
                u.set.insert(*id);
                let pins = self.pin_lists(&u);
                let (head, body, end) = (self.new_block(), self.new_block(), self.new_block());
                self.emit(I::Jmp(head));
                self.cur = head;
                // The previous part goes back to the runtime, which reuses it.
                let p = self.place(self.vars[*id].0);
                let old = self.get(p, &Ty::Str);
                let x = self.rt("str_next", vec![held[0], sep, mode, at, old]);
                self.set(p, x);
                self.emit(I::Br(x, body, end, false));
                self.cur = body;
                self.loops.push((end, head));
                let b = match b.split_last() {
                    Some((TS::Drop(v), rest)) if v == &[*id] => rest,
                    _ => b,
                };
                self.block(b);
                self.loops.pop();
                self.emit(I::Jmp(head));
                self.cur = end;
                self.pins.truncate(pins);
                for r in held {
                    self.release(r, &Ty::Str);
                    let z = self.int(0);
                    self.emit(I::Mov(r, z));
                }
            }
            TS::ForMap(kid, vid, e, b) => {
                let Ty::Map(kt, vt) = e.ty.clone() else { unreachable!() };
                let v = self.own(e);
                let map = self.reg(Kind::I);
                self.held.push((Loc::Reg(map), e.ty.clone()));
                self.emit(I::Mov(map, v));
                let i = self.reg(Kind::I);
                let z = self.int(0);
                self.emit(I::Mov(i, z));
                let mut u = uses(b);
                u.set.insert(*kid);
                u.set.extend(vid);
                let pins = self.pin_lists(&u);
                let (head, body, next, end) = (self.new_block(), self.new_block(), self.new_block(), self.new_block());
                self.emit(I::Jmp(head));
                self.cur = head;
                let n = self.rt("map_next", vec![map, i]);
                self.emit(I::Mov(i, n));
                let z = self.int(0);
                let c = self.bin(BinOp::SLt, n, z);
                self.emit(I::Br(c, end, body, false));
                self.cur = body;
                let a = self.rt("map_entry", vec![map, i]);
                for (id, ty, off) in [(Some(*kid), *kt, 8), (*vid, *vt, 16)] {
                    let Some(id) = id else { continue };
                    let x = self.load(Mem::Elem, kind(&ty), a, off);
                    self.retain(x, &ty);
                    let p = self.place(self.vars[id].0);
                    if ty.is_heap() {
                        let old = self.get(p, &ty);
                        self.release(old, &ty);
                    }
                    self.set(p, x);
                }
                self.loops.push((end, next));
                self.block(b);
                self.loops.pop();
                self.emit(I::Jmp(next));
                self.cur = next;
                let one = self.int(1);
                let n = self.bin(BinOp::Add, i, one);
                self.emit(I::Mov(i, n));
                self.emit(I::Jmp(head));
                self.cur = end;
                self.pins.truncate(pins);
                self.release(map, &e.ty);
                let z = self.int(0);
                self.emit(I::Mov(map, z));
            }
            TS::ForList(id, e, b) => {
                // The loop holds its own reference: changing the list inside
                // the body makes a copy and the loop keeps the original.
                let v = self.own(e);
                let list = self.reg(Kind::I);
                self.held.push((Loc::Reg(list), e.ty.clone()));
                self.emit(I::Mov(list, v));
                let i = self.reg(Kind::I);
                let z = self.int(0);
                self.emit(I::Mov(i, z));
                let ty = self.vars[*id].1.clone();
                let (em, size) = elem_mem(&ty);
                let mut u = uses(b);
                u.set.insert(*id);
                let pins = self.pin_lists(&u);
                let (head, body, next, end) = (self.new_block(), self.new_block(), self.new_block(), self.new_block());
                self.emit(I::Jmp(head));
                self.cur = head;
                let len = self.load(Mem::Head, Kind::I, list, 8);
                let c = self.bin(BinOp::SLt, i, len);
                self.emit(I::Br(c, body, end, false));
                self.cur = body;
                let d = self.load(Mem::Head, Kind::I, list, 24);
                let a = self.reg(Kind::I);
                self.emit(I::Elem(a, d, i, size));
                let x = self.load(em, kind(&ty), a, 0);
                self.retain(x, &ty);
                let p = self.place(self.vars[*id].0);
                if ty.is_heap() {
                    // `continue` can leave the previous element behind.
                    let old = self.get(p, &ty);
                    self.release(old, &ty);
                }
                self.set(p, x);
                self.loops.push((end, next));
                self.block(b);
                self.loops.pop();
                self.emit(I::Jmp(next));
                self.cur = next;
                let one = self.int(1);
                let n = self.bin(BinOp::Add, i, one);
                self.emit(I::Mov(i, n));
                self.emit(I::Jmp(head));
                self.cur = end;
                self.pins.truncate(pins);
                self.release(list, &e.ty);
                let z = self.int(0);
                self.emit(I::Mov(list, z));
            }
            TS::Return(e, _) => {
                if let (Some(e), Some(ret)) = (e, self.ret) {
                    let r = self.own(e);
                    self.emit(I::Mov(ret, r));
                }
                self.emit(I::Jmp(self.exit));
            }
            TS::Break => {
                let b = self.loops.last().unwrap().0;
                self.emit(I::Jmp(b));
            }
            TS::Continue => {
                let b = self.loops.last().unwrap().1;
                self.emit(I::Jmp(b));
            }
            TS::Drop(ids) => {
                if matches!(self.f.blocks[self.cur as usize].last(), Some(I::Jmp(_))) {
                    return;
                }
                for i in ids {
                    let (l, ty) = self.vars[*i].clone();
                    let p = self.place(l);
                    let r = self.get(p, &ty);
                    self.release(r, &ty);
                    let z = self.int(0);
                    self.set(p, z);
                }
            }
        }
    }

    /// In `for j in i + 1..n`, `xs[i]` and `xs[j]` are always different objects:
    /// elements that change are unshared, and nothing else can point at them. So
    /// the fields of `xs[i]` can stay in registers until the loop ends. Returns
    /// the ones to write back: object, field, register.
    fn keep(&mut self, from: &TE, b: &[TS], cand: &[Cand]) -> Vec<(R, usize, R)> {
        let TK::Bin(Op::Add, x, k) = &from.k else { return vec![] };
        let (TK::Local(v), TK::Int(1..)) = (&x.k, &k.k) else { return vec![] };
        let same = |e: &TE| matches!(e.k, TK::Local(w) if w == *v);
        let Some(c) = cand.iter().find(|c| c.object && c.pin.unique && matches!(c.at, At::Fixed(x) if same(x))) else { return vec![] };
        // Only plain calculations, and only these two elements.
        let mut ok = b.iter().all(|s| matches!(s, TS::Set(..)));
        let mut used: Vec<(usize, Ty)> = vec![];
        walk_stmts(b, &mut |e| match &e.k {
            TK::Field(o, i) if o.ty == c.e.ty => match cand.iter().find(|c| std::ptr::eq(c.e, &**o)) {
                Some(d) if d.object && d.list == c.list => match d.at {
                    At::Fixed(x) if same(x) => {
                        if !used.iter().any(|u| u.0 == *i) {
                            used.push((*i, e.ty.clone()));
                        }
                    }
                    At::Var => {}
                    _ => ok = false,
                },
                _ => ok = false,
            },
            TK::Call(..) | TK::Rt(..) | TK::ListOp(..) | TK::MutArg(_) | TK::Parallel(..) | TK::Each(..) | TK::CallPtr(..) | TK::Variant(..) => ok = false,
            _ => {}
        });
        let Some(Some(r)) = self.safe.get(&(c.e as *const TE)).copied() else { return vec![] };
        if !ok {
            return vec![];
        }
        let mut out = vec![];
        for (i, ty) in used {
            let x = self.load(Mem::Field, kind(&ty), r, 8 + 8 * i as i32);
            let q = self.reg(kind(&ty));
            self.emit(I::Mov(q, x));
            self.kept.insert((r, i), q);
            let set = b.iter().any(|s| matches!(s, TS::Set(t, ..) if matches!(&t.k, TK::Field(o, n)
                if *n == i && self.safe.get(&(&**o as *const TE)) == Some(&Some(r)))));
            if set {
                out.push((r, i, q));
            }
        }
        out
    }

    /// Reads the addresses of struct elements once, making them unshared if needed.
    fn objects(&mut self, v: &[&Cand]) {
        let mut have: Vec<(usize, String, R)> = vec![];
        for c in v {
            let key = shape(c.i);
            let r = match have.iter().find(|h| h.0 == c.list && h.1 == key) {
                Some(h) => h.2,
                None => {
                    let i = self.unchecked(c.i);
                    let a = self.reg(Kind::I);
                    self.emit(I::Elem(a, c.pin.data, i, 8));
                    let r = if c.pin.unique { self.unique(Place::Addr(Mem::Elem, a, 0), &c.e.ty) } else { self.load(Mem::Elem, Kind::I, a, 0) };
                    have.push((c.list, key, r));
                    r
                }
            };
            self.safe.insert(c.e, Some(r));
        }
    }

    fn range_loop(&mut self, id: usize, i: R, end_v: R, signed: bool, inclusive: bool, b: &[TS], objects: &[&Cand]) {
        let (head, body, next, end) = (self.new_block(), self.new_block(), self.new_block(), self.new_block());
        self.emit(I::Jmp(head));
        self.cur = head;
        let op = match (inclusive, signed) {
            (false, true) => BinOp::SLt,
            (false, false) => BinOp::ULt,
            (true, true) => BinOp::SLe,
            (true, false) => BinOp::ULe,
        };
        let c = self.bin(op, i, end_v);
        self.emit(I::Br(c, body, end, false));
        self.cur = body;
        let p = self.place(self.vars[id].0);
        self.set(p, i);
        self.objects(objects);
        self.loops.push((end, next));
        self.block(b);
        self.loops.pop();
        self.emit(I::Jmp(next));
        self.cur = next;
        if inclusive {
            // Stop before stepping past the largest integer.
            let c = self.bin(BinOp::Eq, i, end_v);
            let step = self.new_block();
            self.emit(I::Br(c, end, step, false));
            self.cur = step;
        }
        let one = self.int(1);
        let n = self.bin(BinOp::Add, i, one);
        self.emit(I::Mov(i, n));
        self.emit(I::Jmp(head));
        self.cur = end;
    }

    /// The value inside a non-empty optional, owned.
    fn unwrap(&mut self, v: (R, bool), opt: &Ty) -> R {
        let Ty::Opt(inner) = opt else { unreachable!() };
        if !boxed(inner) {
            if !v.1 {
                self.retain(v.0, inner);
            }
            return v.0;
        }
        let x = self.load(Mem::Field, kind(inner), v.0, 8);
        self.retain(x, inner);
        self.drop_if(v, opt);
        x
    }

    // ---- expressions ----

    fn arith(&mut self, op: Op, a: R, b: R, ty: &Ty, pos: i64, eb: &TE) -> R {
        if *ty == Ty::F64 {
            let o = match op {
                Op::Add => BinOp::FAdd,
                Op::Sub => BinOp::FSub,
                Op::Mul => BinOp::FMul,
                Op::Div => BinOp::FDiv,
                _ => {
                    let r = self.reg(Kind::F);
                    self.emit(I::Rt(Some(r), "fmod", vec![a, b]));
                    return r;
                }
            };
            return self.bin(o, a, b);
        }
        let signed = *ty == Ty::I64;
        if op.is_bits() {
            let o = match op {
                Op::BitAnd => BinOp::And,
                Op::BitOr => BinOp::Or,
                Op::BitXor => BinOp::Xor,
                Op::Shl => BinOp::Shl,
                _ if signed => BinOp::AShr,
                _ => BinOp::LShr,
            };
            if matches!(op, Op::Shl | Op::Shr) && !matches!(eb.k, TK::Int(n) if (0..64).contains(&n)) {
                let m = self.int(63);
                let c = self.bin(BinOp::ULt, m, b);
                self.panic_if(c, 6, pos);
            }
            return self.bin(o, a, b);
        }
        let o = match op {
            Op::Add => BinOp::Add,
            Op::Sub => BinOp::Sub,
            Op::Mul => BinOp::Mul,
            Op::Div if signed => BinOp::SDiv,
            Op::Div => BinOp::UDiv,
            _ if signed => BinOp::SRem,
            _ => BinOp::URem,
        };
        if matches!(o, BinOp::Add | BinOp::Sub | BinOp::Mul) {
            let (r, c) = (self.reg(Kind::I), self.reg(Kind::I));
            self.emit(I::Over(o, signed, r, a, b, c));
            self.panic_if(c, 1, pos);
            return r;
        }
        // A plain non-zero divisor needs no checks.
        if matches!(eb.k, TK::Int(n) if n != 0 && n != -1) {
            return self.bin(o, a, b);
        }
        let z = self.int(0);
        let c = self.bin(BinOp::Eq, b, z);
        self.panic_if(c, 2, pos);
        if signed {
            // The smallest integer divided by -1 does not fit, and traps in hardware.
            let (m, k) = (self.int(-1), self.int(i64::MIN));
            let (x, y) = (self.bin(BinOp::Eq, b, m), self.bin(BinOp::Eq, a, k));
            let c = self.bin(BinOp::And, x, y);
            self.panic_if(c, 1, pos);
        }
        self.bin(o, a, b)
    }

    fn unit(&mut self, e: &TE) {
        match &e.k {
            TK::Rt(n, args) => {
                let v = self.all(&args.iter().collect::<Vec<_>>());
                self.rt0(n, v.iter().map(|x| x.0).collect());
                for (x, a) in v.into_iter().zip(args) {
                    self.drop_if(x, &a.ty);
                }
            }
            TK::Call(n, args) => {
                self.call(n, args, None);
            }
            TK::ListOp(n, args) => {
                self.list_op(n, args, e);
            }
            TK::Parallel(n, args) => {
                self.parallel(n, args, &Ty::Unit);
            }
            TK::CallPtr(f, args) => {
                self.call_ptr(f, args, None);
            }
            TK::Each(k, a, i, b) => {
                self.each(k, a, *i, b, e);
            }
            _ => unreachable!("only calls return nothing"),
        }
    }

    fn call(&mut self, n: &str, args: &[TE], ret: Option<R>) {
        let plain: Vec<&TE> = args.iter().filter(|a| !matches!(a.k, TK::MutArg(_))).collect();
        let any_mut = plain.len() < args.len();
        let mut vals = self.all(&plain);
        if any_mut {
            // Hold borrowed arguments while the callee may change their owner.
            for (v, e) in vals.iter_mut().zip(&plain) {
                if e.ty.is_heap() && !v.1 {
                    self.retain(v.0, &e.ty);
                    v.1 = true;
                }
            }
        }
        let mut it = vals.iter();
        let mut regs = vec![];
        for a in args {
            if let TK::MutArg(x) = &a.k {
                let r = match self.place_of(x) {
                    Place::Addr(_, b, 0) => b,
                    Place::Addr(_, b, o) => {
                        let o = self.int(o as i64);
                        self.bin(BinOp::Add, b, o)
                    }
                    Place::Reg(_) => unreachable!("addressed variables live in slots"),
                };
                regs.push(r);
            } else {
                regs.push(it.next().unwrap().0);
            }
        }
        self.emit(I::Call(ret, n.into(), regs));
        for (v, e) in vals.into_iter().zip(plain) {
            self.drop_if(v, &e.ty);
        }
    }

    /// Calls `n` for each element of the first argument, on all processor cores.
    fn parallel(&mut self, n: &str, args: &[TE], ty: &Ty) -> R {
        let ret = match ty {
            Ty::List(t) => Some((**t).clone()),
            _ => None,
        };
        let Ty::List(elem) = &args[0].ty else { unreachable!() };
        // Without a name the function is the second argument.
        let outer = if n.is_empty() { format!("<parallel {:?} {:?}>", kind(elem), ret.as_ref().map(kind)) } else { format!("<parallel {n}>") };
        if !self.prog.funs.iter().any(|f| f.name == outer) {
            // (arguments, element, address of the result): the form the runtime calls.
            let mut f = Fun { name: outer.clone(), params: vec![0, 1, 2], ret: None, regs: vec![Kind::I; 3], slots: vec![], blocks: vec![vec![]], outside: true };
            let reg = |f: &mut Fun, k: Kind| {
                f.regs.push(k);
                f.regs.len() as R - 1
            };
            let mut v = vec![1];
            if kind(elem) == Kind::F {
                v[0] = reg(&mut f, Kind::F);
                f.blocks[0].push(I::Un(UnOp::BitsF, v[0], 1));
            }
            for (i, a) in args.iter().enumerate().skip(1) {
                let r = reg(&mut f, kind(&a.ty));
                f.blocks[0].push(I::Load(Mem::Var, r, 0, 16 * i as i32));
                v.push(r);
            }
            let r = ret.as_ref().map(|t| reg(&mut f, kind(t)));
            if n.is_empty() {
                let code = reg(&mut f, Kind::I);
                f.blocks[0].push(I::Load(Mem::Field, code, v[1], 8));
                f.blocks[0].push(I::CallPtr(r, code, vec![v[1], v[0]]));
            } else {
                f.blocks[0].push(I::Call(r, n.into(), v));
            }
            f.blocks[0].extend(r.map(|r| I::Store(Mem::Var, 2, 0, r)));
            f.blocks[0].push(I::Ret(None));
            self.prog.funs.push(f);
        }
        let v = self.all(&args.iter().collect::<Vec<_>>());
        self.f.slots.push(2 * args.len());
        let at = self.reg(Kind::I);
        self.emit(I::Slot(at, self.f.slots.len() - 1));
        for (i, (x, a)) in v.iter().zip(args).enumerate() {
            let t = self.tid(&a.ty);
            self.emit(I::Store(Mem::Var, at, 16 * i as i32, x.0));
            self.emit(I::Store(Mem::Var, at, 16 * i as i32 + 8, t));
        }
        let f = self.reg(Kind::I);
        self.emit(I::Addr(f, outer));
        let count = self.int(args.len() as i64);
        let et = self.tid(elem);
        let rt = match &ret {
            Some(t) => self.tid(t),
            None => self.int(-1),
        };
        let r = self.rt("parallel", vec![f, at, count, et, rt]);
        for (x, a) in v.into_iter().zip(args) {
            self.drop_if(x, &a.ty);
        }
        r
    }

    /// Adds a value that is owned to a list that nobody shares.
    fn push(&mut self, l: R, v: R, elem: &Ty) {
        let (em, size) = elem_mem(elem);
        let len = self.load(Mem::Head, Kind::I, l, 8);
        let cap = self.load(Mem::Head, Kind::I, l, 16);
        let c = self.bin(BinOp::Eq, len, cap);
        self.when(c, true, |s| s.rt0("list_grow", vec![l]));
        let d = self.load(Mem::Head, Kind::I, l, 24);
        let a = self.reg(Kind::I);
        self.emit(I::Elem(a, d, len, size));
        self.emit(I::Store(em, a, 0, v));
        let one = self.int(1);
        let n = self.bin(BinOp::Add, len, one);
        self.emit(I::Store(Mem::Head, l, 8, n));
    }

    /// A function as a value: its code, and what it takes with it.
    fn closure(&mut self, code: String, have: &[TE]) -> R {
        let regs: Vec<R> = have.iter().map(|x| self.own(x)).collect();
        let n = self.int(2 + have.len() as i64);
        let s = self.rt("new_struct", vec![n]);
        let a = self.reg(Kind::I);
        self.emit(I::Addr(a, code));
        self.emit(I::Store(Mem::Field, s, 8, a));
        let t = self.tid(&Ty::Env(have.iter().map(|x| x.ty.clone()).collect()));
        self.emit(I::Store(Mem::Field, s, 16, t));
        for (i, r) in regs.into_iter().enumerate() {
            self.emit(I::Store(Mem::Field, s, 24 + 8 * i as i32, r));
        }
        s
    }

    /// The code with which the runtime calls a function without parameters.
    fn caller(&mut self, f: &Ty) -> R {
        let Ty::Fn(_, ret) = f else { unreachable!() };
        let ret = (**ret != Ty::Unit).then_some(&**ret);
        let outer = format!("<bg {:?}>", ret.map(kind));
        if !self.prog.funs.iter().any(|f| f.name == outer) {
            // (function, address of the result): the form the runtime calls.
            let mut regs = vec![Kind::I; 3];
            regs.extend(ret.map(kind));
            let r = ret.map(|_| 3);
            let mut code = vec![I::Load(Mem::Field, 2, 0, 8), I::CallPtr(r, 2, vec![0])];
            code.extend(r.map(|r| I::Store(Mem::Var, 1, 0, r)));
            code.push(I::Ret(None));
            self.prog.funs.push(Fun { name: outer.clone(), params: vec![0, 1], ret: None, regs, slots: vec![], blocks: vec![code], outside: true });
        }
        let a = self.reg(Kind::I);
        self.emit(I::Addr(a, outer));
        a
    }

    /// `bg f()`: hands the function to a thread. Gives the task.
    fn background(&mut self, f: &TE) -> R {
        let a = self.caller(&f.ty);
        let ret = match &f.ty {
            Ty::Fn(_, r) if **r != Ty::Unit => Some(&**r),
            _ => None,
        };
        let v = self.expr(f);
        let t = self.tid(&f.ty);
        let rt = match ret {
            Some(t) => self.tid(t),
            None => self.int(-1),
        };
        let r = self.rt("task_start", vec![a, v.0, t, rt]);
        self.drop_if(v, &f.ty);
        r
    }

    fn call_ptr(&mut self, f: &TE, args: &[TE], ret: Option<R>) {
        let mut all = vec![f];
        all.extend(args);
        let v = self.all(&all);
        // A function gets itself as its first argument: there it finds the values it needs.
        let code = self.load(Mem::Field, Kind::I, v[0].0, 8);
        self.emit(I::CallPtr(ret, code, v.iter().map(|x| x.0).collect()));
        for (x, a) in v.into_iter().zip(all) {
            self.drop_if(x, &a.ty);
        }
    }

    /// `sort`, `map` and `filter`: computes `body` with every element in local `id`.
    fn each(&mut self, what: &str, xs: &TE, id: usize, body: &TE, e: &TE) -> Option<R> {
        let hold = |l: &mut Self, v: R, ty: &Ty| {
            let r = l.reg(Kind::I);
            l.held.push((Loc::Reg(r), ty.clone()));
            l.emit(I::Mov(r, v));
            r
        };
        let v = self.own(xs);
        let list = hold(self, v, &xs.ty);
        let keep = what == "filter" || what == "some";
        let made = if keep { self.vars[id].1.clone() } else { body.ty.clone() };
        let made_list = Ty::List(Box::new(made.clone()));
        let (zero, stride) = (self.int(0), self.int(elem_mem(&made).1));
        let v = self.rt("new_list", vec![zero, stride]);
        let out = hold(self, v, &made_list);
        let i = self.reg(Kind::I);
        self.emit(I::Mov(i, zero));
        let ty = self.vars[id].1.clone();
        let (em, size) = elem_mem(&ty);
        let (head, code, end) = (self.new_block(), self.new_block(), self.new_block());
        self.emit(I::Jmp(head));
        self.cur = head;
        let len = self.load(Mem::Head, Kind::I, list, 8);
        let c = self.bin(BinOp::SLt, i, len);
        self.emit(I::Br(c, code, end, false));
        self.cur = code;
        let d = self.load(Mem::Head, Kind::I, list, 24);
        let a = self.reg(Kind::I);
        self.emit(I::Elem(a, d, i, size));
        let x = self.load(em, kind(&ty), a, 0);
        self.retain(x, &ty);
        let p = self.place(self.vars[id].0);
        if ty.is_heap() {
            let old = self.get(p, &ty);
            self.release(old, &ty);
        }
        self.set(p, x);
        if keep {
            let (c, _) = self.expr(body);
            self.when(c, false, |l| {
                let p = l.place(l.vars[id].0);
                let x = l.get(p, &ty);
                l.retain(x, &ty);
                l.push(out, x, &ty);
                if what == "some" {
                    l.emit(I::Jmp(end));
                    l.cur = l.new_block();
                }
            });
        } else {
            let v = self.own(body);
            self.push(out, v, &made);
        }
        let one = self.int(1);
        let n = self.bin(BinOp::Add, i, one);
        self.emit(I::Mov(i, n));
        self.emit(I::Jmp(head));
        self.cur = end;
        let zero = self.int(0);
        if ty.is_heap() {
            let p = self.place(self.vars[id].0);
            let old = self.get(p, &ty);
            self.release(old, &ty);
            self.set(p, zero);
        }
        self.release(list, &xs.ty);
        self.emit(I::Mov(list, zero));
        if what == "sort" {
            let p = self.place_of(xs);
            let l = self.unique(p, &xs.ty);
            let t = self.tid(&made);
            self.rt0("list_sort_by", vec![l, out, t]);
            self.release(out, &made_list);
            self.emit(I::Mov(out, zero));
            return None;
        }
        let r = self.reg(Kind::I);
        self.emit(I::Mov(r, out));
        self.emit(I::Mov(out, zero));
        debug_assert!(e.ty == made_list);
        Some(r)
    }

    fn list_op(&mut self, n: &str, args: &[TE], e: &TE) -> Option<R> {
        let lt = args[0].ty.clone();
        if let Ty::Map(..) = lt {
            let key = args.get(1).map(|k| (self.expr(k), &k.ty));
            let p = self.place_of(&args[0]);
            let m = self.unique(p, &lt);
            let t = self.tid(&lt);
            let Some((k, kt)) = key else {
                self.rt0("map_clear", vec![m, t]);
                return None;
            };
            let r = self.rt("map_remove", vec![m, k.0, t]);
            self.drop_if(k, kt);
            return Some(r);
        }
        let Ty::List(elem) = &lt else { unreachable!() };
        let vals: Vec<R> = args[1..].iter().map(|a| self.own(a)).collect();
        let (em, size) = elem_mem(elem);
        let p = self.place_of(&args[0]);
        let l = self.unique(p, &lt);
        match n {
            "push" => {
                self.push(l, vals[0], elem);
                None
            }
            "pop" => {
                let out = self.reg(Kind::I);
                let z = self.int(0);
                self.emit(I::Mov(out, z));
                let len = self.load(Mem::Head, Kind::I, l, 8);
                self.when(len, false, |s| {
                    let one = s.int(1);
                    let n = s.bin(BinOp::Sub, len, one);
                    s.emit(I::Store(Mem::Head, l, 8, n));
                    let d = s.load(Mem::Head, Kind::I, l, 24);
                    let a = s.reg(Kind::I);
                    s.emit(I::Elem(a, d, n, size));
                    let v = s.load(em, Kind::I, a, 0);
                    let v = if boxed(elem) { s.make_box(v) } else { v };
                    s.emit(I::Mov(out, v));
                });
                Some(out)
            }
            "remove" => {
                let r = self.rt("list_remove", vec![l, vals[0], vals[1]]);
                Some(if kind(&e.ty) == Kind::F { self.un(UnOp::BitsF, r) } else { r })
            }
            "insert" => {
                let v = self.bits(vals[1]);
                self.rt0("list_insert", vec![l, vals[0], v, vals[2]]);
                None
            }
            "reverse" => {
                self.rt0("list_reverse", vec![l]);
                None
            }
            _ => {
                let t = self.tid(elem);
                self.rt0(if n == "sort" { "list_sort" } else { "list_clear" }, vec![l, t]);
                None
            }
        }
    }

    fn make_box(&mut self, v: R) -> R {
        let one = self.int(1);
        let b = self.rt("new_struct", vec![one]);
        self.emit(I::Store(Mem::Field, b, 8, v));
        b
    }

    /// Yields the value and whether the caller owns it. Only heap values are ever owned.
    fn expr(&mut self, e: &TE) -> (R, bool) {
        let heap = e.ty.is_heap();
        let pos = pack(e.pos);
        match &e.k {
            TK::Int(n) => (self.int(*n), false),
            TK::Bool(b) => (self.int(*b as i64), false),
            TK::None => (self.int(0), false),
            TK::Float(x) => {
                let r = self.reg(Kind::F);
                self.emit(I::Float(r, *x));
                (r, false)
            }
            TK::Str(s) => {
                let n = self.lit_ids.len();
                let id = *self.lit_ids.entry(s.clone()).or_insert(n);
                if id == self.prog.lits.len() {
                    self.prog.lits.push(s.clone());
                }
                let r = self.reg(Kind::I);
                self.emit(I::Lit(r, id));
                (r, false)
            }
            TK::Local(_) => {
                let p = self.place_of(e);
                (self.get(p, &e.ty), false)
            }
            TK::Some(x) => {
                let v = self.own(x);
                (if boxed(&x.ty) { self.make_box(v) } else { v }, true)
            }
            TK::List(v) => {
                let regs: Vec<R> = v.iter().map(|x| self.own(x)).collect();
                let n = self.int(v.len() as i64);
                let (em, size) = v.first().map_or((Mem::Elem, 8), |x| elem_mem(&x.ty));
                let stride = self.int(if e.ty == Ty::List(Box::new(Ty::Bool)) { 1 } else { size });
                let l = self.rt("new_list", vec![n, stride]);
                if !v.is_empty() {
                    let d = self.load(Mem::Head, Kind::I, l, 24);
                    for (i, r) in regs.into_iter().enumerate() {
                        self.emit(I::Store(em, d, size as i32 * i as i32, r));
                    }
                    self.emit(I::Store(Mem::Head, l, 8, n));
                }
                (l, true)
            }
            TK::Fill(x, n) => {
                let v = self.all(&[x, n]);
                let b = self.bits(v[0].0);
                let h = self.int(x.ty.is_heap() as i64);
                let p = self.int(pos);
                let size = self.int(elem_mem(&x.ty).1);
                let r = self.rt("list_fill", vec![b, v[1].0, h, size, p]);
                self.drop_if(v[0], &x.ty);
                (r, true)
            }
            TK::Struct(v) => {
                let regs: Vec<R> = v.iter().map(|x| self.own(x)).collect();
                let n = self.int(v.len() as i64);
                let s = self.rt("new_struct", vec![n]);
                for (i, r) in regs.into_iter().enumerate() {
                    self.emit(I::Store(Mem::Field, s, 8 + 8 * i as i32, r));
                }
                (s, true)
            }
            TK::Variant(tag, v, size) => {
                let regs: Vec<R> = v.iter().map(|x| self.own(x)).collect();
                let n = self.int(1 + *size as i64);
                let s = self.rt("new_struct", vec![n]);
                let t = self.int(*tag as i64);
                self.emit(I::Store(Mem::Field, s, 8, t));
                for (i, r) in regs.iter().enumerate() {
                    self.emit(I::Store(Mem::Field, s, 16 + 8 * i as i32, *r));
                }
                for i in regs.len()..*size {
                    let z = self.int(0);
                    self.emit(I::Store(Mem::Field, s, 16 + 8 * i as i32, z));
                }
                (s, true)
            }
            TK::FnRef(n) => {
                let Ty::Fn(ps, ret) = &e.ty else { unreachable!() };
                // The same function with one more parameter, for itself.
                let outer = format!("<value {n}>");
                if !self.prog.funs.iter().any(|f| f.name == outer) {
                    let mut regs = vec![Kind::I];
                    regs.extend(ps.iter().map(kind));
                    let params: Vec<R> = (0..regs.len() as R).collect();
                    let ret = (**ret != Ty::Unit).then(|| kind(ret));
                    let r = ret.map(|k| {
                        regs.push(k);
                        regs.len() as R - 1
                    });
                    let code = vec![I::Call(r, n.clone(), params[1..].to_vec()), I::Ret(r)];
                    self.prog.funs.push(Fun { name: outer.clone(), params, ret, regs, slots: vec![], blocks: vec![code], outside: false });
                }
                (self.closure(outer, &[]), true)
            }
            TK::Closure(n, have) => (self.closure(n.clone(), have), true),
            TK::Captured(i) => {
                let Loc::Reg(me) = self.vars[0].0 else { unreachable!("a function is no `mut` parameter") };
                (if *i < 0 { me } else { self.load(Mem::Field, kind(&e.ty), me, 24 + 8 * *i as i32) }, false)
            }
            TK::Try(_) => unreachable!("`lift` has replaced it"),
            TK::CallPtr(f, args) => {
                let r = self.reg(kind(&e.ty));
                self.call_ptr(f, args, Some(r));
                (r, heap)
            }
            TK::Each(k, a, i, b) => (self.each(k, a, *i, b, e).unwrap(), true),
            TK::Inline("bg", f) => (self.background(&f[0]), true),
            TK::Inline("task_wait", t) => {
                let v = self.expr(&t[0]);
                let mut r = self.rt("task_wait", vec![v.0]);
                self.drop_if(v, &t[0].ty);
                if e.ty == Ty::F64 {
                    r = self.un(UnOp::BitsF, r);
                }
                (r, heap)
            }
            TK::Const(n, v) => {
                let id = self.prog.consts.iter().position(|c| c == n).unwrap_or_else(|| {
                    self.prog.consts.push(n.clone());
                    self.prog.consts.len() - 1
                });
                let (r, id) = (self.reg(Kind::I), self.int(self.types.first as i64 + id as i64));
                let have = self.rt("const_get", vec![id]);
                self.emit(I::Mov(r, have));
                let t = self.tid(&e.ty);
                let zero = self.int(0);
                let none = self.bin(BinOp::Eq, r, zero);
                self.when(none, true, |l| {
                    let x = l.own(v);
                    let x = l.rt("const_set", vec![id, x, t]);
                    l.emit(I::Mov(r, x));
                });
                (r, false)
            }
            TK::Parallel(n, args) => (self.parallel(n, args, &e.ty), true),
            TK::Map(v) => {
                let m = self.reg(Kind::I);
                let r = self.rt("map_new", vec![]);
                self.emit(I::Mov(m, r));
                let t = self.tid(&e.ty);
                for x in v.chunks(2) {
                    let (key, val) = (self.expr(&x[0]), self.own(&x[1]));
                    let a = self.rt("map_slot", vec![m, key.0, t]);
                    let ty = &x[1].ty;
                    let old = self.load(Mem::Elem, kind(ty), a, 0);
                    self.emit(I::Store(Mem::Elem, a, 0, val));
                    self.release(old, ty);
                    self.drop_if(key, &x[0].ty);
                }
                (m, true)
            }
            TK::Neg(x) => {
                let (r, _) = self.expr(x);
                if x.ty == Ty::F64 {
                    return (self.un(UnOp::FNeg, r), false);
                }
                let z = self.int(0);
                (self.arith(Op::Sub, z, r, &Ty::I64, pos, x), false)
            }
            TK::Not(x) => {
                let (r, _) = self.expr(x);
                let one = self.int(1);
                (self.bin(BinOp::Xor, r, one), false)
            }
            TK::Bin(Op::And | Op::Or, a, b) => {
                let is_and = matches!(e.k, TK::Bin(Op::And, ..));
                let out = self.reg(Kind::I);
                let (x, _) = self.expr(a);
                self.emit(I::Mov(out, x));
                let (more, end) = (self.new_block(), self.new_block());
                self.emit(if is_and { I::Br(x, more, end, false) } else { I::Br(x, end, more, false) });
                self.cur = more;
                let (y, _) = self.expr(b);
                self.emit(I::Mov(out, y));
                self.emit(I::Jmp(end));
                self.cur = end;
                (out, false)
            }
            TK::Pick(c, a, b) => {
                let out = self.reg(kind(&e.ty));
                let (x, _) = self.expr(c);
                let (t, f, end) = (self.new_block(), self.new_block(), self.new_block());
                self.emit(I::Br(x, t, f, false));
                for (block, v) in [(t, a), (f, b)] {
                    self.cur = block;
                    let r = self.own(v);
                    self.emit(I::Mov(out, r));
                    self.emit(I::Jmp(end));
                }
                self.cur = end;
                (out, heap)
            }
            // `m.get(k) ?? default` looks straight into the map.
            TK::Bin(Op::Else, a, b) if matches!(a.k, TK::Inline("map_get", _)) => {
                let TK::Inline(_, args) = &a.k else { unreachable!() };
                let v = self.all(&[&args[0], &args[1]]);
                let f = if args[1].ty == Ty::Str { "map_find_str" } else { "map_find" };
                let p = self.rt(f, vec![v[0].0, v[1].0]);
                let out = self.reg(kind(&e.ty));
                let (t, f, end) = (self.new_block(), self.new_block(), self.new_block());
                self.emit(I::Br(p, t, f, false));
                self.cur = t;
                let x = self.load(Mem::Elem, kind(&e.ty), p, 0);
                self.retain(x, &e.ty);
                self.emit(I::Mov(out, x));
                self.drop_if(v[0], &args[0].ty);
                self.drop_if(v[1], &args[1].ty);
                self.emit(I::Jmp(end));
                self.cur = f;
                self.drop_if(v[0], &args[0].ty);
                self.drop_if(v[1], &args[1].ty);
                let y = self.own(b);
                self.emit(I::Mov(out, y));
                self.emit(I::Jmp(end));
                self.cur = end;
                (out, heap)
            }
            TK::Bin(Op::Else, a, b) => {
                let out = self.reg(kind(&e.ty));
                let v = self.expr(a);
                let (t, f, end) = (self.new_block(), self.new_block(), self.new_block());
                self.emit(I::Br(v.0, t, f, false));
                self.cur = t;
                let x = self.unwrap(v, &a.ty);
                self.emit(I::Mov(out, x));
                self.emit(I::Jmp(end));
                self.cur = f;
                let y = self.own(b);
                self.emit(I::Mov(out, y));
                self.emit(I::Jmp(end));
                self.cur = end;
                (out, heap)
            }
            TK::Bin(op, a, b) if op.is_cmp() => (self.compare(*op, a, b), false),
            TK::Bin(op, a, b) => {
                let v = self.all(&[a, b]);
                if e.ty == Ty::Str {
                    let r = self.rt("concat", vec![v[0].0, v[1].0]);
                    self.drop_if(v[0], &a.ty);
                    self.drop_if(v[1], &b.ty);
                    return (r, true);
                }
                if let Ty::List(elem) = &e.ty {
                    let t = self.tid(elem);
                    let r = self.rt("list_concat", vec![v[0].0, v[1].0, t]);
                    self.drop_if(v[0], &a.ty);
                    self.drop_if(v[1], &b.ty);
                    return (r, true);
                }
                (self.arith(*op, v[0].0, v[1].0, &e.ty, pos, b), false)
            }
            TK::Call(n, args) => {
                let r = self.reg(kind(&e.ty));
                self.call(n, args, Some(r));
                (r, heap)
            }
            TK::MutArg(_) => unreachable!("handled by call"),
            TK::Rt(n, args) => {
                let v = self.all(&args.iter().collect::<Vec<_>>());
                let r = self.reg(kind(&e.ty));
                let mut regs: Vec<R> = v.iter().map(|x| x.0).collect();
                // `page.run(port, f)`: visits come from other threads.
                if let Some(f) = args.last().filter(|a| matches!(a.ty, Ty::Fn(..))) {
                    regs.push(self.caller(&f.ty));
                }
                self.emit(I::Rt(Some(r), n, regs));
                for (x, a) in v.into_iter().zip(args) {
                    self.drop_if(x, &a.ty);
                }
                (r, heap)
            }
            TK::ListOp(n, args) => (self.list_op(n, args, e).unwrap(), heap),
            TK::Inline(n, args) => self.inline(n, args, e),
            TK::Index(b, i) if matches!(b.ty, Ty::Map(..)) => {
                let v = self.all(&[b, i]);
                let (t, p) = (self.tid(&b.ty), self.int(pos));
                let a = self.rt("map_at", vec![v[0].0, v[1].0, t, p]);
                let r = self.load(Mem::Elem, kind(&e.ty), a, 0);
                let out = self.out_of(r, v[0], &b.ty, &e.ty);
                self.drop_if(v[1], &i.ty);
                out
            }
            TK::Index(b, i) => {
                let m = elem_mem(&e.ty).0;
                if let Some(p) = self.pin(b) {
                    let a = self.pinned_elem(p, e, i);
                    return (self.load(m, kind(&e.ty), a, 0), false);
                }
                let v = self.all(&[b, i]);
                let a = self.elem_addr(v[0].0, v[1].0, pos, &e.ty);
                let r = self.load(m, kind(&e.ty), a, 0);
                self.out_of(r, v[0], &b.ty, &e.ty)
            }
            TK::Field(b, i) => {
                if let Some(Some(r)) = self.safe.get(&(&**b as *const TE)) {
                    let r = *r;
                    if let Some(q) = self.kept.get(&(r, *i)) {
                        return (*q, false);
                    }
                    return (self.load(Mem::Field, kind(&e.ty), r, 8 + 8 * *i as i32), false);
                }
                let v = self.expr(b);
                let r = self.load(Mem::Field, kind(&e.ty), v.0, 8 + 8 * *i as i32);
                self.out_of(r, v, &b.ty, &e.ty)
            }
            TK::ToStr(x, prec, quote) => {
                let v = self.expr(x);
                let r = if let Some(p) = prec {
                    let p = self.int(*p as i64);
                    self.rt("f64_str", vec![v.0, p])
                } else {
                    let b = self.bits(v.0);
                    let (t, q) = (self.tid(&x.ty), self.int(*quote as i64));
                    self.rt("to_str", vec![b, t, q])
                };
                self.drop_if(v, &x.ty);
                (r, true)
            }
            TK::Concat(parts) => {
                // Plain integers are written straight into the result.
                let mut ints = 0i64;
                let mut from: Vec<&TE> = vec![];
                for (i, p) in parts.iter().enumerate() {
                    from.push(match &p.k {
                        TK::ToStr(x, None, _) if x.ty == Ty::I64 && parts.len() <= 16 => {
                            ints |= 1 << i;
                            x
                        }
                        _ => p,
                    });
                }
                let v = self.all(&from);
                self.f.slots.push(v.len());
                let a = self.reg(Kind::I);
                self.emit(I::Slot(a, self.f.slots.len() - 1));
                for (i, x) in v.iter().enumerate() {
                    self.emit(I::Store(Mem::Var, a, 8 * i as i32, x.0));
                }
                let n = self.int(v.len() as i64);
                let ints = self.int(ints);
                let r = self.rt("concat_n", vec![a, n, ints]);
                for x in v {
                    self.drop_if(x, &Ty::Str);
                }
                (r, true)
            }
        }
    }

    /// A part read out of `base`: kept alive if `base` was temporary.
    fn out_of(&mut self, r: R, base: (R, bool), bt: &Ty, ty: &Ty) -> (R, bool) {
        if !base.1 {
            return (r, false);
        }
        self.retain(r, ty);
        self.release(base.0, bt);
        (r, ty.is_heap())
    }

    fn compare(&mut self, op: Op, a: &TE, b: &TE) -> R {
        let v = self.all(&[a, b]);
        let (mut x, mut y) = (v[0].0, v[1].0);
        let not = |l: &mut Self, r: R| {
            let one = l.int(1);
            l.bin(BinOp::Xor, r, one)
        };
        let is_none = matches!(a.k, TK::None) || matches!(b.k, TK::None);
        let r = if a.ty.is_num() || a.ty == Ty::Bool || is_none {
            if matches!(op, Op::Gt | Op::Ge) {
                std::mem::swap(&mut x, &mut y);
            }
            let (f, u) = (a.ty == Ty::F64, a.ty == Ty::U64);
            let o = match op {
                Op::Eq if f => BinOp::FEq,
                Op::Ne if f => BinOp::FNe,
                Op::Lt | Op::Gt if f => BinOp::FLt,
                Op::Le | Op::Ge if f => BinOp::FLe,
                Op::Eq => BinOp::Eq,
                Op::Ne => BinOp::Ne,
                Op::Lt | Op::Gt if u => BinOp::ULt,
                Op::Le | Op::Ge if u => BinOp::ULe,
                Op::Lt | Op::Gt => BinOp::SLt,
                _ => BinOp::SLe,
            };
            self.bin(o, x, y)
        } else if matches!(op, Op::Eq | Op::Ne) {
            let t = self.tid(&a.ty);
            let r = self.rt("eq", vec![x, y, t]);
            if op == Op::Ne { not(self, r) } else { r }
        } else {
            let c = self.rt("str_cmp", vec![x, y]);
            let z = self.int(0);
            match op {
                Op::Lt => self.bin(BinOp::SLt, c, z),
                Op::Le => self.bin(BinOp::SLe, c, z),
                Op::Gt => self.bin(BinOp::SLt, z, c),
                _ => self.bin(BinOp::SLe, z, c),
            }
        };
        self.drop_if(v[0], &a.ty);
        self.drop_if(v[1], &b.ty);
        r
    }

    fn inline(&mut self, n: &str, args: &[TE], e: &TE) -> (R, bool) {
        if let ("list_len", Some(p)) = (n, self.pin(&args[0])) {
            return (p.len, false);
        }
        let v = self.all(&args.iter().collect::<Vec<_>>());
        let x = v[0].0;
        let pos = pack(e.pos);
        let float = |l: &mut Self, x: f64| {
            let r = l.reg(Kind::F);
            l.emit(I::Float(r, x));
            r
        };
        let r = match n {
            "sqrt" => self.un(UnOp::Sqrt, x),
            "floor" => self.un(UnOp::Floor, x),
            "i2f" => self.un(UnOp::I2F, x),
            "u2f" => self.un(UnOp::U2F, x),
            "b2i" => x,
            "f2i" | "f2u" => {
                let i = n == "f2i";
                let two63 = 9223372036854775808.0;
                let (lo, hi) = (float(self, if i { -two63 } else { -1.0 }), float(self, if i { two63 } else { two63 * 2.0 }));
                let a = self.bin(if i { BinOp::FLe } else { BinOp::FLt }, lo, x);
                let b = self.bin(BinOp::FLt, x, hi);
                let c = self.bin(BinOp::And, a, b);
                let one = self.int(1);
                let c = self.bin(BinOp::Xor, c, one);
                self.panic_if(c, 4, pos);
                self.un(if i { UnOp::F2I } else { UnOp::F2U }, x)
            }
            "sign" => {
                let z = self.int(0);
                let c = self.bin(BinOp::SLt, x, z);
                self.panic_if(c, 4, pos);
                x
            }
            "abs" if e.ty == Ty::F64 => self.un(UnOp::FAbs, x),
            "abs" => {
                let out = self.reg(Kind::I);
                self.emit(I::Mov(out, x));
                let z = self.int(0);
                let c = self.bin(BinOp::SLt, x, z);
                self.when(c, false, |l| {
                    let m = l.int(i64::MIN);
                    let c = l.bin(BinOp::Eq, x, m);
                    l.panic_if(c, 1, pos);
                    let n = l.bin(BinOp::Sub, z, x);
                    l.emit(I::Mov(out, n));
                });
                out
            }
            "min" | "max" => {
                let y = v[1].0;
                let out = self.reg(kind(&e.ty));
                self.emit(I::Mov(out, x));
                let op = match e.ty {
                    Ty::F64 => BinOp::FLt,
                    Ty::U64 => BinOp::ULt,
                    _ => BinOp::SLt,
                };
                let c = if n == "min" { self.bin(op, y, x) } else { self.bin(op, x, y) };
                self.when(c, false, |l| l.emit(I::Mov(out, y)));
                out
            }
            "list_len" => self.load(Mem::Head, Kind::I, x, 8),
            "json_write" => {
                let (b, t) = (self.bits(x), self.tid(&args[0].ty));
                self.rt("json_write", vec![b, t])
            }
            "json_read" => {
                let Ty::Opt(t) = &e.ty else { unreachable!() };
                let t = self.tid(t);
                self.rt("json_read", vec![x, t])
            }
            "list_sum" if e.ty == Ty::F64 => {
                let r = self.reg(Kind::F);
                self.emit(I::Rt(Some(r), "list_sum_f", vec![x]));
                r
            }
            "list_sum" => {
                let (u, p) = (self.int((e.ty == Ty::U64) as i64), self.int(pos));
                self.rt("list_sum", vec![x, u, p])
            }
            "list_first" | "list_last" => {
                let Ty::List(elem) = &args[0].ty else { unreachable!() };
                let (t, m) = (self.tid(elem), self.int((n == "list_last") as i64));
                self.rt("list_end", vec![x, t, m])
            }
            "list_unique" => {
                let Ty::List(elem) = &args[0].ty else { unreachable!() };
                let t = self.tid(elem);
                self.rt("list_unique", vec![x, t])
            }
            "list_min" | "list_max" => {
                let Ty::List(elem) = &args[0].ty else { unreachable!() };
                let (t, m) = (self.tid(elem), self.int((n == "list_max") as i64));
                self.rt("list_top", vec![x, t, m])
            }
            _ => {
                if let Ty::Map(..) = &args[0].ty {
                    let t = self.tid(&args[0].ty);
                    let sym = ["map_get", "map_has", "map_keys", "map_values"].into_iter().find(|s| *s == n).unwrap();
                    let mut a: Vec<R> = v.iter().map(|x| x.0).collect();
                    a.push(t);
                    let r = self.rt(sym, a);
                    for (x, a) in v.into_iter().zip(args) {
                        self.drop_if(x, &a.ty);
                    }
                    return (r, e.ty.is_heap());
                }
                let Ty::List(elem) = &args[0].ty else { unreachable!() };
                let t = self.tid(elem);
                if n == "list_contains" || n == "list_index" {
                    let y = self.bits(v[1].0);
                    self.rt(if n == "list_index" { "list_index" } else { "list_contains" }, vec![x, y, t])
                } else {
                    self.rt("list_slice", vec![x, v[1].0, v[2].0, t])
                }
            }
        };
        for (x, a) in v.into_iter().zip(args) {
            self.drop_if(x, &a.ty);
        }
        (r, e.ty.is_heap())
    }
}
