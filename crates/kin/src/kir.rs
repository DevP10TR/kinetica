//! A small register code between the checked program and the two code generators.
//! Registers may be assigned many times; both back ends turn them into SSA.

pub type R = u32;
pub type B = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    I,
    F,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    SDiv,
    UDiv,
    SRem,
    URem,
    And,
    Or,
    Xor,
    Shl,
    /// Shift right that keeps the sign, and one that fills with zeros.
    AShr,
    LShr,
    Eq,
    Ne,
    SLt,
    SLe,
    ULt,
    ULe,
    FAdd,
    FSub,
    FMul,
    FDiv,
    FEq,
    FNe,
    FLt,
    FLe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Sqrt,
    Floor,
    FAbs,
    FNeg,
    I2F,
    U2F,
    F2I,
    F2U,
    /// Same bits, other kind.
    FBits,
    BitsF,
}

/// What a memory access touches; accesses of different classes never overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mem {
    /// Reference counts and list headers.
    Head,
    /// List elements.
    Elem,
    /// Elements of a list of bool, one byte each.
    Byte,
    /// Struct fields and boxes.
    Field,
    /// Variables whose address is taken.
    Var,
}

#[derive(Clone, Debug)]
pub enum I {
    Int(R, i64),
    Float(R, f64),
    Lit(R, usize),
    Mov(R, R),
    Bin(BinOp, R, R, R),
    /// Overflow-checked add/sub/mul: signed?, result, operands, overflow flag.
    Over(BinOp, bool, R, R, R, R),
    Un(UnOp, R, R),
    Load(Mem, R, R, i32),
    Store(Mem, R, i32, R),
    /// Address of element `index` of the data at `base`, and the element size.
    Elem(R, R, R, i64),
    Slot(R, usize),
    /// Address of a function.
    Addr(R, String),
    Call(Option<R>, String, Vec<R>),
    Rt(Option<R>, &'static str, Vec<R>),
    /// Calls the function at an address.
    CallPtr(Option<R>, R, Vec<R>),
    Jmp(B),
    /// Condition, then, else, and whether `then` is the unlikely side.
    Br(R, B, B, bool),
    Ret(Option<R>),
    Unreachable,
}

#[derive(Clone, Debug)]
pub struct Fun {
    pub name: String,
    pub params: Vec<R>,
    pub ret: Option<Kind>,
    pub regs: Vec<Kind>,
    /// Stack slots, in words.
    pub slots: Vec<usize>,
    pub blocks: Vec<Vec<I>>,
    /// Called from the runtime, so it uses the C convention.
    pub outside: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub funs: Vec<Fun>,
    pub lits: Vec<String>,
    /// Names of constants that are built at run time.
    pub consts: Vec<String>,
    pub types: Vec<u8>,
    pub entry: String,
}

// ---- what the compiler writes ----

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
                's' => '\x01',
                'f' => '\x02',
                c => c,
            },
            c => c,
        });
    }
    Some(o)
}

/// Reads the code that the compiler in Kinetica writes: one instruction on a line.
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
