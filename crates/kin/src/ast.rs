use crate::diag::Pos;

#[derive(Clone, Debug)]
pub struct Expr {
    pub k: EK,
    pub pos: Pos,
    pub end: Pos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Else,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

impl Op {
    pub fn text(self) -> &'static str {
        use Op::*;
        match self {
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            Rem => "%",
            Eq => "==",
            Ne => "!=",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            And => "and",
            Or => "or",
            Else => "??",
            BitAnd => "&",
            BitOr => "|",
            BitXor => "^",
            Shl => "<<",
            Shr => ">>",
        }
    }
    pub fn is_bits(self) -> bool {
        matches!(self, Op::BitAnd | Op::BitOr | Op::BitXor | Op::Shl | Op::Shr)
    }
    pub fn is_cmp(self) -> bool {
        matches!(self, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge)
    }
}

#[derive(Clone, Debug)]
pub enum EK {
    Int(u64),
    Float(f64),
    Bool(bool),
    None,
    Str(Vec<SPart>),
    Var(String),
    List(Vec<Expr>),
    Fill(Box<Expr>, Box<Expr>),
    Map(Vec<(Expr, Expr)>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    /// `c ? a : b`
    Pick(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `f()?`: the value, or `none` ends the function
    Try(Box<Expr>),
    Call(String, Vec<Arg>),
    /// `fs[0](3)`: calls the function that a value is
    Apply(Box<Expr>, Vec<Arg>),
    Method(Box<Expr>, String, Pos, Vec<Arg>),
    Index(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, String, Pos),
    /// `fn(x) x.price`, written where a list method needs it.
    /// Elsewhere its parameters may need types.
    Lambda(Vec<(String, Pos, Option<TX>)>, Box<Expr>),
    /// `return a, b`
    Tuple(Vec<Expr>),
}

#[derive(Clone, Debug)]
pub enum SPart {
    Lit(String),
    Expr(Expr, Option<u8>),
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub name: Option<(String, Pos)>,
    pub is_mut: bool,
    pub e: Expr,
}

#[derive(Clone, Debug)]
pub enum TX {
    Name(String, Pos, Pos),
    List(Box<TX>),
    Map(Box<TX>, Box<TX>),
    Opt(Box<TX>),
    Fn(Vec<TX>, Option<Box<TX>>),
    /// `bg int`, or only `bg` when it gives nothing
    Task(Option<Box<TX>>),
    /// Several results; only after `->`.
    Tuple(Vec<TX>),
}

#[derive(Clone, Debug)]
pub enum Cond {
    Expr(Expr),
    Let(String, Pos, Expr),
}

#[derive(Clone, Debug)]
pub enum Iter {
    Range(Expr, Expr, bool),
    List(Expr),
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub k: SK,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub enum SK {
    Assign { target: Expr, ann: Option<TX>, op: Option<Op>, value: Expr },
    If(Cond, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    /// The second name is the value in `for key, value in map`.
    Match(Expr, Vec<Arm>),
    For(String, Pos, Option<(String, Pos)>, Iter, Vec<Stmt>),
    Return(Option<Expr>),
    /// `a, b = f()`
    Unpack(Vec<(String, Pos)>, Expr),
    /// `expect a == b` in a test
    Expect(Expr),
    /// A function inside of a function.
    Fn(Box<Func>),
    Break,
    Continue,
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub pos: Pos,
    pub is_mut: bool,
    pub ty: TX,
    pub default: Option<Expr>,
}

#[derive(Clone, Debug)]
pub struct Func {
    pub name: String,
    pub pos: Pos,
    pub params: Vec<Param>,
    pub ret: Option<TX>,
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub struct Struct {
    pub name: String,
    pub pos: Pos,
    pub fields: Vec<(String, Pos, TX)>,
    pub defaults: Vec<Option<Expr>>,
}

/// One case of `match`; no patterns means `else`.
#[derive(Clone, Debug)]
pub struct Arm {
    pub pos: Pos,
    pub pats: Vec<Pat>,
    pub body: Vec<Stmt>,
}
#[derive(Clone, Debug)]
pub enum Pat {
    One(Expr),
    Range(Expr, Expr, bool),
}

#[derive(Clone, Debug)]
pub struct Enum {
    pub name: String,
    pub pos: Pos,
    pub variants: Vec<(String, Pos, Vec<(String, Pos, TX)>)>,
}

#[derive(Clone, Debug)]
pub enum Item {
    Enum(Enum),
    Fn(Func),
    Struct(Struct),
    Const(String, Pos, Expr),
    Import(String, Pos),
}
