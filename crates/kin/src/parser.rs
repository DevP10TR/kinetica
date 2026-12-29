use crate::ast::*;
use crate::diag::{Diag, Pos};
use crate::lexer::{Part, Tok, Token, lex};

pub struct Parser {
    t: Vec<Token>,
    i: usize,
    depth: u32,
    /// Inside of a body on the line of its head, where `else` belongs to an outer `if`.
    inline: bool,
    /// Where such bodies begin.
    pub colons: Vec<Pos>,
}
type R<T> = Result<T, Diag>;

fn show(t: &Tok) -> String {
    match t {
        Tok::Ident(s) => format!("`{s}`"),
        Tok::Kw(s) | Tok::Op(s) => format!("`{s}`"),
        Tok::Int(n) => format!("`{n}`"),
        Tok::Float(n) => format!("`{}`", format!("{n:?}").trim_end_matches(".0")),
        Tok::Str(_) => "a string".into(),
        Tok::Newline => "end of line".into(),
        Tok::Indent => "extra indentation".into(),
        Tok::Dedent => "end of block".into(),
        Tok::Eof => "end of input".into(),
    }
}

/// One top-level piece of a file: its text and the line where it starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub text: String,
    pub line: u32,
}

/// Cuts a file into top-level items, so that each can be parsed and checked alone.
pub fn split(src: &str) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = vec![];
    for (n, line) in src.split_inclusive('\n').enumerate() {
        let first = line.chars().next().unwrap_or('\n');
        let starts = first.is_alphabetic() || first == '_' || first == '@';
        if starts || out.is_empty() {
            if out.is_empty() && !starts && (first == '#' || line.trim().is_empty()) {
                continue;
            }
            out.push(Chunk { text: String::new(), line: n as u32 + 1 });
        }
        out.last_mut().unwrap().text += line;
    }
    out
}

pub fn parse_item(c: &Chunk) -> R<Item> {
    let mut p = Parser { t: lex(&c.text, Pos { line: c.line, col: 1 }, false)?, i: 0, depth: 0, inline: false, colons: vec![] };
    crate::old::check(&p.t)?;
    let it = p.item()?;
    if *p.peek() != Tok::Eof {
        return Err(p.unexpected("a new item"));
    }
    Ok(it)
}

/// Where the bodies on the line of their head begin.
pub fn inline_bodies(c: &Chunk) -> R<Vec<Pos>> {
    let mut p = Parser { t: lex(&c.text, Pos { line: c.line, col: 1 }, false)?, i: 0, depth: 0, inline: false, colons: vec![] };
    p.item()?;
    if *p.peek() != Tok::Eof {
        return Err(p.unexpected("a new item"));
    }
    Ok(p.colons)
}

