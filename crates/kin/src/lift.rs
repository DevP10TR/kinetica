//! `f()?`: takes the value, or ends the function when there is none.
//!
//! The rest of an expression may already hold values at that point. So each `?`
//! becomes a statement of its own before the one that has it, and what stands
//! left of it is kept in hidden variables, which every way out frees.

use crate::ast::Op;
use crate::check::{Local, TE, TK, TS};
use crate::diag::Pos;
use crate::lower::{mutates, walk};
use crate::types::Ty;

pub struct Lift<'a> {
    pub locals: &'a mut Vec<Local>,
    /// What to do when there is no value.
    pub fail: &'a dyn Fn(Pos) -> TS,
    /// Hidden variables that end after the present statement.
    gone: Vec<usize>,
}

fn has(e: &TE) -> bool {
    let mut y = false;
    walk(e, &mut |x| y |= matches!(x.k, TK::Try(_)));
    y
}
/// Reading it later gives the same, unless something changes it.
fn simple(e: &TE) -> bool {
    match &e.k {
        TK::Int(_) | TK::Float(_) | TK::Bool(_) | TK::Str(_) | TK::None | TK::Local(_) => true,
        TK::Field(b, _) => simple(b),
        _ => false,
    }
}
fn take(e: &mut TE) -> TE {
    let (ty, pos) = (e.ty.clone(), e.pos);
    std::mem::replace(e, TE { k: TK::None, ty, pos })
}

