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
