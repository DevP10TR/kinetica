//! `kin parts tokens|tree|code|llvm FILE`: what each part of the compiler makes, as text.
//! The compiler written in Kinetica (folder `compiler`) must write exactly the same.

use crate::ast::*;
use crate::diag::{Diag, Pos};
use crate::kir::{BinOp, Fun, I, Kind, Mem, Program, UnOp};
use crate::lexer::{Part, Tok, lex};
use crate::parser::{parse_item, split};
use std::fmt::Write;

macro_rules! p { ($o:expr, $($a:tt)*) => { write!($o, $($a)*).unwrap() } }

fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t").replace('"', "\\\""))
}
fn at(p: Pos) -> String {
    format!("{}:{}", p.line, p.col)
}
fn digits(d: &Option<u8>) -> i32 {
    d.map_or(-1, |d| d as i32)
}
fn problem(d: &Diag) -> String {
    let mut o = format!("{} {} {} | {}", d.code, at(d.pos), d.msg, d.hint.as_deref().unwrap_or(""));
    for e in d.fix.iter().flat_map(|f| &f.1) {
        p!(o, " fix {}-{} {}", at(e.start), at(e.end), q(&e.text));
    }
    o
}

pub fn tokens(src: &str) -> String {
    let mut o = String::new();
    for c in split(src) {
        let t = match lex(&c.text, Pos { line: c.line, col: 1 }, false) {
            Ok(t) => t,
            Err(d) => {
                p!(o, "{}\n", problem(&d));
                continue;
            }
        };
        for t in t {
            p!(o, "{}-{} ", at(t.pos), at(t.end));
            match &t.tok {
                Tok::Ident(s) => p!(o, "word {s}"),
                Tok::Kw(s) => p!(o, "key {s}"),
                Tok::Int(n) => p!(o, "int {n}"),
                Tok::Float(x) => p!(o, "num {}", x.to_bits()),
                Tok::Str(v) => {
                    o += "text";
                    for x in v {
                        match x {
                            Part::Lit(s) => p!(o, " {}", q(s)),
                            Part::Code(s, a, d) => p!(o, " (code {} {} {})", q(s), at(*a), digits(d)),
                        }
                    }
                }
                Tok::Op(s) => p!(o, "sign {s}"),
                Tok::Newline => o += "line",
                Tok::Indent => o += "in",
                Tok::Dedent => o += "out",
                Tok::Eof => o += "stop",
            }
            o += "\n";
        }
    }
    o
}

pub fn tree(src: &str) -> String {
    let mut o = String::new();
    for c in split(src) {
        match parse_item(&c) {
            Ok(i) => item(&i, &mut o),
            Err(d) => o += &problem(&d),
        }
        o += "\n";
    }
    o
}

fn item(i: &Item, o: &mut String) {
    match i {
        Item::Fn(f) => {
            func(f, o, 1);
        }
        Item::Struct(s) => {
            p!(o, "thing {}@{}", s.name, at(s.pos));
            for ((n, a, t), d) in s.fields.iter().zip(&s.defaults) {
                param(n, *a, false, t, d, o);
            }
        }
        Item::Enum(e) => {
            p!(o, "kind {}@{}", e.name, at(e.pos));
            for (n, a, f) in &e.variants {
                p!(o, "\n  {n}@{}", at(*a));
                for (n, a, t) in f {
                    name(n, *a, Some(t), o);
                }
            }
        }
        Item::Const(n, a, e) => {
            p!(o, "const {n}@{}", at(*a));
            expr(e, o);
        }
        Item::Import(n, a) => p!(o, "use {n}@{}", at(*a)),
    }
}

fn func(f: &Func, o: &mut String, deep: usize) {
    p!(o, "function {}@{}", q(&f.name), at(f.pos));
    for x in &f.params {
        param(&x.name, x.pos, x.is_mut, &x.ty, &x.default, o);
    }
    if let Some(t) = &f.ret {
        *o += "\n  -> ";
        ty(t, o);
    }
    block(&f.body, o, deep);
}

fn param(n: &str, a: Pos, m: bool, t: &TX, d: &Option<Expr>, o: &mut String) {
    p!(o, "\n  {n}@{}{}: ", at(a), if m { " mut" } else { "" });
    ty(t, o);
    if let Some(e) = d {
        *o += " =";
        expr(e, o);
    }
}

fn name(n: &str, a: Pos, t: Option<&TX>, o: &mut String) {
    p!(o, " {n}@{}", at(a));
    if let Some(t) = t {
        *o += ": ";
        ty(t, o);
    }
}