impl<'a> Lift<'a> {
    pub fn new(locals: &'a mut Vec<Local>, fail: &'a dyn Fn(Pos) -> TS) -> Self {
        Lift { locals, fail, gone: vec![] }
    }
    /// A hidden variable. In a loop it may still have the value of the round before.
    fn hidden(&mut self, ty: &Ty, pos: Pos, out: &mut Vec<TS>) -> (usize, TE) {
        let id = self.locals.len();
        self.locals.push(Local { name: format!("<{id}>"), ty: ty.clone(), is_mut_param: false });
        if ty.is_heap() {
            self.gone.push(id);
            out.push(TS::Drop(vec![id]));
        }
        (id, TE { k: TK::Local(id), ty: ty.clone(), pos })
    }
    /// What is changed in place stays where it is; only its indexes are computed before.
    fn place(&mut self, e: &mut TE, out: &mut Vec<TS>) {
        match &mut e.k {
            TK::Index(b, i) => {
                self.place(b, out);
                self.lift(i, out);
            }
            TK::Field(b, _) => self.place(b, out),
            _ => self.lift(e, out),
        }
    }
    /// Operands from left to right.
    fn row(&mut self, mut v: Vec<&mut TE>, out: &mut Vec<TS>) {
        let Some(last) = v.iter().rposition(|e| has(e)) else { return };
        for i in 0..=last {
            self.lift(v[i], out);
            if i < last && !matches!(v[i].k, TK::MutArg(_)) && !(simple(v[i]) && v[i + 1..].iter().all(|e| !mutates(e))) {
                let (_, t) = self.hidden(&v[i].ty.clone(), v[i].pos, out);
                let x = std::mem::replace(v[i], t.clone());
                out.push(TS::Set(t, None, x));
            }
        }
    }
    fn lift(&mut self, e: &mut TE, out: &mut Vec<TS>) {
        if !has(e) {
            return;
        }
        let (ty, pos) = (e.ty.clone(), e.pos);
        let set = |t: &TE, v: TE| TS::Set(t.clone(), None, v);
        match &mut e.k {
            TK::Try(x) => {
                self.lift(x, out);
                let (id, t) = self.hidden(&ty, pos, out);
                out.push(TS::IfLet(id, take(x), vec![], vec![(self.fail)(pos)]));
                *e = t;
            }
            TK::Bin(op @ (Op::And | Op::Or | Op::Else), a, b) if has(b) => {
                self.lift(a, out);
                let mut late = vec![];
                self.lift(b, &mut late);
                let (_, r) = self.hidden(&ty, pos, out);
                late.push(set(&r, take(b)));
                match op {
                    Op::Else => {
                        let Ty::Opt(inner) = a.ty.clone() else { unreachable!("checked: an optional") };
                        let (id, x) = self.hidden(&inner, pos, out);
                        let x = if a.ty == ty { TE { k: TK::Some(Box::new(x)), ty, pos } } else { x };
                        out.push(TS::IfLet(id, take(a), vec![set(&r, x)], late));
                    }
                    _ => {
                        let and = *op == Op::And;
                        out.push(set(&r, take(a)));
                        out.push(if and { TS::If(r.clone(), late, vec![]) } else { TS::If(r.clone(), vec![], late) });
                    }
                }
                *e = r;
            }
            TK::Pick(c, a, b) if has(a) || has(b) => {
                self.lift(c, out);
                let (_, r) = self.hidden(&ty, pos, out);
                let mut both = [a, b].map(|x| {
                    let mut v = vec![];
                    self.lift(x, &mut v);
                    v.push(set(&r, take(x)));
                    v
                });
                out.push(TS::If(take(c), std::mem::take(&mut both[0]), std::mem::take(&mut both[1])));
                *e = r;
            }
            TK::MutArg(x) => self.place(x, out),
            TK::ListOp(_, v) => {
                let (first, rest) = v.split_first_mut().unwrap();
                self.place(first, out);
                self.row(rest.iter_mut().collect(), out);
            }
            TK::Each("sort", x, ..) => self.place(x, out),
            TK::Some(a) | TK::Neg(a) | TK::Not(a) | TK::Field(a, _) | TK::ToStr(a, ..) | TK::Pick(a, ..) | TK::Each(_, a, ..) => self.lift(a, out),
            TK::Fill(a, b) | TK::Bin(_, a, b) | TK::Index(a, b) => self.row(vec![a, b], out),
            TK::CallPtr(f, v) => self.row(std::iter::once(&mut **f).chain(v.iter_mut()).collect(), out),
            TK::List(v) | TK::Map(v) | TK::Struct(v) | TK::Variant(_, v, _) | TK::Parallel(_, v) | TK::Call(_, v) | TK::Rt(_, v) | TK::Inline(_, v) | TK::Concat(v) | TK::Closure(_, v) => self.row(v.iter_mut().collect(), out),
            TK::Int(_) | TK::Float(_) | TK::Bool(_) | TK::Str(_) | TK::None | TK::Local(_) | TK::FnRef(_) | TK::Captured(_) | TK::Const(..) => {}
        }
    }
    pub fn stmts(&mut self, b: Vec<TS>) -> Vec<TS> {
        let mut out = vec![];
        for s in b {
            let before = std::mem::take(&mut self.gone);
            let s = match s {
                TS::Set(mut t, op, mut v) => {
                    self.lift(&mut v, &mut out);
                    self.place(&mut t, &mut out);
                    TS::Set(t, op, v)
                }
                TS::If(mut c, a, b) => {
                    self.lift(&mut c, &mut out);
                    TS::If(c, self.stmts(a), self.stmts(b))
                }
                TS::IfLet(i, mut c, a, b) => {
                    self.lift(&mut c, &mut out);
                    TS::IfLet(i, c, self.stmts(a), self.stmts(b))
                }
                TS::While(mut c, b) if has(&c) => {
                    let mut body = vec![];
                    self.lift(&mut c, &mut body);
                    let all = TE { k: TK::Bool(true), ty: Ty::Bool, pos: c.pos };
                    body.push(TS::If(c, vec![], vec![TS::Break]));
                    body.extend(self.stmts(b));
                    TS::While(all, body)
                }
                TS::While(c, b) => TS::While(c, self.stmts(b)),
                TS::ForRange(i, mut a, mut z, inc, b) => {
                    self.row(vec![&mut a, &mut z], &mut out);
                    TS::ForRange(i, a, z, inc, self.stmts(b))
                }
                TS::ForList(i, mut x, b) => {
                    self.lift(&mut x, &mut out);
                    TS::ForList(i, x, self.stmts(b))
                }
                TS::ForMap(k, v, mut x, b) => {
                    self.lift(&mut x, &mut out);
                    TS::ForMap(k, v, x, self.stmts(b))
                }
                TS::Return(Some(mut e), p) => {
                    self.lift(&mut e, &mut out);
                    TS::Return(Some(e), p)
                }
                TS::Expr(mut e) => {
                    self.lift(&mut e, &mut out);
                    TS::Expr(e)
                }
                s => s,
            };
            out.push(s);
            let gone = std::mem::replace(&mut self.gone, before);
            if !gone.is_empty() {
                out.push(TS::Drop(gone));
            }
        }
        out
    }
}