pub fn parse_type(src: &str) -> TX {
    let mut p = Parser { t: lex(src, Pos { line: 1, col: 1 }, true).unwrap(), i: 0, depth: 0, inline: false, colons: vec![] };
    p.ty().unwrap()
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.t[self.i].tok
    }
    fn peek2(&self) -> &Tok {
        &self.t[(self.i + 1).min(self.t.len() - 1)].tok
    }
    fn pos(&self) -> Pos {
        self.t[self.i].pos
    }
    fn end(&self) -> Pos {
        self.t[self.i].end
    }
    fn prev_end(&self) -> Pos {
        self.t[self.i.max(1) - 1].end
    }
    fn next(&mut self) -> Tok {
        let t = self.t[self.i].tok.clone();
        if self.i + 1 < self.t.len() {
            self.i += 1;
        }
        t
    }
    fn is_op(&self, o: &str) -> bool {
        matches!(self.peek(), Tok::Op(x) if *x == o)
    }
    fn is_kw(&self, o: &str) -> bool {
        matches!(self.peek(), Tok::Kw(x) if *x == o)
    }
    fn op(&mut self, o: &str) -> bool {
        let y = self.is_op(o);
        if y {
            self.next();
        }
        y
    }
    fn kw(&mut self, o: &str) -> bool {
        let y = self.is_kw(o);
        if y {
            self.next();
        }
        y
    }
    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s == w)
    }
    /// `w` begins a statement here, and is not a variable: `say x`, but not `say = x`.
    fn starts(&self, w: &str) -> bool {
        self.is_word(w) && !matches!(self.peek2(), Tok::Op("=" | "." | "," | ":" | "+=" | "-=" | "*=" | "/=" | "%=" | "==" | "??"))
    }
    fn unexpected(&self, want: &str) -> Diag {
        Diag::new("E110", self.pos(), format!("expected {want}, got {}", show(self.peek())))
    }
    fn want(&mut self, o: &str) -> R<()> {
        if self.op(o) { Ok(()) } else { Err(self.unexpected(&format!("`{o}`"))) }
    }
    fn ident(&mut self, what: &str) -> R<(String, Pos)> {
        let p = self.pos();
        match self.peek().clone() {
            Tok::Ident(s) => {
                self.next();
                Ok((s, p))
            }
            Tok::Kw(k) => Err(Diag::new("E111", p, format!("`{k}` is a keyword, not {what}")).replace(p, self.end(), format!("{k}_"))),
            _ => Err(self.unexpected(what)),
        }
    }
    fn newline(&mut self) -> R<()> {
        if *self.peek() == Tok::Eof {
            return Ok(());
        }
        if *self.peek() == Tok::Newline {
            self.next();
            return Ok(());
        }
        if self.is_op("=") {
            return Err(self.unexpected("end of line").hint("use `==` to compare"));
        }
        Err(self.unexpected("end of line"))
    }
    fn block(&mut self) -> R<Vec<Stmt>> {
        if self.is_op(":") {
            if *self.peek2() == Tok::Newline {
                return Err(Diag::new("E112", self.pos(), "`:` is for a block on the same line").replace(self.pos(), self.end(), ""));
            }
            // `if x < 0: give 0`
            self.colons.push(self.pos());
            self.next();
            let was = std::mem::replace(&mut self.inline, true);
            let s = self.stmt();
            self.inline = was;
            return Ok(vec![s?]);
        }
        if self.is_op("{") {
            return Err(self.unexpected("a new line").hint("blocks use indentation"));
        }
        self.newline()?;
        if *self.peek() != Tok::Indent {
            return Err(Diag::new("E113", self.pos(), "expected an indented block"));
        }
        self.next();
        let was = std::mem::replace(&mut self.inline, false);
        let mut v = vec![];
        while !matches!(self.peek(), Tok::Dedent | Tok::Eof) {
            v.push(self.stmt()?);
        }
        self.inline = was;
        self.next();
        Ok(v)
    }

    fn item(&mut self) -> R<Item> {
        let (p, e) = (self.pos(), self.end());
        if self.is_word("start") && !matches!(self.peek2(), Tok::Op("=")) {
            self.next();
            if self.is_op("(") {
                return Err(self.unexpected("a new line").hint("the program is `start` and an indented block below it"));
            }
            return Ok(Item::Fn(Func { name: "main".into(), pos: p, params: vec![], ret: None, body: self.block()? }));
        }
        if self.is_word("to") {
            self.next();
            let bare = !matches!(self.peek2(), Tok::Op("(")) || matches!(self.t.get(self.i + 2).map(|t| &t.tok), Some(Tok::Op(")")));
            if self.is_word("main") || self.is_word("start") && bare {
                return Err(Diag::new("E125", p, "the program begins with `start`").hint("`start` alone, without `to` and `()`"));
            }
            return Ok(Item::Fn(self.func()?));
        }
        if self.is_word("thing") {
            self.next();
            let (name, pos) = self.ident("a name for the thing")?;
            // `thing Point(x: int, y: int = 0)`
            if self.op("(") {
                let (mut fields, mut defaults) = (vec![], vec![]);
                while !self.is_op(")") {
                    let (f, fp) = self.ident("a field name")?;
                    self.want(":")?;
                    fields.push((f, fp, self.ty()?));
                    defaults.push(if self.op("=") { Some(self.expr()?) } else { None });
                    if !self.op(",") {
                        break;
                    }
                }
                self.want(")")?;
                self.newline()?;
                return Ok(Item::Struct(Struct { name, pos, fields, defaults }));
            }
            if self.is_op(":") {
                return Err(Diag::new("E112", self.pos(), "blocks have no `:`").replace(self.pos(), self.end(), ""));
            }
            self.newline()?;
            if *self.peek() != Tok::Indent {
                return Err(Diag::new("E113", self.pos(), "a thing needs indented fields").hint("name: type"));
            }
            self.next();
            let (mut fields, mut defaults) = (vec![], vec![]);
            while !matches!(self.peek(), Tok::Dedent | Tok::Eof) {
                let (f, fp) = self.ident("a field name")?;
                self.want(":")?;
                let ty = self.ty()?;
                defaults.push(if self.op("=") { Some(self.expr()?) } else { None });
                self.op(",");
                self.newline()?;
                fields.push((f, fp, ty));
            }
            self.next();
            return Ok(Item::Struct(Struct { name, pos, fields, defaults }));
        }
        if matches!((self.peek(), self.peek2()), (Tok::Ident(s), Tok::Ident(_)) if s == "kind") {
            self.next();
            let (name, pos) = self.ident("a name for the kind")?;
            // `kind Shape(Dot, Circle(r: num))`
            if self.op("(") {
                let mut variants = vec![];
                while !self.is_op(")") {
                    variants.push(self.case()?);
                    if !self.op(",") {
                        break;
                    }
                }
                self.want(")")?;
                self.newline()?;
                return Ok(Item::Enum(Enum { name, pos, variants }));
            }
            if self.is_op(":") {
                return Err(Diag::new("E112", self.pos(), "blocks have no `:`").replace(self.pos(), self.end(), ""));
            }
            self.newline()?;
            if *self.peek() != Tok::Indent {
                return Err(Diag::new("E113", self.pos(), "a kind needs indented cases").hint("New  or  Sent(day: text)"));
            }
            self.next();
            let mut variants = vec![];
            while !matches!(self.peek(), Tok::Dedent | Tok::Eof) {
                variants.push(self.case()?);
                self.op(",");
                self.newline()?;
            }
            self.next();
            return Ok(Item::Enum(Enum { name, pos, variants }));
        }
        if self.kw("const") {
            let (name, pos) = self.ident("a constant name")?;
            self.want("=")?;
            let e = self.expr()?;
            self.newline()?;
            return Ok(Item::Const(name, pos, e));
        }
        if let (Tok::Ident(s), Tok::Str(parts)) = (self.peek().clone(), self.peek2().clone())
            && s == "test"
        {
            self.next();
            let pos = self.pos();
            self.next();
            let [Part::Lit(name)] = &parts[..] else { return Err(Diag::new("E110", pos, "a test has a plain name").hint("test \"adds two numbers\"")) };
            return Ok(Item::Fn(Func { name: format!("test {name}"), pos, params: vec![], ret: None, body: self.block()? }));
        }
        if matches!(self.peek(), Tok::Ident(s) if s == "use") {
            self.next();
            if let Tok::Str(_) = self.peek() {
                return Err(self.unexpected("a name").hint("`use shapes` reads shapes.kin"));
            }
            let mut path = String::new();
            while self.op("..") {
                self.want("/")?;
                path += "../";
            }
            let (mut name, mut pos) = self.ident("a file name without `.kin`")?;
            while self.op("/") {
                path += &format!("{name}/");
                (name, pos) = self.ident("a file name without `.kin`")?;
            }
            if self.is_op(".") {
                return Err(self.unexpected("end of line").hint("a folder is written with `/`: `use lib/shapes`"));
            }
            let name = path + &name;
            self.newline()?;
            return Ok(Item::Import(name, pos));
        }
        if let Tok::Ident(s) = self.peek() {
            if ["def", "func", "function", "fun", "define"].contains(&s.as_str()) {
                return Err(Diag::new("E114", p, format!("functions start with `to`, not `{s}`")).replace(p, e, "to"));
            }
            if ["from", "include", "require"].contains(&s.as_str()) {
                return Err(Diag::new("E115", p, "other files are read with `use name`").hint("built-in functions need no import"));
            }
            if s == "class" {
                return Err(Diag::new("E114", p, "use `thing` for data and `to` for behavior").replace(p, e, "thing"));
            }
        }
        Err(Diag::new("E114", p, format!("expected `to`, `thing`, `kind`, `const` or `use`, got {}", show(self.peek()))).hint("put statements inside `start`"))
    }

    /// `Circle(r: num)`
    #[allow(clippy::type_complexity)]
    fn case(&mut self) -> R<(String, Pos, Vec<(String, Pos, TX)>)> {
        let (v, vp) = self.ident("the name of a case")?;
        let mut fields = vec![];
        if self.op("(") {
            while !self.is_op(")") {
                let (f, fp) = self.ident("a field name")?;
                if !self.is_op(":") {
                    return Err(Diag::new("E116", fp, format!("field `{f}` needs a type")).hint(format!("{v}({f}: int)")));
                }
                self.want(":")?;
                fields.push((f, fp, self.ty()?));
                if !self.op(",") {
                    break;
                }
            }
            self.want(")")?;
        }
        Ok((v, vp, fields))
    }

    fn func(&mut self) -> R<Func> {
        let (name, pos) = self.ident("a function name")?;
        self.want("(")?;
        let mut params = vec![];
        while !self.is_op(")") {
            let is_mut = self.kw("mut");
            let (name, pos) = self.ident("a parameter name")?;
            if !self.is_op(":") {
                return Err(Diag::new("E116", pos, format!("parameter `{name}` needs a type")).hint(format!("{name}: int")));
            }
            self.want(":")?;
            let ty = self.ty()?;
            let default = if self.op("=") { Some(self.expr()?) } else { None };
            if default.is_none() && params.last().is_some_and(|p: &Param| p.default.is_some()) {
                return Err(Diag::new("E110", pos, format!("`{name}` needs a default value too, or a place before those that have one")));
            }
            params.push(Param { name, pos, is_mut, ty, default });
            if !self.op(",") {
                break;
            }
        }
        self.want(")")?;
        let ret = if !self.op("->") {
            None
        } else if self.op("(") {
            let mut v = vec![self.ty()?];
            while self.op(",") {
                v.push(self.ty()?);
            }
            self.want(")")?;
            Some(if v.len() == 1 { v.pop().unwrap() } else { TX::Tuple(v) })
        } else {
            Some(self.ty()?)
        };
        if self.is_word("from") {
            let body = self.from_dll(&name, &params, &ret)?;
            return Ok(Func { name, pos, params, ret, body });
        }
        let body = self.block()?;
        Ok(Func { name, pos, params, ret, body })
    }

    /// `from "user32.dll"` or `from "user32.dll MessageBoxW"` in the place of a body.
    fn from_dll(&mut self, name: &str, params: &[Param], ret: &Option<TX>) -> R<Vec<Stmt>> {
        let (pos, end) = (self.pos(), self.end());
        self.next();
        let at = self.pos();
        let wrong = || Diag::new("E110", at, "`from` needs the name of a .dll file").hint("to beep(tone:int,ms:int)->flag from \"kernel32.dll Beep\"");
        let Tok::Str(parts) = self.peek().clone() else { return Err(wrong()) };
        let [Part::Lit(s)] = &parts[..] else { return Err(wrong()) };
        let (file, own) = s.trim().split_once(' ').map_or((s.trim(), name), |(a, b)| (a, b.trim()));
        if file.is_empty() {
            return Err(wrong());
        }
        self.next();
        self.newline()?;
        let mk = |k| Expr { k, pos, end };
        let arg = |e| Arg { name: None, is_mut: false, e };
        let dll = |n: &str, v: Vec<Expr>| mk(EK::Method(Box::new(mk(EK::Var("dll".into()))), n.into(), pos, v.into_iter().map(arg).collect()));
        let text = |s: &str| mk(EK::Str(vec![SPart::Lit(s.into())]));
        let plain = |t: &TX| if let TX::Name(n, ..) = t { n.clone() } else { String::new() };
        let mut v = vec![];
        for p in params {
            let x = mk(EK::Var(p.name.clone()));
            v.push(match plain(&p.ty).as_str() {
                _ if p.is_mut => return Err(Diag::new("E110", p.pos, "a function of a .dll cannot change a variable").hint("give it memory: `kin learn dll`")),
                "int" => x,
                "uint" => dll("whole", vec![x]),
                "flag" => mk(EK::Call("int".into(), vec![arg(x)])),
                "num" => dll("whole", vec![mk(EK::Call("num_bits".into(), vec![arg(x)]))]),
                "text" => dll(if own.ends_with('W') { "wide" } else { "plain" }, vec![x]),
                _ => return Err(Diag::new("E110", p.pos, "a function of a .dll takes int, uint, num, flag and text").hint("other things go through memory: `kin learn dll`")),
            });
        }
        let call = match ret.as_ref().map(plain).as_deref() {
            None => "call".to_string(),
            Some(n @ ("int" | "uint" | "num" | "flag" | "text")) => format!("call_{n}"),
            _ => return Err(Diag::new("E110", at, "a function of a .dll gives int, uint, num, flag, text or nothing")),
        };
        let e = dll(&call, vec![text(file), text(own), mk(EK::List(v))]);
        Ok(vec![Stmt { k: if ret.is_some() { SK::Return(Some(e)) } else { SK::Expr(e) }, pos }])
    }

    fn ty(&mut self) -> R<TX> {
        let mut t = if self.is_word("to") {
            self.next();
            self.want("(")?;
            let mut v = vec![];
            while !self.is_op(")") {
                v.push(self.ty()?);
                if !self.op(",") {
                    break;
                }
            }
            self.want(")")?;
            let r = if self.op("->") { Some(Box::new(self.ty()?)) } else { None };
            TX::Fn(v, r)
        } else if self.is_word("bg") {
            self.next();
            let more = matches!(self.peek(), Tok::Ident(_) | Tok::Op("[" | "{"));
            TX::Task(if more { Some(Box::new(self.ty()?)) } else { None })
        } else if self.op("[") {
            let t = self.ty()?;
            self.want("]")?;
            TX::List(Box::new(t))
        } else if self.op("{") {
            let k = self.ty()?;
            self.want(":")?;
            let v = self.ty()?;
            self.want("}")?;
            TX::Map(Box::new(k), Box::new(v))
        } else {
            let mut e = self.end();
            let (mut n, mut p) = self.ident("a type")?;
            // `shapes.Point` is the same as `Point`.
            if self.op(".") {
                e = self.end();
                (n, p) = self.ident("a type")?;
            }
            TX::Name(n, p, e)
        };
        loop {
            if self.op("?") {
                t = TX::Opt(Box::new(t));
            } else if self.op("??") {
                t = TX::Opt(Box::new(TX::Opt(Box::new(t))));
            } else {
                break;
            }
        }
        Ok(t)
    }

    fn cond(&mut self) -> R<Cond> {
        if self.kw("let") {
            let (n, p) = self.ident("a name")?;
            self.want("=")?;
            return Ok(Cond::Let(n, p, self.expr()?));
        }
        let e = self.expr()?;
        if self.is_op("=") {
            return Err(Diag::new("E117", self.pos(), "`=` does not compare").replace(self.pos(), self.end(), "=="));
        }
        Ok(Cond::Expr(e))
    }

    fn if_rest(&mut self) -> R<SK> {
        let c = self.cond()?;
        let then = self.block()?;
        let (p, e) = (self.pos(), self.end());
        if matches!(self.peek(), Tok::Ident(s) if s == "elif") {
            return Err(Diag::new("E118", p, "`elif` is written `else if`").replace(p, e, "else if"));
        }
        let els = if !self.inline && self.kw("else") {
            if self.kw("if") { vec![Stmt { k: self.if_rest()?, pos: p }] } else { self.block()? }
        } else {
            vec![]
        };
        Ok(SK::If(c, then, els))
    }

    fn stmt(&mut self) -> R<Stmt> {
        let (pos, end) = (self.pos(), self.end());
        let mk = |k| Ok(Stmt { k, pos });
        if *self.peek() == Tok::Indent {
            return Err(Diag::new("E102", pos, "unexpected indentation"));
        }
        if self.is_kw("let") {
            let next = self.t[self.i + 1].pos;
            return Err(Diag::new("E119", pos, "variables need no `let`").replace(pos, next, ""));
        }
        if let (Tok::Ident(s), Tok::Ident(_)) = (self.peek(), self.peek2())
            && ["var", "auto", "val"].contains(&s.as_str())
        {
            let next = self.t[self.i + 1].pos;
            return Err(Diag::new("E119", pos, format!("variables need no `{s}`")).replace(pos, next, ""));
        }
        if self.is_word("to") && matches!((self.peek2(), self.t.get(self.i + 2).map(|t| &t.tok)), (Tok::Ident(_), Some(Tok::Op("(")))) {
            self.next();
            let f = self.func()?;
            return mk(SK::Fn(Box::new(f)));
        }
        if self.kw("if") {
            let k = self.if_rest()?;
            return mk(k);
        }
        if self.kw("while") {
            return match self.cond()? {
                Cond::Expr(c) => {
                    let b = self.block()?;
                    mk(SK::While(c, b))
                }
                // `while let` is `while true` around `if let ... else break`.
                Cond::Let(n, p, e) => {
                    let b = self.block()?;
                    let t = Expr { k: EK::Bool(true), pos, end };
                    let inner = Stmt { k: SK::If(Cond::Let(n, p, e), b, vec![Stmt { k: SK::Break, pos }]), pos };
                    mk(SK::While(t, vec![inner]))
                }
            };
        }
        // `repeat 3` counts with a variable that has no name.
        if self.starts("repeat") {
            self.next();
            let n = self.expr()?;
            let zero = Expr { k: EK::Int(0), pos, end };
            let b = self.block()?;
            return mk(SK::For("<repeat>".into(), pos, None, Iter::Range(zero, n, false), b));
        }
        if self.starts("each") {
            self.next();
            let (n, np) = self.ident("a loop variable")?;
            let second = if self.op(",") { Some(self.ident("a loop variable")?) } else { None };
            if !self.kw("in") {
                return Err(self.unexpected("`in`"));
            }
            let a = self.expr()?;
            let it = if self.op("..") {
                Iter::Range(a, self.expr()?, false)
            } else if self.op("..=") {
                Iter::Range(a, self.expr()?, true)
            } else {
                Iter::List(a)
            };
            let b = self.block()?;
            return mk(SK::For(n, np, second, it, b));
        }
        // `match x`, but not `match = 3` or `match(x)`.
        let starts = matches!(self.peek2(), Tok::Ident(_) | Tok::Int(_) | Tok::Str(_) | Tok::Kw("true" | "false" | "none"));
        if matches!(self.peek(), Tok::Ident(s) if s == "match") && starts {
            self.next();
            let e = self.expr()?;
            if self.is_op(":") {
                return Err(Diag::new("E112", self.pos(), "blocks have no `:`").replace(self.pos(), self.end(), ""));
            }
            self.newline()?;
            if *self.peek() != Tok::Indent {
                return Err(Diag::new("E113", self.pos(), "`match` needs indented cases"));
            }
            self.next();
            let mut arms: Vec<Arm> = vec![];
            while !matches!(self.peek(), Tok::Dedent | Tok::Eof) {
                let (pos, end) = (self.pos(), self.end());
                if matches!(self.peek(), Tok::Ident(s) if s == "case") && !matches!(self.peek2(), Tok::Newline | Tok::Op(_)) {
                    let next = self.t[self.i + 1].pos;
                    return Err(Diag::new("E110", pos, "cases need no `case`").replace(pos, next, ""));
                }
                if matches!(self.peek(), Tok::Ident(s) if s == "_") {
                    return Err(Diag::new("E110", pos, "`_` is written `else`").replace(pos, end, "else"));
                }
                if arms.last().is_some_and(|a| a.pats.is_empty()) {
                    return Err(Diag::new("E110", pos, "`else` is the last case"));
                }
                let mut pats = vec![];
                if !self.kw("else") {
                    loop {
                        let a = self.expr()?;
                        pats.push(if self.op("..") {
                            Pat::Range(a, self.expr()?, false)
                        } else if self.op("..=") {
                            Pat::Range(a, self.expr()?, true)
                        } else {
                            Pat::One(a)
                        });
                        if !self.op(",") {
                            break;
                        }
                    }
                }
                if self.is_op("=>") || self.is_op("->") {
                    return Err(self.unexpected("a new line").hint("the code of a case goes below it, indented"));
                }
                arms.push(Arm { pos, pats, body: self.block()? });
            }
            self.next();
            return mk(SK::Match(e, arms));
        }
        if matches!(self.peek(), Tok::Ident(s) if s == "expect") && !matches!(self.peek2(), Tok::Newline | Tok::Op("=" | "." | "+=" | "-=" | "*=" | "/=" | "%=" | ":" | "," | "[")) {
            self.next();
            let e = self.expr()?;
            self.newline()?;
            return mk(SK::Expect(e));
        }
        // `animate x to 40.0 over 300` moves x a little on every frame.
        if matches!((self.peek(), self.peek2()), (Tok::Ident(s), Tok::Ident(_)) if s == "animate") {
            self.next();
            let target = self.expr()?;
            let word = |p: &mut Self, w: &str| {
                if matches!(p.peek(), Tok::Ident(s) if s == w) {
                    p.next();
                    return Ok(());
                }
                Err(p.unexpected(&format!("`{w}`")).hint("animate x to 40.0 over 300"))
            };
            word(self, "to")?;
            let to = self.expr()?;
            word(self, "over")?;
            let ms = self.expr()?;
            self.newline()?;
            let arg = |e| Arg { name: None, is_mut: false, e };
            let screen = Expr { k: EK::Var("kui".into()), pos, end };
            let k = EK::Method(Box::new(screen), "move".into(), target.pos, vec![arg(target.clone()), arg(to), arg(ms)]);
            return mk(SK::Assign { target, ann: None, op: None, value: Expr { k, pos, end } });
        }
        if matches!((self.peek(), self.peek2()), (Tok::Ident(s), Tok::Ident(_)) if s == "to" || s == "thing" || s == "kind") {
            return Err(Diag::new("E114", pos, "functions and structs go at the top level"));
        }
        if self.is_op("$") {
            self.next();
            let e = self.expr()?;
            self.newline()?;
            let k = EK::Call("$".into(), vec![Arg { name: None, is_mut: false, e }]);
            return mk(SK::Expr(Expr { k, pos, end: self.prev_end() }));
        }
        if self.starts("say") {
            self.next();
            let mut v = vec![];
            // `say(a, b)` is fine too.
            let round = self.is_op("(") && {
                let mut n = 0;
                let z = (self.i..self.t.len()).find(|i| {
                    n += matches!(self.t[*i].tok, Tok::Op("(" | "[" | "{")) as i32 - matches!(self.t[*i].tok, Tok::Op(")" | "]" | "}")) as i32;
                    n == 0
                });
                z.is_some_and(|z| matches!(self.t[(z + 1).min(self.t.len() - 1)].tok, Tok::Newline | Tok::Eof))
            };
            if round {
                self.next();
                v = self.args()?;
            } else if *self.peek() != Tok::Newline {
                loop {
                    v.push(Arg { name: None, is_mut: false, e: self.expr()? });
                    if !self.op(",") {
                        break;
                    }
                }
            }
            let end = self.prev_end();
            self.newline()?;
            return mk(SK::Expr(Expr { k: EK::Call("say".into(), v), pos, end }));
        }
        let k = if self.starts("give") {
            self.next();
            if *self.peek() == Tok::Newline { SK::Return(None) } else { SK::Return(Some(self.values()?)) }
        } else if self.kw("break") {
            SK::Break
        } else if self.kw("continue") {
            SK::Continue
        } else {
            let target = self.expr()?;
            if self.is_op(",") {
                let mut v = vec![target];
                while self.op(",") {
                    v.push(self.expr()?);
                }
                let mut names = vec![];
                for e in v {
                    let EK::Var(n) = e.k else { return Err(Diag::new("E110", e.pos, "several results go into plain names").hint("a, b = f()")) };
                    names.push((n, e.pos));
                }
                self.want("=")?;
                let e = self.values()?;
                self.newline()?;
                return mk(SK::Unpack(names, e));
            }
            let ann = if self.is_op(":") {
                if *self.peek2() == Tok::Newline {
                    return Err(Diag::new("E112", self.pos(), "blocks have no `:`").replace(self.pos(), self.end(), ""));
                }
                self.next();
                Some(self.ty()?)
            } else {
                None
            };
            let op = match self.peek() {
                Tok::Op("=") => Some(None),
                Tok::Op("+=") => Some(Some(Op::Add)),
                Tok::Op("-=") => Some(Some(Op::Sub)),
                Tok::Op("*=") => Some(Some(Op::Mul)),
                Tok::Op("/=") => Some(Some(Op::Div)),
                Tok::Op("%=") => Some(Some(Op::Rem)),
                Tok::Op("&=") => Some(Some(Op::BitAnd)),
                Tok::Op("|=") => Some(Some(Op::BitOr)),
                Tok::Op("^=") => Some(Some(Op::BitXor)),
                Tok::Op("<<=") => Some(Some(Op::Shl)),
                Tok::Op(">>=") => Some(Some(Op::Shr)),
                _ => None,
            };
            match op {
                Some(op) => {
                    self.next();
                    SK::Assign { target, ann, op, value: self.expr()? }
                }
                None if ann.is_some() => return Err(self.unexpected("`=` and a value")),
                None => SK::Expr(target),
            }
        };
        self.newline()?;
        mk(k)
    }

    /// One value, or several with commas.
    fn values(&mut self) -> R<Expr> {
        let e = self.expr()?;
        if !self.is_op(",") {
            return Ok(e);
        }
        let pos = e.pos;
        let mut v = vec![e];
        while self.op(",") {
            v.push(self.expr()?);
        }
        Ok(Expr { k: EK::Tuple(v), pos, end: self.prev_end() })
    }

    fn expr(&mut self) -> R<Expr> {
        self.depth += 1;
        if self.depth > 200 {
            return Err(Diag::new("E110", self.pos(), "expression is nested too deeply"));
        }
        let e = self.bin(0)?;
        let e = if self.op("?") {
            let a = self.expr()?;
            if !self.op(":") {
                return Err(self.unexpected("`:`").hint("`x > 0 ? \"yes\" : \"no\"`; to end at `none` before more of a value: `(f()?) - 1`"));
            }
            let b = self.expr()?;
            let (pos, end) = (e.pos, b.end);
            Expr { k: EK::Pick(Box::new(e), Box::new(a), Box::new(b)), pos, end }
        } else {
            e
        };
        self.depth -= 1;
        Ok(e)
    }

    /// Whether `or` goes on with one more value for `is`: a plain one, and nothing is done with it.
    fn more_is(&self) -> bool {
        let t = |n: usize| &self.t[(self.i + n).min(self.t.len() - 1)].tok;
        let n = match (t(1), t(2), t(3)) {
            (Tok::Str(_) | Tok::Int(_) | Tok::Float(_) | Tok::Kw("true" | "false" | "none"), ..) => 2,
            (Tok::Op("-"), Tok::Int(_) | Tok::Float(_), _) => 3,
            (Tok::Ident(s), Tok::Op("."), Tok::Ident(_)) if s.starts_with(char::is_uppercase) => 4,
            _ => return false,
        };
        self.is_kw("or") && matches!(t(n), Tok::Newline | Tok::Eof | Tok::Kw(_) | Tok::Op(")" | "]" | "}" | "," | ":" | "?" | "??"))
    }
    /// `x is "a" or "b"` is `x == "a" or x == "b"`, but looks at `x` only once if that is work.
    fn is_rest(&mut self, l: Expr) -> R<Expr> {
        fn free(e: &Expr) -> bool {
            match &e.k {
                EK::Var(_) | EK::Int(_) => true,
                EK::Field(b, ..) => free(b),
                EK::Index(a, b) => free(a) && free(b),
                _ => false,
            }
        }
        let not = self.kw("not");
        let mut v = vec![self.bin(5)?];
        while self.more_is() {
            self.next();
            v.push(self.bin(5)?);
        }
        let (pos, end) = (l.pos, v.last().unwrap().end);
        let mk = |k| Expr { k, pos, end };
        let e = if v.len() == 1 || free(&l) {
            let mut all = v.into_iter().map(|r| mk(EK::Bin(Op::Eq, Box::new(l.clone()), Box::new(r))));
            let first = all.next().unwrap();
            all.fold(first, |a, b| mk(EK::Bin(Op::Or, Box::new(a), Box::new(b))))
        } else {
            mk(EK::Method(Box::new(mk(EK::List(v))), "contains".into(), pos, vec![Arg { name: None, is_mut: false, e: l }]))
        };
        Ok(if not { mk(EK::Not(Box::new(e))) } else { e })
    }

    fn bin(&mut self, level: usize) -> R<Expr> {
        const LEVELS: &[&[(&str, Op)]] = &[
            &[("??", Op::Else)],
            &[("or", Op::Or)],
            &[("and", Op::And)],
            &[],
            &[("==", Op::Eq), ("!=", Op::Ne), ("<", Op::Lt), ("<=", Op::Le), (">", Op::Gt), (">=", Op::Ge)],
            &[("|", Op::BitOr)],
            &[("^", Op::BitXor)],
            &[("&", Op::BitAnd)],
            &[("<<", Op::Shl), (">>", Op::Shr)],
            &[("+", Op::Add), ("-", Op::Sub)],
            &[("*", Op::Mul), ("/", Op::Div), ("%", Op::Rem)],
        ];
        if level == LEVELS.len() {
            return self.unary();
        }
        if level == 3 {
            let pos = self.pos();
            if self.kw("not") {
                let e = self.bin(3)?;
                let end = e.end;
                return Ok(Expr { k: EK::Not(Box::new(e)), pos, end });
            }
            return self.bin(4);
        }
        let mut l = self.bin(level + 1)?;
        if level == 4 && self.is_word("is") {
            self.next();
            return self.is_rest(l);
        }
        let mut n = 0;
        while let Tok::Op(s) | Tok::Kw(s) = self.peek() {
            let Some((_, op)) = LEVELS[level].iter().find(|(t, _)| t == s) else { break };
            n += 1;
            if level == 4 && n > 1 {
                return Err(Diag::new("E120", self.pos(), "comparisons cannot be chained").hint("write `a <= x and x <= b`"));
            }
            self.next();
            let r = self.bin(level + 1)?;
            let (pos, end) = (l.pos, r.end);
            l = Expr { k: EK::Bin(*op, Box::new(l), Box::new(r)), pos, end };
        }
        Ok(l)
    }

    fn unary(&mut self) -> R<Expr> {
        let pos = self.pos();
        // `~x` turns all bits: the same as `x ^ -1`, and as `x ^ 0xffff_ffff_ffff_ffff` for uint.
        if self.op("~") {
            let e = self.unary()?;
            let end = e.end;
            return Ok(Expr { k: EK::Method(Box::new(e), "~".into(), pos, vec![]), pos, end });
        }
        if self.op("-") {
            self.depth += 1;
            if self.depth > 200 {
                return Err(Diag::new("E110", pos, "expression is nested too deeply"));
            }
            let e = self.unary()?;
            self.depth -= 1;
            let end = e.end;
            return Ok(Expr { k: EK::Neg(Box::new(e)), pos, end });
        }
        let mut e = self.atom()?;
        loop {
            // `f()?`, where no value follows; else it is `c ? a : b`.
            if self.is_op("?") && !self.value_follows() {
                self.next();
                e = Expr { k: EK::Try(Box::new(e)), pos, end: self.prev_end() };
                continue;
            }
            // `fs[0](3)` and `f(1)(2)`: nothing stands between the brackets.
            if self.is_op("(") && self.prev_end() == self.pos() && self.i > 0 && matches!(self.t[self.i - 1].tok, Tok::Op(")" | "]")) {
                self.next();
                e = Expr { k: EK::Apply(Box::new(e), self.args()?), pos, end: self.prev_end() };
                continue;
            }
            if self.op(".") {
                let (n, np) = self.ident("a field or method name")?;
                let k = if self.op("(") {
                    EK::Method(Box::new(e), n, np, self.args()?)
                } else {
                    EK::Field(Box::new(e), n, np)
                };
                e = Expr { k, pos, end: self.prev_end() };
            } else if self.op("[") {
                let at = self.pos();
                let int = |n| Expr { k: EK::Int(n), pos: at, end: at };
                let i = if self.is_op("..") || self.is_op("..=") { int(0) } else { self.expr()? };
                if self.is_op(":") {
                    return Err(Diag::new("E121", self.pos(), "a part is written with `..`").replace(self.pos(), self.end(), ".."));
                }
                // `s[2..5]`, `s[2..]` and `s[..5]` are `s.slice(from, to)`.
                let with = self.is_op("..=");
                if with || self.is_op("..") {
                    let dots = self.pos();
                    self.next();
                    let mut to = if self.is_op("]") && !with { int(i64::MAX as u64) } else { self.expr()? };
                    if with {
                        let (pos, end) = (to.pos, to.end);
                        to = Expr { k: EK::Bin(Op::Add, Box::new(to), Box::new(int(1))), pos, end };
                    }
                    self.want("]")?;
                    let arg = |e| Arg { name: None, is_mut: false, e };
                    e = Expr { k: EK::Method(Box::new(e), "slice".into(), dots, vec![arg(i), arg(to)]), pos, end: self.prev_end() };
                    continue;
                }
                self.want("]")?;
                e = Expr { k: EK::Index(Box::new(e), Box::new(i)), pos, end: self.prev_end() };
            } else {
                return Ok(e);
            }
        }
    }

    /// Whether the token after the next one begins a value.
    fn value_follows(&self) -> bool {
        match self.peek2() {
            Tok::Ident(w) => w != "is",
            Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::Kw("true" | "false" | "none" | "not") => true,
            Tok::Op(o) => ["(", "[", "{", "-", "~"].contains(o),
            _ => false,
        }
    }

    fn args(&mut self) -> R<Vec<Arg>> {
        let mut v = vec![];
        while !self.is_op(")") {
            let is_mut = self.kw("mut");
            let mut name = None;
            if let (Tok::Ident(s), Tok::Op(o)) = (self.peek().clone(), self.peek2().clone()) {
                let p = self.pos();
                if o == ":" {
                    self.next();
                    self.next();
                    name = Some((s, p));
                } else if o == "=" {
                    let q = self.t[self.i + 1].clone();
                    return Err(Diag::new("E122", q.pos, "named arguments use `:`").replace(q.pos, q.end, ":"));
                }
            }
            v.push(Arg { name, is_mut, e: self.expr()? });
            if !self.op(",") {
                break;
            }
        }
        self.want(")")?;
        Ok(v)
    }

    fn atom(&mut self) -> R<Expr> {
        let (pos, end) = (self.pos(), self.end());
        let mk = |k| Ok(Expr { k, pos, end });
        match self.next() {
            Tok::Int(n) => mk(EK::Int(n)),
            Tok::Float(n) => mk(EK::Float(n)),
            Tok::Kw("true") => mk(EK::Bool(true)),
            Tok::Kw("false") => mk(EK::Bool(false)),
            Tok::Kw("none") => mk(EK::None),
            Tok::Ident(w) if w == "to" && self.is_op("(") => {
                self.next();
                let mut v = vec![];
                while !self.is_op(")") {
                    let (n, p) = self.ident("a name")?;
                    v.push((n, p, if self.op(":") { Some(self.ty()?) } else { None }));
                    if !self.op(",") {
                        break;
                    }
                }
                self.want(")")?;
                if *self.peek() == Tok::Newline {
                    return Err(self.unexpected("a value").hint("`xs.sort(to(x) x.price)`; longer code goes into a function with a name"));
                }
                let b = self.expr()?;
                let end = b.end;
                Ok(Expr { k: EK::Lambda(v, Box::new(b)), pos, end })
            }
            // `bg work(x)` is `bg(to() work(x))`: it runs in the background.
            Tok::Ident(w) if w == "bg" && matches!(self.peek(), Tok::Ident(n) if n != "is") => {
                let e = self.unary()?;
                let (at, end) = (e.pos, e.end);
                let f = Expr { k: EK::Lambda(vec![], Box::new(e)), pos: at, end };
                Ok(Expr { k: EK::Call(w, vec![Arg { name: None, is_mut: false, e: f }]), pos, end })
            }
            // `ask "Name? "`, and `to() say "x"` as a short function.
            Tok::Ident(w) if (w == "ask" || w == "say") && !matches!(self.peek(), Tok::Op(_) | Tok::Newline | Tok::Eof) => {
                let e = self.expr()?;
                let end = e.end;
                Ok(Expr { k: EK::Call(w, vec![Arg { name: None, is_mut: false, e }]), pos, end })
            }
            Tok::Ident(n) => {
                for (bad, good) in [("True", "true"), ("False", "false"), ("None", "none"), ("null", "none"), ("nil", "none")] {
                    if n == bad {
                        return Err(Diag::new("E123", pos, format!("`{bad}` is written `{good}`")).replace(pos, end, good));
                    }
                }
                if self.op("(") {
                    let a = self.args()?;
                    return Ok(Expr { k: EK::Call(n, a), pos, end: self.prev_end() });
                }
                mk(EK::Var(n))
            }
            Tok::Str(parts) => {
                let mut v = vec![];
                for p in parts {
                    v.push(match p {
                        Part::Lit(s) => SPart::Lit(s),
                        Part::Code(src, p, prec) => {
                            let mut q = Parser { t: lex(&src, p, true)?, i: 0, depth: self.depth + 1, inline: false, colons: vec![] };
                            let e = q.expr()?;
                            if *q.peek() != Tok::Eof {
                                return Err(q.unexpected("`}`"));
                            }
                            SPart::Expr(e, prec)
                        }
                    });
                }
                mk(EK::Str(v))
            }
            Tok::Op("(") => {
                let mut e = self.expr()?;
                self.want(")")?;
                e.pos = pos;
                e.end = self.prev_end();
                Ok(e)
            }
            Tok::Op("[") => {
                let mut v = vec![];
                while !self.is_op("]") {
                    v.push(self.expr()?);
                    if v.len() == 1 && self.op(";") {
                        let n = self.expr()?;
                        self.want("]")?;
                        let k = EK::Fill(Box::new(v.pop().unwrap()), Box::new(n));
                        return Ok(Expr { k, pos, end: self.prev_end() });
                    }
                    if !self.op(",") {
                        break;
                    }
                }
                self.want("]")?;
                Ok(Expr { k: EK::List(v), pos, end: self.prev_end() })
            }
            Tok::Op("{") => {
                let mut v = vec![];
                while !self.is_op("}") {
                    let k = self.expr()?;
                    self.want(":")?;
                    v.push((k, self.expr()?));
                    if !self.op(",") {
                        break;
                    }
                }
                self.want("}")?;
                Ok(Expr { k: EK::Map(v), pos, end: self.prev_end() })
            }
            Tok::Op("+") => {
                Err(Diag::new("E110", pos, "expected a value, got `+`").hint("there is no `++`; use `x += 1`"))
            }
            t => Err(Diag::new("E110", pos, format!("expected a value, got {}", show(&t)))),
        }
    }
}
