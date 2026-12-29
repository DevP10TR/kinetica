use crate::diag::{Diag, Pos};

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Lit(String),
    /// Source of an interpolated expression, where it starts, and the `:.N` precision.
    Code(String, Pos, Option<u8>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Kw(&'static str),
    Int(u64),
    Float(f64),
    Str(Vec<Part>),
    Op(&'static str),
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub pos: Pos,
    pub end: Pos,
}

pub const KEYWORDS: &[&str] = &[
    "fn", "struct", "const", "if", "else", "while", "for", "in", "return", "break", "continue", "and", "or", "not",
    "true", "false", "none", "let", "mut",
];
const OPS: &[&str] = &[
    "..=", "<<=", ">>=", "->", "..", "<<", ">>", "&=", "|=", "^=", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "??", "&&", "||", "+", "-", "*", "/", "%",
    "<", ">", "=", "(", ")", "[", "]", ",", ".", ":", "?", ";", "!", "{", "}", "&", "|", "^", "~",
];

struct Lx {
    c: Vec<char>,
    i: usize,
    line: u32,
    col: u32,
    out: Vec<Token>,
}

impl Lx {
    fn pos(&self) -> Pos {
        Pos { line: self.line, col: self.col }
    }
    fn at(&self, n: usize) -> char {
        self.c.get(self.i + n).copied().unwrap_or('\0')
    }
    fn adv(&mut self) -> char {
        let ch = self.at(0);
        self.i += 1;
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        ch
    }
    fn push(&mut self, tok: Tok, pos: Pos) {
        let end = self.pos();
        self.out.push(Token { tok, pos, end });
    }
}

/// Splits source into tokens. `start` is the position of the first character, so
/// pieces of a file can be lexed on their own.
pub fn lex(src: &str, start: Pos, inline: bool) -> Result<Vec<Token>, Diag> {
    let mut l = Lx { c: src.chars().filter(|c| *c != '\r').collect(), i: 0, line: start.line, col: start.col, out: vec![] };
    let mut indents = vec![0u32];
    let mut depth = 0i32;
    let mut line_start = !inline;
    while l.i < l.c.len() {
        if line_start {
            let mut n = 0;
            while l.at(0) == ' ' {
                l.adv();
                n += 1;
            }
            if l.at(0) == '\t' {
                let p = l.pos();
                return Err(Diag::new("E101", p, "tab in indentation").replace(p, Pos { col: p.col + 1, ..p }, "    "));
            }
            if l.at(0) == '\n' {
                l.adv();
                continue;
            }
            if l.at(0) == '#' {
                while l.i < l.c.len() && l.at(0) != '\n' {
                    l.adv();
                }
                continue;
            }
            if l.i >= l.c.len() {
                break;
            }
            line_start = false;
            let p = l.pos();
            if n > *indents.last().unwrap() {
                indents.push(n);
                l.push(Tok::Indent, p);
            }
            while n < *indents.last().unwrap() {
                indents.pop();
                l.push(Tok::Dedent, p);
            }
            if n != *indents.last().unwrap() {
                return Err(Diag::new("E102", p, "indentation matches no open block").hint("use 4 spaces per level"));
            }
        }
        let p = l.pos();
        let ch = l.at(0);
        match ch {
            ' ' | '\t' => {
                l.adv();
            }
            '\n' => {
                if depth > 0 {
                    l.adv();
                } else {
                    l.push(Tok::Newline, p);
                    l.adv();
                    line_start = true;
                }
            }
            '#' => {
                while l.i < l.c.len() && l.at(0) != '\n' {
                    l.adv();
                }
            }
            // `$ npm install`: a command, as it is, up to the end of the line.
            '$' if !inline && l.at(1) == ' ' && matches!(l.out.last().map(|t| &t.tok), None | Some(Tok::Newline | Tok::Indent | Tok::Dedent)) => {
                l.adv();
                l.push(Tok::Op("$"), p);
                command(&mut l)?;
            }
            '"' if l.at(1) == '"' && l.at(2) == '"' => long(&mut l, false)?,
            'r' if l.at(1) == '"' && l.at(2) == '"' && l.at(3) == '"' => {
                l.adv();
                long(&mut l, true)?;
            }
            '"' => string(&mut l)?,
            '\'' => {
                let mut j = 1;
                while l.at(j) != '\'' && l.at(j) != '\n' && l.at(j) != '\0' {
                    j += 1;
                }
                let d = Diag::new("E103", p, "strings use double quotes");
                let body: String = l.c[l.i + 1..(l.i + j).min(l.c.len())].iter().collect();
                return Err(if l.at(j) == '\'' && !body.contains('"') {
                    d.replace(p, Pos { col: p.col + j as u32 + 1, ..p }, format!("\"{body}\""))
                } else {
                    d
                });
            }
            '0'..='9' => number(&mut l)?,
            // `r"\d+"`: nothing in it has a meaning, except `\"`.
            'r' if l.at(1) == '"' => {
                l.adv();
                l.adv();
                let mut s = String::new();
                loop {
                    match l.at(0) {
                        '\0' | '\n' => return Err(Diag::new("E106", p, "string is not closed").hint("add `\"`")),
                        '"' => break,
                        '\\' if l.at(1) == '"' => {
                            l.adv();
                        }
                        _ => {}
                    }
                    s.push(l.adv());
                }
                l.adv();
                l.push(Tok::Str(vec![Part::Lit(s)]), p);
            }
            c if c.is_alphabetic() || c == '_' => {
                let mut s = String::new();
                while l.at(0).is_alphanumeric() || l.at(0) == '_' {
                    s.push(l.adv());
                }
                let t = match KEYWORDS.iter().find(|k| **k == s) {
                    Some(k) => Tok::Kw(k),
                    None => Tok::Ident(s),
                };
                l.push(t, p);
            }
            _ => {
                let Some(op) = OPS.iter().find(|o| o.chars().enumerate().all(|(i, c)| l.at(i) == c)) else {
                    return Err(Diag::new("E104", p, format!("unexpected character `{ch}`")));
                };
                for _ in 0..op.len() {
                    l.adv();
                }
                let end = l.pos();
                match *op {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth -= 1,
                    "&&" => return Err(Diag::new("E105", p, "`&&` is written `and`").replace(p, end, "and")),
                    "||" => return Err(Diag::new("E105", p, "`||` is written `or`").replace(p, end, "or")),
                    "!" => return Err(Diag::new("E105", p, "`!` is written `not`").replace(p, end, "not ")),
                    ";" if depth == 0 => {
                        return Err(Diag::new("E105", p, "no `;` at the end of a line").replace(p, end, ""));
                    }
                    _ => {}
                }
                l.push(Tok::Op(op), p);
            }
        }
    }
    let p = l.pos();
    if !inline {
        if !matches!(l.out.last(), None | Some(Token { tok: Tok::Newline, .. })) {
            l.push(Tok::Newline, p);
        }
        for _ in 1..indents.len() {
            l.push(Tok::Dedent, p);
        }
    }
    l.push(Tok::Eof, p);
    Ok(l.out)
}

fn number(l: &mut Lx) -> Result<(), Diag> {
    let p = l.pos();
    let mut s = String::new();
    // `0xff` and `0b1010`
    let base = match (l.at(0), l.at(1)) {
        ('0', 'x' | 'X') => 16,
        ('0', 'b' | 'B') => 2,
        _ => 10,
    };
    if base != 10 {
        l.adv();
        l.adv();
        while l.at(0).is_ascii_alphanumeric() || l.at(0) == '_' {
            let c = l.adv();
            if c != '_' {
                s.push(c);
            }
        }
        let n = u64::from_str_radix(&s, base).map_err(|e| match e.kind() {
            std::num::IntErrorKind::PosOverflow => Diag::new("E104", p, "integer does not fit in 64 bits"),
            _ => Diag::new("E104", p, if base == 16 { "bad number; after `0x` come digits and a to f" } else { "bad number; after `0b` come 0 and 1" }),
        })?;
        l.push(Tok::Int(n), p);
        return Ok(());
    }
    let mut float = false;
    loop {
        let c = l.at(0);
        if c.is_ascii_digit() || c == '_' {
            if c != '_' {
                s.push(c);
            }
        } else if c == '.' && !float && l.at(1).is_ascii_digit() {
            float = true;
            s.push(c);
        } else if (c == 'e' || c == 'E') && (l.at(1).is_ascii_digit() || (l.at(1) == '-' && l.at(2).is_ascii_digit())) {
            float = true;
            s.push(c);
            l.adv();
            s.push(l.at(0));
        } else {
            break;
        }
        l.adv();
    }
    if l.at(0).is_alphabetic() {
        return Err(Diag::new("E104", p, "a name cannot start with a digit"));
    }
    let t = if float {
        Tok::Float(s.parse().map_err(|_| Diag::new("E104", p, "invalid number"))?)
    } else {
        Tok::Int(s.parse().map_err(|_| Diag::new("E104", p, "integer does not fit in 64 bits"))?)
    };
    l.push(t, p);
    Ok(())
}

/// Tells `"{" + x + "}"`, where the brace is text, from `"{", ".join(xs)}"`.
/// It is text if nothing closes it, or if the "code" would be a string that only
/// makes sense as the space between two strings.
fn brace_alone(l: &Lx) -> bool {
    let mut i = 2;
    while l.at(i) != '"' {
        match l.at(i) {
            '\0' | '\n' => return true,
            '\\' => i += 2,
            _ => i += 1,
        }
    }
    let after = l.at(i + 1);
    let word = |c: char| c.is_alphanumeric() || c == '_';
    word(after) || after == '}' && !word(l.at(2))
}

/// The rest of a line that starts with `$`. `{x}` inserts a value, `{{` and `}}` are braces.
fn command(l: &mut Lx) -> Result<(), Diag> {
    while l.at(0) == ' ' {
        l.adv();
    }
    let p = l.pos();
    let (mut parts, mut lit) = (vec![], String::new());
    while l.at(0) != '\n' && l.at(0) != '\0' {
        let c = l.at(0);
        if (c == '{' || c == '}') && l.at(1) == c {
            l.adv();
            lit.push(l.adv());
        } else if c == '{' {
            let q = l.pos();
            l.adv();
            let at = l.pos();
            let mut code = String::new();
            while l.at(0) != '}' {
                if l.at(0) == '\n' || l.at(0) == '\0' {
                    return Err(Diag::new("E108", q, "`{` is not closed in this command").hint("write `{{` for a plain brace"));
                }
                code.push(l.adv());
            }
            l.adv();
            parts.push(Part::Lit(std::mem::take(&mut lit)));
            parts.push(Part::Code(code, at, None));
        } else {
            lit.push(l.adv());
        }
    }
    parts.push(Part::Lit(lit.trim_end().into()));
    l.push(Tok::Str(parts), p);
    Ok(())
}

/// A text on many lines between `"""`. Its lines are indented like the closing `"""`,
/// and the last one has no line break.
fn long(l: &mut Lx, raw: bool) -> Result<(), Diag> {
    let p = l.pos();
    for _ in 0..3 {
        l.adv();
    }
    while l.at(0) == ' ' {
        l.adv();
    }
    if l.at(0) != '\n' {
        return Err(Diag::new("E109", l.pos(), "the text starts on the line after `\"\"\"`"));
    }
    l.adv();
    // The line that has only `"""` in front ends the text and gives the indentation.
    let (mut i, mut col, mut dent) = (l.i, 0, None);
    while i < l.c.len() {
        if l.c[i..].starts_with(&['"', '"', '"']) && l.c[i - col..i].iter().all(|c| *c == ' ') {
            dent = Some(col);
            break;
        }
        col = if l.c[i] == '\n' { 0 } else { col + 1 };
        i += 1;
    }
    let Some(dent) = dent else { return Err(Diag::new("E109", p, "the text is not closed").hint("put `\"\"\"` on a line of its own")) };
    let (mut parts, mut lit) = (vec![], String::new());
    let end = i - col;
    let mut first = true;
    while l.i < end {
        if !first {
            lit.push('\n');
        }
        first = false;
        for _ in 0..dent {
            match l.at(0) {
                ' ' => drop(l.adv()),
                '\n' => break,
                _ => return Err(Diag::new("E109", l.pos(), "this line is indented less than the closing `\"\"\"`")),
            }
        }
        while l.at(0) != '\n' {
            if raw || l.at(0) == '"' {
                lit.push(l.adv());
            } else {
                piece(l, &mut lit, &mut parts)?;
            }
        }
        l.adv();
    }
    for _ in 0..dent + 3 {
        l.adv();
    }
    if !lit.is_empty() || parts.is_empty() {
        parts.push(Part::Lit(lit));
    }
    l.push(Tok::Str(parts), p);
    Ok(())
}

fn string(l: &mut Lx) -> Result<(), Diag> {
    let p = l.pos();
    l.adv();
    let mut parts = vec![];
    let mut lit = String::new();
    loop {
        match l.at(0) {
            '\0' | '\n' => return Err(Diag::new("E106", p, "string is not closed").hint("add `\"`; use \\n for a new line, or `\"\"\"` for a long text")),
            '"' => {
                l.adv();
                break;
            }
            _ => piece(l, &mut lit, &mut parts)?,
        }
    }
    if !lit.is_empty() || parts.is_empty() {
        parts.push(Part::Lit(lit));
    }
    l.push(Tok::Str(parts), p);
    Ok(())
}

/// One character, an escape, or a value in braces.
fn piece(l: &mut Lx, lit: &mut String, parts: &mut Vec<Part>) -> Result<(), Diag> {
    let q = l.pos();
    match l.at(0) {
        '\\' => {
            l.adv();
            if l.at(0) == 'u' && l.at(1) == '{' {
                l.adv();
                l.adv();
                let mut h = String::new();
                while l.at(0).is_ascii_hexdigit() && h.len() < 6 {
                    h.push(l.adv());
                }
                let c = u32::from_str_radix(&h, 16).ok().and_then(char::from_u32).filter(|_| l.at(0) == '}');
                let Some(c) = c else { return Err(Diag::new("E107", q, "bad letter number").hint("write a hexadecimal number, like \\u{1f600}")) };
                l.adv();
                lit.push(c);
                return Ok(());
            }
            lit.push(match l.adv() {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                '0' => '\0',
                'e' => '\x1b',
                '\\' => '\\',
                '"' => '"',
                '{' => '{',
                '}' => '}',
                c => return Err(Diag::new("E107", q, format!("unknown escape `\\{c}`")).hint("known: \\n \\t \\r \\0 \\e \\u{1f600} \\\\ \\\" \\{ \\}")),
            });
        }
        '{' if l.at(1) == '{' => {
            l.adv();
            l.adv();
            lit.push('{');
        }
        '}' if l.at(1) == '}' => {
            l.adv();
            l.adv();
            lit.push('}');
        }
        // `"{"`, `"{\n"` and a `}` alone cannot be code, so they mean themselves.
        '{' if l.at(1) == '\\' || l.at(1) == '"' && brace_alone(l) => lit.push(l.adv()),
        '}' => lit.push(l.adv()),
        '{' => {
            l.adv();
            if !lit.is_empty() {
                parts.push(Part::Lit(std::mem::take(lit)));
            }
            let cp = l.pos();
            let mut code = String::new();
            let (mut depth, mut quoted) = (0, false);
            loop {
                let c = l.at(0);
                if c == '\0' || c == '\n' {
                    return Err(Diag::new("E108", q, "`{` is not closed in this string").hint("write `{{` for a plain brace"));
                }
                if c == '\\' && quoted {
                    code.push(l.adv());
                    code.push(l.adv());
                    continue;
                }
                if c == '"' {
                    quoted = !quoted;
                }
                if !quoted {
                    if c == '{' {
                        depth += 1;
                    }
                    if c == '}' {
                        if depth == 0 {
                            break;
                        }
                        depth -= 1;
                    }
                }
                code.push(l.adv());
            }
            l.adv();
            let mut prec = None;
            if let Some(k) = code.rfind(":.")
                && let Ok(n) = code[k + 2..].trim().parse::<u8>()
            {
                prec = Some(n.min(17));
                code.truncate(k);
            }
            if code.trim().is_empty() {
                return Err(Diag::new("E108", q, "empty `{}` in a string").hint("write `{{}}` for plain braces"));
            }
            parts.push(Part::Code(code, cp, prec));
        }
        _ => lit.push(l.adv()),
    }
    Ok(())
}
