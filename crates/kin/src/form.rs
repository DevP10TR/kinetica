//! `kin short` and `kin nice`: the same program with few tokens, or easy to read.
//! `kin read` and `kin edit`: one function of a file, without the rest of it.
//! Comments stay. A result that would not be the same program is never given.

use crate::diag::{Diag, Pos};
use crate::lexer::{Tok, Token, lex};
use crate::parser::{Chunk, inline_bodies, split};

/// Methods without arguments that need no `()`.
const PLAIN: &[&str] = &["len", "first", "last", "upper", "lower", "trim", "trim_start", "trim_end", "chars", "lines", "words", "keys", "values", "sum", "reversed", "sorted", "unique"];

struct Line {
    level: usize,
    /// Tokens `from..to` of the file, without the end of the line.
    from: usize,
    to: usize,
    /// Comments and empty lines above, with their levels.
    above: Vec<(usize, String)>,
    after: Option<String>,
}

struct Form<'a> {
    c: Vec<char>,
    starts: Vec<usize>,
    t: Vec<Token>,
    colons: Vec<Pos>,
    fields: Vec<String>,
    short: bool,
    drop: bool,
    src: &'a str,
}

/// The program in the other form.
pub fn shape(src: &str, short: bool, drop: bool) -> Result<String, Diag> {
    let src = src.replace('\r', "");
    let c: Vec<char> = src.chars().collect();
    let mut starts = vec![0];
    starts.extend(c.iter().enumerate().filter(|x| *x.1 == '\n').map(|x| x.0 + 1));
    let t = lex(&src, Pos { line: 1, col: 1 }, false)?;
    let mut colons = vec![];
    for x in split(&src) {
        colons.extend(inline_bodies(&x)?);
    }
    // Names after which `:` stands at the start of a line, or in the brackets of a thing.
    let fields = t.windows(2).filter_map(|w| match (&w[0].tok, &w[1].tok) {
        (Tok::Ident(n), Tok::Op(":")) => Some(n.clone()),
        _ => None,
    });
    let fields = fields.collect();
    let f = Form { c, starts, t, colons, fields, short, drop, src: &src };
    let out = f.write();
    if same(&src, &out) { Ok(out) } else { Err(Diag::new("E110", Pos { line: 1, col: 1 }, "this file cannot be written in the other form")) }
}

/// The same tree, apart from places and `()` that may be left out.
fn same(a: &str, b: &str) -> bool {
    fn bare(s: &str) -> String {
        let t = crate::parts::tree(s).replace("(method ", "(field ");
        let c: Vec<char> = t.chars().collect();
        let (mut o, mut i) = (String::new(), 0);
        while i < c.len() {
            // `@3:7-3:9`, and `3:7` where a line begins.
            let first = c[i].is_ascii_digit() && (o.trim_end_matches(' ').ends_with('\n') || o.rsplit('\n').next().is_some_and(|l| l.trim_start() == "case "));
            if first || c[i] == '@' && c.get(i + 1).is_some_and(|x| x.is_ascii_digit()) {
                i += 1;
                while c.get(i).is_some_and(|x| x.is_ascii_digit() || matches!(x, ':' | '-')) {
                    i += 1;
                }
            } else {
                o.push(c[i]);
                i += 1;
            }
        }
        o
    }
    let (x, y) = (bare(a), bare(b));
    if x != y && std::env::var_os("KIN_FORM").is_some() {
        let k = x.bytes().zip(y.bytes()).position(|(a, b)| a != b).unwrap_or(0);
        let near = |s: &str| String::from_utf8_lossy(&s.as_bytes()[k.saturating_sub(120).min(s.len())..(k + 80).min(s.len())]).into_owned();
        eprintln!("--- {}\n+++ {}\n{b}", near(&x), near(&y));
    }
    x == y
}

fn word(t: &Tok) -> bool {
    matches!(t, Tok::Ident(_) | Tok::Kw(_) | Tok::Int(_) | Tok::Float(_))
}
fn is(t: &Tok, s: &str) -> bool {
    matches!(t, Tok::Op(x) if *x == s)
}
/// A value may begin with it, so a `?` before it is a question.
fn begins(t: &Tok) -> bool {
    match t {
        Tok::Ident(_) | Tok::Int(_) | Tok::Float(_) | Tok::Str(_) => true,
        Tok::Kw(k) => matches!(*k, "true" | "false" | "none" | "not"),
        Tok::Op(o) => matches!(*o, "(" | "[" | "{" | "-" | "~"),
        _ => false,
    }
}
fn open(t: &Tok) -> bool {
    matches!(t, Tok::Op("(" | "[" | "{"))
}
fn close(t: &Tok) -> bool {
    matches!(t, Tok::Op(")" | "]" | "}"))
}