fn ty(t: &TX, o: &mut String) {
    let list = |v: &[TX], o: &mut String| {
        for t in v {
            ty(t, o);
            *o += ",";
        }
        *o += ")";
    };
    match t {
        TX::Name(n, a, b) => p!(o, "{n}@{}-{}", at(*a), at(*b)),
        TX::List(t) => {
            *o += "[";
            ty(t, o);
            *o += "]";
        }
        TX::Map(k, v) => {
            *o += "{";
            ty(k, o);
            *o += ": ";
            ty(v, o);
            *o += "}";
        }
        TX::Opt(t) => {
            ty(t, o);
            *o += "?";
        }
        TX::Fn(a, r) => {
            *o += "to(";
            list(a, o);
            if let Some(r) = r {
                *o += " -> ";
                ty(r, o);
            }
        }
        TX::Task(t) => {
            *o += "bg(";
            t.iter().for_each(|t| ty(t, o));
            *o += ")";
        }
        TX::Tuple(v) => {
            *o += "(";
            list(v, o);
        }
    }
}

fn args(v: &[Arg], o: &mut String) {
    for a in v {
        if let Some((n, p)) = &a.name {
            p!(o, " {n}@{}:", at(*p));
        }
        if a.is_mut {
            *o += " mut";
        }
        expr(&a.e, o);
    }
}

fn expr(e: &Expr, o: &mut String) {
    let two = |a: &Expr, b: &Expr, o: &mut String| {
        expr(a, o);
        expr(b, o);
    };
    *o += " (";
    match &e.k {
        EK::Int(n) => p!(o, "int {n}"),
        EK::Float(x) => p!(o, "num {}", x.to_bits()),
        EK::Bool(b) => p!(o, "flag {b}"),
        EK::None => *o += "none",
        EK::Str(v) => {
            *o += "text";
            for x in v {
                match x {
                    SPart::Lit(s) => p!(o, " {}", q(s)),
                    SPart::Expr(e, d) => {
                        expr(e, o);
                        p!(o, " {}", digits(d));
                    }
                }
            }
        }
        EK::Var(n) => p!(o, "name {n}"),
        EK::List(v) | EK::Tuple(v) => {
            *o += if matches!(e.k, EK::List(_)) { "list" } else { "tuple" };
            v.iter().for_each(|x| expr(x, o));
        }
        EK::Fill(a, b) => {
            *o += "fill";
            two(a, b, o);
        }
        EK::Map(v) => {
            *o += "map";
            v.iter().for_each(|x| two(&x.0, &x.1, o));
        }
        EK::Neg(a) => {
            *o += "neg";
            expr(a, o);
        }
        EK::Not(a) => {
            *o += "not";
            expr(a, o);
        }
        EK::Bin(op, a, b) => {
            p!(o, "bin {}", op.text());
            two(a, b, o);
        }
        EK::Pick(a, b, c) => {
            *o += "pick";
            two(a, b, o);
            expr(c, o);
        }
        EK::Try(a) => {
            *o += "try";
            expr(a, o);
        }
        EK::Apply(f, a) => {
            *o += "apply";
            expr(f, o);
            args(a, o);
        }
        EK::Call(n, a) => {
            p!(o, "call {n}");
            args(a, o);
        }
        EK::Method(b, n, a, v) => {
            p!(o, "method {n}@{}", at(*a));
            expr(b, o);
            args(v, o);
        }
        EK::Index(a, b) => {
            *o += "index";
            two(a, b, o);
        }
        EK::Field(b, n, a) => {
            p!(o, "field {n}@{}", at(*a));
            expr(b, o);
        }
        EK::Lambda(v, b) => {
            *o += "lambda";
            v.iter().for_each(|(n, a, t)| name(n, *a, t.as_ref(), o));
            expr(b, o);
        }
    }
    p!(o, " @{}-{})", at(e.pos), at(e.end));
}

fn range(a: &Expr, b: &Expr, all: bool, o: &mut String) {
    expr(a, o);
    *o += if all { " ..=" } else { " .." };
    expr(b, o);
}

