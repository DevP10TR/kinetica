//! The first version of the language used words of Python and Rust. One error names the old words
//! in a function, and its fix changes all of them; `kin convert` does the same for whole files.

use crate::diag::{Diag, Edit, Pos, apply_edits};
use crate::lexer::{Part, Tok, Token, lex};
use crate::parser::split;

const TYPES: &[(&str, &str)] = &[("i64", "int"), ("u64", "uint"), ("f64", "num"), ("str", "text"), ("bool", "flag"), ("parse_i64", "parse_int"), ("parse_f64", "parse_num")];
/// Four pairs of modes did nearly the same; each pair is one now. Most functions kept their names.
const MODES: &[(&str, &str)] = &[("scene", "world"), ("window", "draw"), ("page", "web"), ("screen", "shell")];
const MOVED: &[(&str, &str)] = &[
    ("window.close", "draw.quit"), ("page.save", "web.keep"), ("page.saved", "web.kept"), ("web.save", "web.download"),
    ("web.json", "web.send_json"), ("screen.open", "shell.grid"), ("screen.key", "shell.next_key"), ("screen.text", "shell.put"),
    ("screen.window", "shell.frame"), ("screen.table", "shell.cells"), ("screen.progress", "shell.bar"), ("screen.picture", "shell.paint"),
    // Drawing by places was a part of `kui` for a short time.
    ("kui.grid", "shell.grid"), ("kui.next_key", "shell.next_key"), ("kui.put", "shell.put"), ("kui.fill", "shell.fill"), ("kui.frame", "shell.frame"), ("kui.cells", "shell.cells"), ("kui.bar", "shell.bar"), ("kui.edit", "shell.edit"), ("kui.paint", "shell.paint"), ("kui.icon", "shell.icon"), ("kui.row_at", "shell.row_at"),
];
/// These names mean parts of a page now; in a loop with `web.next` they were answers.
const ANSWERS: &[(&str, &str)] = &[("web.html", "web.send"), ("web.text", "web.send_text"), ("web.file", "web.send_file")];

/// After `kui.grid` these belong to `shell` too.
const BOTH: &[&str] = &["show", "close", "width", "height", "ease", "spinner", "clicked", "mouse_x", "mouse_y"];

/// What is known about the whole piece: its own names, and whether it answers requests.
#[derive(Default)]
struct Around {
    names: Vec<String>,
    answers: bool,
    grid: bool,
}
impl Around {
    fn of(t: &[Token]) -> Around {
        let op = |i: usize, o: &str| matches!(t.get(i).map(|t| &t.tok), Some(Tok::Op(x)) if *x == o);
        let mut a = Around::default();
        for (i, k) in t.iter().enumerate() {
            let Tok::Ident(n) = &k.tok else { continue };
            if op(i + 1, ".") {
                a.answers |= n == "web" && matches!(t.get(i + 2).map(|t| &t.tok), Some(Tok::Ident(n)) if n == "next");
                a.grid |= n == "kui" && matches!(t.get(i + 2).map(|t| &t.tok), Some(Tok::Ident(x)) if x == "grid") || n == "screen" && matches!(t.get(i + 2).map(|t| &t.tok), Some(Tok::Ident(x)) if x == "open");
            } else if (n == "kui" || MODES.iter().any(|m| m.0 == n)) && !(i > 0 && op(i - 1, ".")) {
                a.names.push(n.clone());
            }
        }
        a
    }
    fn moved(&self, module: &str, name: &str) -> Option<String> {
        if self.names.iter().any(|n| n == module) {
            return None;
        }
        let full = format!("{module}.{name}");
        let find = |t: &[(&str, &str)]| t.iter().find(|m| m.0 == full).map(|m| m.1.to_string());
        find(MOVED).or_else(|| (self.grid && module == "kui" && BOTH.contains(&name)).then(|| format!("shell.{name}"))).or_else(|| find(ANSWERS).filter(|_| self.answers)).or_else(|| MODES.iter().find(|m| m.0 == module).map(|m| format!("{}.{name}", m.1)))
    }
}

/// The present name of a function of a mode: `window.open` is `draw.open`.
pub fn moved(full: &str) -> Option<String> {
    let (m, n) = full.split_once('.')?;
    Around::default().moved(m, n)
}

type Changed = (String, String, Edit);