impl Form<'_> {
    fn at(&self, p: Pos) -> usize {
        self.starts[p.line as usize - 1] + p.col as usize - 1
    }
    fn text(&self, i: usize) -> String {
        let (mut a, b) = (self.at(self.t[i].pos), self.at(self.t[i].end));
        // The `r` of a long raw text stands before the token.
        if self.c[a..b].starts_with(&['"', '"', '"']) && a > 0 && self.c[a - 1] == 'r' && (i == 0 || self.at(self.t[i - 1].end) < a) {
            a -= 1;
        }
        self.c[a..b].iter().collect()
    }
    /// What stands between two tokens: comments, and whether a line ended.
    fn gap(&self, i: usize) -> (Vec<String>, bool, bool) {
        let s: String = self.c[self.at(self.t[i - 1].end)..self.at(self.t[i].pos)].iter().collect();
        let notes = s.split('\n').filter_map(|l| l.find('#').map(|k| l[k..].trim_end().to_string())).collect();
        (notes, s.contains('\n'), !s.is_empty())
    }

    fn lines(&self) -> Vec<Line> {
        let mut out: Vec<Line> = vec![];
        let (mut i, mut done) = (0, 0);
        let mut cols = vec![0usize];
        while i < self.t.len() {
            while matches!(self.t[i].tok, Tok::Indent | Tok::Dedent) {
                if self.t[i].tok == Tok::Indent {
                    cols.push(self.t[i].pos.col as usize - 1);
                } else if cols.len() > 1 {
                    cols.pop();
                }
                i += 1;
            }
            let last = self.t[i].tok == Tok::Eof;
            let begin = if last { self.c.len() } else { self.at(self.t[i].pos) };
            // Whole lines above this one.
            let mut above = vec![];
            let s: String = self.c[done.min(begin)..begin].iter().collect();
            let mut ls: Vec<&str> = s.split('\n').collect();
            ls.pop();
            let deepest = out.last().map_or(0, |l: &Line| l.level).max(cols.len() - 1);
            for l in ls {
                let col = l.len() - l.trim_start().len();
                let level = col.div_ceil(4).min(deepest);
                let near = cols.iter().rposition(|c| *c <= col).unwrap_or(0);
                let level = if near + 1 == cols.len() && col > cols[near] { level.max(near) } else { near };
                above.push((level, l.trim().to_string()));
            }
            let from = i;
            while !matches!(self.t[i].tok, Tok::Newline | Tok::Eof) {
                i += 1;
            }
            let mut after = None;
            if !last {
                after = if i > from { self.gap(i).0.pop() } else { None };
                done = (self.at(self.t[i].pos) + 1).min(self.c.len());
            }
            out.push(Line { level: cols.len() - 1, from, to: i, above, after });
            if last {
                break;
            }
            i += 1;
        }
        out
    }

    fn write(&self) -> String {
        let lines = self.lines();
        let mut out = String::new();
        let mut i = 0;
        let pad = |n: usize| " ".repeat(if self.short { n } else { n * 4 });
        while i < lines.len() {
            let l = &lines[i];
            let mut empty = false;
            for (level, s) in &l.above {
                if s.is_empty() {
                    empty = true;
                    continue;
                }
                if empty && !out.is_empty() && (!self.short || *level == 0) {
                    out.push('\n');
                }
                empty = false;
                out += &format!("{}{s}\n", pad(*level));
            }
            if l.from == l.to {
                break;
            }
            if empty && !out.is_empty() && (!self.short || l.level == 0) {
                out.push('\n');
            }
            let (s, used) = self.whole(&lines, i);
            let after = lines[i + used - 1].after.as_ref().map_or(String::new(), |c| {
                // A comment stays in its column if there is room.
                let t = &self.t[l.to];
                let start = self.c[..self.at(t.pos)].iter().rposition(|x| *x == '\n').map_or(0, |k| k + 1);
                let col = self.at(t.pos) - start - c.chars().count().min(self.at(t.pos) - start);
                let now = l.level * 4 + s.chars().count();
                format!("{}{c}", " ".repeat(if self.short { 1 } else if s.contains('\n') { 2 } else { col.saturating_sub(now).max(2) }))
            });
            out += &format!("{}{s}{after}\n", pad(l.level));
            i += used;
        }
        while out.ends_with("\n\n") {
            out.pop();
        }
        if self.src.is_empty() { String::new() } else { out }
    }

    /// A line, with the block below it when that fits, and how many lines went in.
    fn whole(&self, l: &[Line], i: usize) -> (String, usize) {
        let head = self.line(&l[i]);
        let level = l[i].level;
        if !self.short || l[i].after.is_some() || head.contains('\n') || l.get(i + 1).is_none_or(|n| n.level <= level) {
            return (head, 1);
        }
        let first = match &self.t[l[i].from].tok {
            Tok::Ident(s) => s.as_str(),
            _ => "",
        };
        let end = (i + 1..l.len()).find(|k| l[*k].level <= level).unwrap_or(l.len());
        let clean = |k: usize| l[k].above.iter().all(|a| a.1.is_empty()) && (l[k].after.is_none() || k + 1 == end);
        if matches!(first, "thing" | "kind") && level == 0 {
            if !(i + 1..end).all(|k| clean(k) && l[k].after.is_none()) {
                return (head, 1);
            }
            let v: Vec<String> = (i + 1..end).map(|k| self.line(&l[k]).trim_end_matches(',').to_string()).collect();
            let s = format!("{head}({})", v.join(","));
            return if s.len() <= 140 && !s.contains('\n') { (s, end - i) } else { (head, 1) };
        }
        let command = is(&self.t[l[i + 1].from].tok, "$");
        if first == "match" || command || !clean(i + 1) {
            return (head, 1);
        }
        let (body, used) = self.whole(l, i + 1);
        let s = format!("{head}:{body}");
        if i + 1 + used == end && !s.contains('\n') && s.chars().count() <= 100 { (s, end - i) } else { (head, 1) }
    }

    /// Where the brackets opened at `i` close.
    fn closing(&self, i: usize) -> usize {
        let mut n = 0;
        for k in i..self.t.len() {
            if open(&self.t[k].tok) {
                n += 1;
            } else if close(&self.t[k].tok) {
                n -= 1;
                if n == 0 {
                    return k;
                }
            }
        }
        self.t.len()
    }

    fn line(&self, l: &Line) -> String {
        let step = if self.short { 1 } else { 4 };
        let (mut out, mut depth, mut level) = (String::new(), 0usize, l.level);
        // The lines where the open brackets are; those on one line indent once.
        let mut opened: Vec<u32> = vec![];
        // Signs that stand for others: `.slice(a, b)` is written `[a..b]`.
        let mut swap: Vec<(usize, &str)> = vec![];
        // The depths of open questions, for their `:`.
        let mut asks: Vec<usize> = vec![];
        let mut asked = false;
        let mut lone = false;
        let mut prev: Option<(String, usize)> = None;
        let mut i = l.from;
        while i < l.to {
            let t = &self.t[i].tok;
            let mut s = self.text(i);
            if let Some(x) = swap.iter().find(|x| x.0 == i) {
                s = x.1.into();
            }
            let mut skip = 1;
            if self.short && is(t, ".") && i + 3 < l.to && is(&self.t[i + 2].tok, "(") {
                let name = self.text(i + 1);
                let end = self.closing(i + 2);
                if name == "slice" && self.gap(i + 1).0.is_empty() {
                    let (mut n, mut commas) = (0, vec![]);
                    for k in i + 3..end {
                        let x = &self.t[k].tok;
                        n += open(x) as i32 - close(x) as i32;
                        if n == 0 && is(x, ",") {
                            commas.push(k);
                        }
                    }
                    if commas.len() == 1 && commas[0] + 1 < end {
                        s = "[".into();
                        swap.extend([(commas[0], ".."), (end, "]")]);
                        skip = 3;
                        // `[..3]`
                        if commas[0] == i + 4 && self.t[i + 3].tok == Tok::Int(0) {
                            skip = 4;
                        }
                    }
                }
            }
            if self.drop && is(t, "(") && i >= l.from + 2 && i + 1 < l.to && is(&self.t[i + 1].tok, ")") && is(&self.t[i - 2].tok, ".") {
                let name = self.text(i - 1);
                let value = i + 2 < l.to || i > l.from + 3;
                if PLAIN.contains(&name.as_str()) && value && !self.fields.contains(&name) && !self.t.get(i + 2).is_some_and(|x| is(&x.tok, "(") || is(&x.tok, "[")) {
                    i += 2;
                    continue;
                }
            }
            if close(t) {
                depth = depth.saturating_sub(1);
                opened.pop();
                asks.retain(|d| *d <= depth);
            }
            let ask = matches!(t, Tok::Op("?")) && self.t.get(i + 1).is_some_and(|n| begins(&n.tok));
            let answer = is(t, ":") && asks.last() == Some(&depth);
            let inline = self.colons.contains(&self.t[i].pos);
            if let Some((p, k)) = &prev {
                let (notes, broke, space) = self.gap(i);
                if inline && !self.short {
                    level += 1;
                    out += &format!("\n{}", " ".repeat(level * step));
                    prev = None;
                    i += 1;
                    continue;
                }
                if !notes.is_empty() || broke && !self.short {
                    for (n, x) in notes.iter().enumerate() {
                        out += &format!("{}{x}", if n == 0 { "  " } else { "\n" });
                    }
                    let mut on = opened.clone();
                    on.dedup();
                    out += &format!("\n{}", " ".repeat((level + on.len().max(!close(t) as usize)) * step));
                } else if self.space(p, *k, &s, i, space, lone, ask || asked, answer) {
                    out.push(' ');
                }
            }
            lone = matches!(t, Tok::Op("-" | "~")) && prev.as_ref().is_none_or(|(_, k)| self.before_value(*k, l.from));
            asked = ask;
            if ask {
                asks.push(depth);
            } else if answer {
                asks.pop();
                asked = true;
            }
            if s == "[" || open(t) {
                depth += 1;
                opened.push(self.t[i].pos.line);
            }
            out += &s;
            prev = Some((s, i));
            i += skip;
        }
        out.trim_end().to_string()
    }

    /// A `-` after this token belongs to the next value alone.
    fn before_value(&self, k: usize, from: usize) -> bool {
        match &self.t[k].tok {
            Tok::Op(o) => !matches!(*o, ")" | "]" | "}"),
            Tok::Kw(k) => !matches!(*k, "true" | "false" | "none"),
            Tok::Ident(s) => (k == from || self.colons.contains(&self.t[k - 1].pos)) && matches!(s.as_str(), "say" | "give" | "expect" | "repeat"),
            _ => false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn space(&self, a: &str, k: usize, b: &str, i: usize, had: bool, lone: bool, asked: bool, answer: bool) -> bool {
        let (x, y) = (&self.t[k].tok, &self.t[i].tok);
        if a == "$" {
            return true;
        }
        if word(x) && (word(y) || matches!(y, Tok::Str(_))) || matches!(x, Tok::Str(_)) && word(y) {
            return true;
        }
        if self.short && matches!(y, Tok::Str(_)) {
            return false;
        }
        // Brackets after a name are a call or an index, unless they stood apart.
        let apart = open(y) && b != ".." && (matches!(x, Tok::Ident(_)) || close(x) || matches!(x, Tok::Str(_)));
        if self.short {
            if apart {
                return had && matches!(x, Tok::Ident(_));
            }
            if matches!(x, Tok::Kw(_)) && open(y) || matches!(x, Tok::Ident(_)) && b == "-" && self.before_value(k, k) && had {
                return true;
            }
            if a == ";" || b == ";" {
                return false;
            }
            // `)` before a value, as in `to(x) x * 2`.
            if a == ")" && word(y) {
                return true;
            }
            let kinds = |s: &str| lex(s, Pos { line: 1, col: 1 }, true).map(|v| v.into_iter().map(|t| t.tok).collect::<Vec<_>>());
            let two = [kinds(a), kinds(b)].into_iter().collect::<Result<Vec<_>, _>>();
            return match (kinds(&format!("{a}{b}")), two) {
                (Ok(j), Ok(v)) => j != [&v[0][..v[0].len() - 1], &v[1][..]].concat(),
                _ => !matches!((a, b), ("(" | "[" | "{" | ")" | "]" | "}", _) | (_, ")" | "]" | "}" | "(" | "[" | "{")),
            };
        }
        if apart {
            return had;
        }
        if lone || matches!(a, "(" | "[" | "{" | "." | ".." | "..=") || matches!(b, ")" | "]" | "}" | "," | "." | ".." | "..=" | ";") {
            return false;
        }
        if asked || answer {
            return true;
        }
        if b == ":" || matches!(b, "?" | "??") && !self.t.get(i + 1).is_some_and(|n| begins(&n.tok)) {
            return false;
        }
        true
    }
}

// ---- one piece of a file ----

/// `f` for `to f(...)`, `start`, or `test "name"`.
fn name_of(c: &Chunk) -> String {
    let mut w = c.text.split(|x: char| !(x.is_alphanumeric() || x == '_')).filter(|w| !w.is_empty());
    match w.next().unwrap_or("") {
        "to" | "thing" | "kind" | "const" => w.next().unwrap_or("").into(),
        "test" => c.text.split('"').nth(1).map(|s| format!("test {s}")).unwrap_or_default(),
        "use" => c.text.lines().next().unwrap_or("").trim().into(),
        w => w.into(),
    }
}

struct Piece {
    name: String,
    /// The comment right above, the lines themselves, and what follows them.
    note: String,
    text: String,
    rest: String,
    line: u32,
}

/// The beginning of the file, and its pieces.
fn pieces(src: &str) -> (String, Vec<Piece>) {
    let cs = split(src);
    let first = cs.first().map_or(u32::MAX, |c| c.line);
    let mut head: String = src.split_inclusive('\n').take(first as usize - 1).collect();
    let mut out: Vec<Piece> = vec![];
    for c in cs {
        let ls: Vec<&str> = c.text.split_inclusive('\n').collect();
        let n = ls.iter().rposition(|l| !l.trim().is_empty() && !l.starts_with('#')).map_or(0, |n| n + 1);
        let before = out.last_mut().map_or(&mut head, |p| &mut p.rest);
        let keep = before.split_inclusive('\n').collect::<Vec<_>>();
        let k = keep.iter().rposition(|l| !l.starts_with('#')).map_or(0, |k| k + 1);
        let (rest, note) = (keep[..k].concat(), keep[k..].concat());
        *before = rest;
        out.push(Piece { name: name_of(&c), note, text: ls[..n].concat(), rest: ls[n..].concat(), line: c.line });
    }
    (head, out)
}

/// `kin read FILE`: what is in it. `kin read FILE NAME...`: these pieces.
pub fn read(src: &str, names: &[String]) -> Result<String, String> {
    let src = src.replace('\r', "");
    let (_, ps) = pieces(&src);
    let mut o = String::new();
    if names.is_empty() {
        for p in &ps {
            o += &format!("{} {}\n", p.line, p.text.lines().next().unwrap_or("").trim_end());
        }
        return Ok(o);
    }
    for n in names {
        let v: Vec<&Piece> = ps.iter().filter(|p| p.name == *n || p.name == format!("test {n}")).collect();
        if v.is_empty() {
            return Err(missing(n, &ps));
        }
        for p in v {
            o += &p.note;
            o += p.text.trim_end();
            o.push('\n');
        }
    }
    Ok(o)
}

fn missing(n: &str, ps: &[Piece]) -> String {
    match crate::check::closest(n, ps.iter().map(|p| p.name.as_str())) {
        Some(m) => format!("no `{n}` here; did you mean `{m}`?"),
        None => format!("no `{n}` here"),
    }
}

/// Puts the pieces of `new` in the place of those with the same names, or at the end.
pub fn edit(src: &str, new: &str) -> Result<String, Diag> {
    let new = new.trim_start_matches('\u{feff}').replace('\r', "");
    for c in split(&new) {
        crate::parser::parse_item(&c)?;
    }
    let (mut head, mut ps) = pieces(src);
    let (_, ns) = pieces(&new);
    if ns.is_empty() {
        return Err(Diag::new("E114", Pos { line: 1, col: 1 }, "no function, thing, kind or constant came in").hint("give the whole new function as input"));
    }
    for mut n in ns {
        n.text = format!("{}\n", n.text.trim_end());
        if let Some(p) = ps.iter_mut().find(|p| p.name == n.name) {
            p.text = n.text;
            if !n.note.is_empty() {
                p.note = n.note;
            }
            continue;
        }
        n.rest = String::new();
        // `use` lines stand together at the top.
        if n.text.starts_with("use ") {
            let k = ps.iter().rposition(|p| p.text.starts_with("use ")).map_or(0, |k| k + 1);
            if k > 0 {
                n.rest = std::mem::take(&mut ps[k - 1].rest);
            } else {
                n.rest = "\n".into();
            }
            ps.insert(k, n);
            continue;
        }
        let before = ps.last_mut().map_or(&mut head, |p| {
            p.text = format!("{}\n", p.text.trim_end());
            &mut p.rest
        });
        if !before.is_empty() || !ps.is_empty() {
            let b = ps.last_mut().map_or(&mut head, |p| &mut p.rest);
            *b = format!("{}\n", if b.trim().is_empty() { "" } else { b.trim_end_matches('\n') });
            if b.trim() != "" {
                b.push('\n');
            }
        }
        ps.push(n);
    }
    Ok(head + &ps.iter().map(|p| format!("{}{}{}", p.note, p.text, p.rest)).collect::<String>())
}

/// Takes pieces out of a file.
pub fn cut(src: &str, names: &[String]) -> Result<String, String> {
    let (head, mut ps) = pieces(src);
    for n in names {
        let k = ps.iter().position(|p| p.name == *n).ok_or_else(|| missing(n, &ps))?;
        ps.remove(k);
    }
    Ok(head + &ps.iter().map(|p| format!("{}{}{}", p.note, p.text, p.rest)).collect::<String>())
}