fn block(b: &[Stmt], o: &mut String, deep: usize) {
    let dent = "  ".repeat(deep);
    for s in b {
        p!(o, "\n{dent}{} ", at(s.pos));
        match &s.k {
            SK::Assign { target, ann, op, value } => {
                p!(o, "set {}=", op.map_or("", |o| o.text()));
                expr(target, o);
                if let Some(t) = ann {
                    *o += " : ";
                    ty(t, o);
                }
                expr(value, o);
            }
            SK::If(c, a, b) => {
                *o += "if";
                match c {
                    Cond::Expr(e) => expr(e, o),
                    Cond::Let(n, a, e) => {
                        name(n, *a, None, o);
                        expr(e, o);
                    }
                }
                block(a, o, deep + 1);
                p!(o, "\n{dent}else");
                block(b, o, deep + 1);
            }
            SK::While(c, b) => {
                *o += "while";
                expr(c, o);
                block(b, o, deep + 1);
            }
            SK::Match(e, v) => {
                *o += "match";
                expr(e, o);
                for a in v {
                    p!(o, "\n{dent}case {}", at(a.pos));
                    for x in &a.pats {
                        match x {
                            Pat::One(e) => expr(e, o),
                            Pat::Range(a, b, all) => range(a, b, *all, o),
                        }
                    }
                    block(&a.body, o, deep + 1);
                }
            }
            SK::For(n, a, second, it, b) => {
                *o += "each";
                name(n, *a, None, o);
                if let Some((n, a)) = second {
                    name(n, *a, None, o);
                }
                match it {
                    Iter::Range(a, b, all) => range(a, b, *all, o),
                    Iter::List(e) => expr(e, o),
                }
                block(b, o, deep + 1);
            }
            SK::Return(e) => {
                *o += "give";
                e.iter().for_each(|e| expr(e, o));
            }
            SK::Unpack(v, e) => {
                *o += "unpack";
                v.iter().for_each(|(n, a)| name(n, *a, None, o));
                expr(e, o);
            }
            SK::Expect(e) => {
                *o += "expect";
                expr(e, o);
            }
            SK::Fn(f) => func(f, o, deep + 1),
            SK::Break => *o += "break",
            SK::Continue => *o += "continue",
            SK::Expr(e) => {
                *o += "do";
                expr(e, o);
            }
        }
    }
}

/// The register code, one instruction on a line; `compiler/llvm.kin` reads it.
pub fn code(p: &Program) -> String {
    let mut o = String::new();
    for (n, sig, _) in kinrt::symbols() {
        p!(o, "symbol {n} {sig}\n");
    }
    p!(o, "entry {}\n", p.entry);
    o + &body(p)
}

/// The same without what the runtime has and where the program starts.
pub fn body(p: &Program) -> String {
    let mut o = String::new();
    for s in &p.lits {
        p!(o, "text {}\n", q(s));
    }
    let nums = |v: &[u32]| v.iter().map(|x| format!(" {x}")).collect::<String>();
    let ret = |r: &Option<u32>| r.map_or("-".into(), |r| r.to_string());
    let kind = |k: &Kind| if *k == Kind::F { 'f' } else { 'i' };
    for f in &p.funs {
        p!(o, "fun {} {} {}\n", f.ret.as_ref().map_or('-', kind), f.outside as u8, f.name);
        p!(o, "regs {}\n", f.regs.iter().map(kind).collect::<String>());
        p!(o, "params{}\n", nums(&f.params));
        p!(o, "slots{}\n", f.slots.iter().map(|s| format!(" {s}")).collect::<String>());
        for b in &f.blocks {
            o += "block\n";
            for i in b {
                match i {
                    I::Int(d, v) => p!(o, "int {d} {v}"),
                    I::Float(d, v) => p!(o, "float {d} {}", v.to_bits()),
                    I::Lit(d, l) => p!(o, "lit {d} {l}"),
                    I::Mov(d, s) => p!(o, "mov {d} {s}"),
                    I::Bin(op, d, a, b) => p!(o, "bin {op:?} {d} {a} {b}"),
                    I::Over(op, s, d, a, b, c) => p!(o, "over {op:?} {} {d} {a} {b} {c}", *s as u8),
                    I::Un(op, d, a) => p!(o, "un {op:?} {d} {a}"),
                    I::Load(m, d, b, off) => p!(o, "load {m:?} {d} {b} {off}"),
                    I::Store(m, b, off, s) => p!(o, "store {m:?} {b} {off} {s}"),
                    I::Elem(d, b, x, n) => p!(o, "elem {d} {b} {x} {n}"),
                    I::Slot(d, s) => p!(o, "slot {d} {s}"),
                    I::Addr(d, n) => p!(o, "addr {d} {n}"),
                    I::Call(d, n, a) => p!(o, "call {}{} : {n}", ret(d), nums(a)),
                    I::Rt(d, n, a) => p!(o, "rt {}{} : {n}", ret(d), nums(a)),
                    I::CallPtr(d, q, a) => p!(o, "callptr {} {q}{}", ret(d), nums(a)),
                    I::Jmp(b) => p!(o, "jmp {b}"),
                    I::Br(c, a, b, cold) => p!(o, "br {c} {a} {b} {}", *cold as u8),
                    I::Ret(r) => p!(o, "ret {}", ret(r)),
                    I::Unreachable => o += "unreachable",
                }
                o += "\n";
            }
        }
    }
    o
}