fn edits(t: &[Token], a: &Around, v: &mut Vec<Changed>) {
    let op = |i: usize, o: &str| matches!(t.get(i).map(|t| &t.tok), Some(Tok::Op(x)) if *x == o);
    let close = |from: usize| {
        let mut n = 0;
        (from..t.len()).find(|i| {
            n += matches!(t[*i].tok, Tok::Op("(" | "[" | "{")) as i32 - matches!(t[*i].tok, Tok::Op(")" | "]" | "}")) as i32;
            n == 0
        })
    };
    for (i, k) in t.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| &t[i].tok);
        let first = matches!(before, None | Some(Tok::Newline | Tok::Indent | Tok::Dedent));
        let mut put = |old: &str, new: &str, start, end, text: &str| v.push((old.into(), new.into(), Edit { start, end, text: text.into() }));
        match &t[i].tok {
            Tok::Kw("fn") if matches!(&t[i + 1].tok, Tok::Ident(n) if n == "main") && op(i + 2, "(") && op(i + 3, ")") => put("fn main()", "start", k.pos, t[i + 3].end, "start"),
            Tok::Kw("fn") => put("fn", "to", k.pos, k.end, "to"),
            Tok::Kw("return") => put("return", "give", k.pos, k.end, "give"),
            Tok::Kw("for") => put("for", "each", k.pos, k.end, "each"),
            Tok::Kw("struct") => put("struct", "thing", k.pos, k.end, "thing"),
            Tok::Ident(n) if n == "enum" && first && matches!(t[i + 1].tok, Tok::Ident(_)) => put("enum", "kind", k.pos, k.end, "kind"),
            Tok::Ident(n) if n == "import" && first && !op(i + 1, "=") => put("import", "use", k.pos, k.end, "use"),
            Tok::Ident(_) if matches!(before, Some(Tok::Op("."))) => {}
            Tok::Ident(n) if (n == "print" || n == "input") && op(i + 1, "(") => {
                let (old, new) = if n == "print" { ("print", "say") } else { ("input", "ask") };
                let place = if n == "print" { first } else { matches!(before, Some(Tok::Op("="))) };
                let z = close(i + 1).unwrap_or(t.len() - 1);
                let line = matches!(t.get(z + 1).map(|t| &t.tok), Some(Tok::Newline)) && t[z].pos.line == k.pos.line;
                if place && line && z > i + 2 {
                    // The space keeps `say -1` and `say [1]` apart from a name.
                    put(old, new, k.pos, t[i + 1].end, &format!("{new} "));
                    put(old, new, t[z].pos, t[z].end, "");
                } else if place && line && n == "print" {
                    put(old, new, k.pos, t[z].end, "say \"\"");
                } else {
                    put(old, new, k.pos, k.end, new);
                }
            }
            Tok::Ident(n) if n == "print" && first && matches!(t[i + 1].tok, Tok::Str(_) | Tok::Ident(_) | Tok::Int(_)) => put("print", "say", k.pos, k.end, "say"),
            Tok::Ident(m) if op(i + 1, ".") && op(i + 3, "(") => {
                if let Tok::Ident(n) = &t[i + 2].tok
                    && let Some(new) = a.moved(m, n)
                {
                    put(&format!("{m}.{n}"), &new, k.pos, t[i + 2].end, &new);
                }
            }
            Tok::Ident(n) => {
                if let Some((old, new)) = TYPES.iter().find(|x| x.0 == n) {
                    put(old, new, k.pos, k.end, new);
                }
            }
            Tok::Str(parts) => {
                for p in parts {
                    if let Part::Code(src, at, _) = p
                        && let Ok(t) = lex(src, *at, true)
                    {
                        edits(&t, a, v);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The error for old words in one piece of code.
pub fn check(t: &[Token]) -> Result<(), Diag> {
    let mut v = vec![];
    edits(t, &Around::of(t), &mut v);
    let Some((old, new, e)) = v.first() else { return Ok(()) };
    let mut words: Vec<String> = vec![];
    for (o, n, _) in &v {
        let w = format!("{o} -> {n}");
        if !words.contains(&w) {
            words.push(w);
        }
    }
    let d = Diag::new("E125", e.start, format!("`{old}` is written `{new}`"));
    Err(d.fix(words.join(", "), v.iter().map(|x| x.2.clone()).collect()))
}

/// Code with the old words replaced; what cannot be read stays as it is.
pub fn convert(src: &str) -> String {
    let mut all = vec![];
    let pieces: Vec<_> = split(src).into_iter().filter_map(|c| lex(&c.text, Pos { line: c.line, col: 1 }, false).ok()).collect();
    // A function without the loop can still answer.
    let (answers, grid) = (pieces.iter().any(|t| Around::of(t).answers), pieces.iter().any(|t| Around::of(t).grid));
    for t in pieces {
        edits(&t, &Around { answers, grid, ..Around::of(&t) }, &mut all);
    }
    apply_edits(src, &all.into_iter().map(|x| x.2).collect::<Vec<_>>())
}

/// The same for the code in a text with ```kin blocks.
pub fn convert_page(src: &str) -> String {
    let mut out = String::new();
    let mut code: Option<String> = None;
    for l in src.split_inclusive('\n') {
        match &mut code {
            Some(c) if l.starts_with("```") => {
                out += &convert(c);
                out += l;
                code = None;
            }
            Some(c) => *c += l,
            None => {
                out += l;
                code = (l.trim_end() == "```kin").then(String::new);
            }
        }
    }
    out + &code.unwrap_or_default()
}