macro_rules! by_name {
    ($n:expr, $t:ident: $($x:ident)*) => { match $n { $(stringify!($x) => $t::$x,)* _ => return None } };
}
fn bin_op(n: &str) -> Option<BinOp> {
    Some(by_name!(n, BinOp: Add Sub Mul SDiv UDiv SRem URem And Or Xor Shl AShr LShr Eq Ne SLt SLe ULt ULe FAdd FSub FMul FDiv FEq FNe FLt FLe))
}
fn un_op(n: &str) -> Option<UnOp> {
    Some(by_name!(n, UnOp: Sqrt Floor FAbs FNeg I2F U2F F2I F2U FBits BitsF))
}
fn mem(n: &str) -> Option<Mem> {
    Some(by_name!(n, Mem: Head Elem Byte Field Var))
}
fn unquote(s: &str) -> Option<String> {
    let mut o = String::with_capacity(s.len());
    let mut it = s.strip_prefix('"')?.strip_suffix('"')?.chars();
    while let Some(c) = it.next() {
        o.push(match c {
            '\\' => match it.next()? {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                c => c,
            },
            c => c,
        });
    }
    Some(o)
}

/// Reads what `body` and the compiler in Kinetica write.
pub fn read(s: &str) -> Option<Program> {
    let names: std::collections::HashMap<&str, &'static str> = kinrt::symbols().into_iter().map(|s| (s.0, s.0)).collect();
    let mut p = Program::default();
    for l in s.lines() {
        let (w, rest) = l.split_once(' ').unwrap_or((l, ""));
        let kind = |c: char| if c == 'f' { Kind::F } else { Kind::I };
        match w {
            "text" => {
                p.lits.push(unquote(rest)?);
                continue;
            }
            "fun" => {
                let mut v = rest.splitn(3, ' ');
                let (ret, outside, name) = (v.next()?, v.next()?, v.next()?);
                let ret = (ret != "-").then(|| kind(ret.chars().next().unwrap()));
                p.funs.push(Fun { name: name.into(), params: vec![], ret, regs: vec![], slots: vec![], blocks: vec![], outside: outside == "1" });
                continue;
            }
            _ => {}
        }
        let f = p.funs.last_mut()?;
        // What comes after ` : ` is a name, which can have spaces.
        let (nums, name) = rest.split_once(" : ").unwrap_or((rest, ""));
        let mut v = nums.split_ascii_whitespace();
        macro_rules! n { () => { v.next()?.parse().ok()? }; }
        macro_rules! to { () => { match v.next()? { "-" => None, r => Some(r.parse().ok()?) } }; }
        macro_rules! all { () => { v.map(|x| x.parse().ok()).collect::<Option<Vec<_>>>()? }; }
        let i = match w {
            "regs" => {
                f.regs = rest.chars().map(kind).collect();
                continue;
            }
            "params" => {
                f.params = all!();
                continue;
            }
            "slots" => {
                f.slots = all!();
                continue;
            }
            "block" => {
                f.blocks.push(vec![]);
                continue;
            }
            "int" => I::Int(n!(), n!()),
            "float" => I::Float(n!(), f64::from_bits(n!())),
            "lit" => I::Lit(n!(), n!()),
            "mov" => I::Mov(n!(), n!()),
            "bin" => I::Bin(bin_op(v.next()?)?, n!(), n!(), n!()),
            "over" => I::Over(bin_op(v.next()?)?, v.next()? == "1", n!(), n!(), n!(), n!()),
            "un" => I::Un(un_op(v.next()?)?, n!(), n!()),
            "load" => I::Load(mem(v.next()?)?, n!(), n!(), n!()),
            "store" => I::Store(mem(v.next()?)?, n!(), n!(), n!()),
            "elem" => I::Elem(n!(), n!(), n!(), n!()),
            "slot" => I::Slot(n!(), n!()),
            "addr" => {
                let (d, n) = rest.split_once(' ')?;
                I::Addr(d.parse().ok()?, n.into())
            }
            "call" => I::Call(to!(), name.into(), all!()),
            "rt" => I::Rt(to!(), names.get(name)?, all!()),
            "callptr" => I::CallPtr(to!(), n!(), all!()),
            "jmp" => I::Jmp(n!()),
            "br" => I::Br(n!(), n!(), n!(), v.next()? == "1"),
            "ret" => I::Ret(to!()),
            "unreachable" => I::Unreachable,
            _ => return None,
        };
        f.blocks.last_mut()?.push(i);
    }
    Some(p)
}
