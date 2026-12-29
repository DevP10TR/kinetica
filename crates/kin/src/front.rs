//! The compiler written in Kinetica (folder `compiler`), as a part of this program:
//! it gets a program as text and gives its errors, or its code. One request and one
//! answer are sections with fields between them.

use crate::names::{BUILTINS, STR_METHODS};
use crate::diag::{Diag, Edit, Pos};
use crate::kir::Program;
use crate::project::Sources;
use std::fmt::Write;
use std::sync::OnceLock;

const SECTION: char = '\u{1}';
pub const FIELD: char = '\u{2}';

/// The functions and the methods of text that the runtime has.
fn tables() -> String {
    let mut o = String::new();
    for (what, all) in [("names", BUILTINS), ("texts", STR_METHODS)] {
        write!(o, "{SECTION}{what}{FIELD}").unwrap();
        all.iter().for_each(|b| write!(o, "{}|{}|{}|{}\n", b.0, b.1, b.2, b.3).unwrap());
    }
    o
}

/// What every request begins with: the names of the language, which only the runtime knows.
fn begin(mode: &str) -> String {
    static NAMES: OnceLock<String> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let mut o = tables();
        write!(o, "{SECTION}library{FIELD}").unwrap();
        for (m, t) in crate::packages::LIBRARY {
            for f in t.lines().filter_map(|l| l.strip_prefix("to ")?.split_once('(')) {
                write!(o, "{} {m}\n", f.0).unwrap();
            }
        }
        o
    });
    let mut o = format!("mode{FIELD}{mode}{names}");
    if matches!(mode, "llvm" | "seed") {
        write!(o, "{SECTION}symbols{FIELD}").unwrap();
        kinrt::symbols().iter().for_each(|s| write!(o, "{} {}\n", s.0, s.1).unwrap());
    }
    if mode == "seed" {
        write!(o, "{SECTION}first{FIELD}{0}{FIELD}{0}", kinrt::OWN).unwrap();
    }
    o
}

/// The letters between sections mean nothing in a program.
fn clean(t: &str) -> std::borrow::Cow<'_, str> {
    if t.contains([SECTION, FIELD]) { t.replace([SECTION, FIELD], " ").into() } else { t.into() }
}

pub fn request(mode: &str, s: &Sources) -> String {
    let mut o = begin(mode);
    for (n, t) in &s.files {
        write!(o, "{SECTION}file{FIELD}{n}{FIELD}{}", clean(t)).unwrap();
    }
    o
}

fn pos(s: &str) -> Pos {
    let n: i64 = s.parse().unwrap_or(0);
    Pos { line: (n >> 32) as u32, col: n as u32 }
}

fn read_diag(f: &[&str]) -> Diag {
    let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
    let edits: Vec<Edit> = f[8..].chunks(3).map(|e| Edit { start: pos(e[0]), end: pos(e[1]), text: e[2].into() }).collect();
    let mut d = Diag::new(crate::guide::code(f[1]), pos(f[2]), f[3]);
    d.cause = some(f[4]);
    d.hint = some(f[5]);
    d.fix = (!edits.is_empty()).then(|| (f[6].to_string(), edits));
    d.pending = f[7] == "true";
    d
}

/// The table of types for the runtime; see `kinrt::set_types`.
pub fn type_bytes<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut b = vec![0; 4];
    let mut count = 0u32;
    for l in lines {
        count += 1;
        let v: Vec<&str> = l.split('\t').collect();
        let int = |i: usize| v.get(i).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        let tag = int(0) as u8;
        b.push(tag);
        let num = |b: &mut Vec<u8>, n: u32| b.extend(n.to_le_bytes());
        let text = |b: &mut Vec<u8>, s: &str| {
            b.extend((s.len() as u32).to_le_bytes());
            b.extend(s.as_bytes());
        };
        match tag {
            5 | 6 => num(&mut b, int(1)),
            8 => {
                num(&mut b, int(1));
                num(&mut b, int(2));
            }
            7 => {
                text(&mut b, v[1]);
                num(&mut b, (v.len() as u32 - 2) / 2);
                for i in (2..v.len()).step_by(2) {
                    text(&mut b, v[i]);
                    num(&mut b, int(i + 1));
                }
            }
            9 => {
                text(&mut b, v[1]);
                let at = b.len();
                let (mut i, mut cases) = (2, 0);
                num(&mut b, 0);
                while i < v.len() {
                    text(&mut b, v[i]);
                    let n = int(i + 1);
                    num(&mut b, n);
                    for k in 0..n as usize {
                        text(&mut b, v[i + 2 + 2 * k]);
                        num(&mut b, int(i + 3 + 2 * k));
                    }
                    i += 2 + 2 * n as usize;
                    cases += 1;
                }
                b[at..at + 4].copy_from_slice(&u32::to_le_bytes(cases));
            }
            11 => {
                num(&mut b, v.len() as u32 - 1);
                (1..v.len()).for_each(|i| num(&mut b, int(i)));
            }
            _ => {}
        }
    }
    b[..4].copy_from_slice(&count.to_le_bytes());
    b
}

#[derive(Default)]
pub struct Answer {
    pub diags: Vec<Diag>,
    /// Errors of the item that is still being written, and whether it could not be read.
    pub open: Vec<Diag>,
    pub unread: bool,
    pub main: bool,
    pub functions: usize,
    pub tests: Vec<String>,
    /// Without an entry; the types are in it.
    pub code: Option<Program>,
    pub ir: String,
    pub types: Vec<String>,
    // For the shell.
    pub defs: Vec<Def>,
    pub uses: bool,
    pub codes: Vec<String>,
    pub vars: Vec<Variable>,
    /// What a tool made, or why it did not.
    pub text: String,
    pub bad: Option<String>,
}
/// A definition in the shell: `sort` is function, thing, kind or const.
#[derive(Clone)]
pub struct Def {
    pub name: String,
    pub sort: String,
    pub line: u32,
    pub text: String,
    pub fresh: bool,
}
/// A variable of the shell. `ty` is its type as the compiler writes it.
#[derive(Clone)]
pub struct Variable {
    pub name: String,
    pub slot: usize,
    pub ty: String,
}

fn read(t: &str) -> Option<Answer> {
    let mut a = Answer::default();
    let mut late = false;
    let mut sections = t.split(SECTION);
    if sections.next() != Some("ok") {
        return None;
    }
    for s in sections {
        let f: Vec<&str> = s.split(FIELD).collect();
        match f[0] {
            "problem" if late => a.open.push(read_diag(&f)),
            "problem" => a.diags.push(read_diag(&f)),
            "open" => late = true,
            "unread" => (late, a.unread) = (true, true),
            "main" => a.main = true,
            "functions" => a.functions = f[1].parse().ok()?,
            "test" => a.tests.push(f[1].into()),
            "code" => a.code = Some(crate::kir::read(f[1])?),
            "llvm" => a.ir = f[1].into(),
            "types" => a.types = f[1].lines().map(String::from).collect(),
            "type" => a.codes.push(f[1].into()),
            "use" => a.uses = true,
            "text" => a.text = f[1].into(),
            "bad" => a.bad = Some(f[1].into()),
            "def" => a.defs.push(Def { name: f[1].into(), sort: f[2].into(), line: f[3].parse().ok()?, text: f[4].into(), fresh: f[5] == "true" }),
            "var" => a.vars.push(Variable { name: f[1].into(), slot: f[2].parse().ok()?, ty: f[3].into() }),
            _ => return None,
        }
    }
    if let Some(c) = &mut a.code {
        c.types = type_bytes(a.types.iter().map(|s| s.as_str()));
    }
    Some(a)
}

// ---- the compiler in Kinetica ----

/// Its code, made by itself: `kin parts seed compiler/kin.seed`.
const SEED: &[u8] = include_bytes!("../../../compiler/kin.seed");

unsafe extern "system" {
    fn VirtualAlloc(at: *mut u8, size: usize, how: u32, access: u32) -> *mut u8;
    fn VirtualProtect(at: *mut u8, size: usize, access: u32, old: *mut u32) -> i32;
}

/// Puts the code into memory and gives the address of its start.
fn load(seed: &[u8]) -> Option<usize> {
    let f = |i: usize| Some(u32::from_le_bytes(seed.get(4 * i..4 * i + 4)?.try_into().ok()?) as usize);
    let (entry, types, names, data, imports) = (f(0)?, seed.get(f(1)?..f(1)? + f(2)?)?, seed.get(f(3)?..f(3)? + f(4)?)?, f(5)?, f(6)?);
    let mut table = vec![];
    let syms: std::collections::HashMap<&str, usize> = kinrt::symbols().into_iter().map(|s| (s.0, s.2)).collect();
    for n in std::str::from_utf8(names).ok()?.split('\n').skip(1).filter(|n| !n.is_empty()) {
        table.push(kinrt::plain_symbol(n).or_else(|| syms.get(n.strip_prefix("rt_")?).copied())?);
    }
    if table.len() != imports || data < seed.len() {
        return None;
    }
    let base = unsafe {
        let base = VirtualAlloc(std::ptr::null_mut(), data + 8 * imports.max(1), 0x3000, 0x04);
        if base.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(seed.as_ptr(), base, seed.len());
        std::ptr::copy_nonoverlapping(table.as_ptr(), base.add(data).cast(), table.len());
        let mut old = 0;
        // From now on the code can run, but nothing can change it.
        if VirtualProtect(base, data, 0x20, &mut old) == 0 {
            return None;
        }
        base as usize
    };
    kinrt::set_own_types(types);
    Some(base + entry)
}

/// Where its code starts.
fn code() -> Result<usize, String> {
    static CODE: OnceLock<Option<usize>> = OnceLock::new();
    CODE.get_or_init(|| load(SEED)).ok_or("the compiler in this file is damaged".into())
}

/// Asks the compiler. An error is a mistake in the compiler, never in the program.
pub fn ask(request: String) -> Result<Answer, String> {
    let t = kinrt::host::ask(request, code()?)?;
    read(&t).ok_or("the answer of the compiler cannot be read".into())
}

/// Runs a command of the folder `commands`: it writes to the screen itself and gives an answer
/// for this program. `data` are more sections, with the letters between their fields.
pub fn command(name: &str, words: &[&str], data: &str) -> String {
    let mut r = format!("command{FIELD}{name}");
    words.iter().for_each(|w| write!(r, "{FIELD}{}", clean(w)).unwrap());
    r += data;
    let a = code().and_then(|c| kinrt::host::ask(r, c));
    kinrt::flush();
    a.unwrap_or_else(|e| crate::die(&format!("`{name}` stopped: {e}\nthis is a mistake in Kinetica")))
}
/// Texts with names, for `command`.
pub fn sections(what: &str, all: &[(&str, &str)]) -> String {
    all.iter().map(|(n, t)| format!("{SECTION}{what}{FIELD}{n}{FIELD}{}", t.replace('\r', ""))).collect()
}
/// What the help is made of: the guide, the errors, the library and the names of the language.
pub fn guide() -> &'static str {
    static GUIDE: OnceLock<String> = OnceLock::new();
    GUIDE.get_or_init(|| {
        let mut o = tables();
        o += &sections("topic", crate::guide::TOPICS);
        o += &sections("module", crate::packages::LIBRARY);
        write!(o, "{SECTION}errors{FIELD}{}", crate::guide::ERRORS.replace('\r', "")).unwrap();
        o
    })
}

/// The same; without an answer nothing can go on.
fn sure(request: String) -> Answer {
    ask(request).unwrap_or_else(|e| crate::die(&format!("the compiler stopped: {e}\nplease keep this program, it shows a mistake in Kinetica")))
}
fn with_missing(mut a: Answer, s: &Sources) -> Answer {
    a.diags.extend(s.missing.clone());
    a.diags.sort_by_key(|d| d.pos);
    a
}

/// Checks a program, and for `code`, `test` and `llvm` translates it too.
pub fn check(mode: &str, s: &Sources) -> Answer {
    with_missing(sure(request(mode, s)), s)
}

/// The same for a text that is still being written: `line` is where its last item begins.
pub fn check_open(s: &Sources, line: u32, text: &str) -> Answer {
    let mut r = request("check", s);
    write!(r, "{SECTION}open{FIELD}{line}{FIELD}{}", clean(text)).unwrap();
    with_missing(sure(r), s)
}

/// Why a tool for the text of a program gave nothing.
pub enum Refused {
    Error(Diag),
    Words(String),
}
/// The tools of `compiler/form.kin`: `short`, `nice`, `read`, `edit`, `cut`, `convert`, `page`, `moved`.
pub fn tool(mode: &str, src: &str, wanted: &[&str]) -> Result<String, Refused> {
    if std::iter::once(&src).chain(wanted).any(|t| t.contains([SECTION, FIELD])) {
        return Err(Refused::Words("this text has letters that no program can have (1 or 2)".into()));
    }
    let mut r = format!("mode{FIELD}{mode}{SECTION}source{FIELD}{src}");
    wanted.iter().for_each(|w| write!(r, "{SECTION}wanted{FIELD}{w}").unwrap());
    let a = sure(r);
    match (a.diags.into_iter().next(), a.bad) {
        (Some(d), _) => Err(Refused::Error(d)),
        (_, Some(e)) => Err(Refused::Words(e)),
        _ => Ok(a.text),
    }
}

/// Makes the seed from `compiler/seed.kin`.
pub fn seed(s: &Sources) -> Result<Vec<u8>, String> {
    let a = check("seed", s);
    if let Some(d) = a.diags.first() {
        return Err(d.render(&s.names(), None));
    }
    let types = type_bytes(a.types.iter().map(|s| s.as_str()));
    Ok(crate::link::image(&crate::llvm::object(&a.ir)?, &types, "", 0, 4096)?.0)
}

// ---- the shell ----

fn defs(o: &mut String, defs: &[Def]) {
    for d in defs {
        write!(o, "{SECTION}def{FIELD}{}{FIELD}{}", d.line, d.text).unwrap();
    }
}
/// Adds definitions to those that the shell has.
pub fn define(have: &[Def], src: &str) -> Result<Answer, String> {
    let mut r = begin("define");
    defs(&mut r, have);
    write!(r, "{SECTION}source{FIELD}{}", clean(src)).unwrap();
    ask(r)
}
/// Translates one entry of the shell. `first` is the number of the first type in `types`.
pub fn entry(have: &[Def], vars: &[Variable], slot: usize, globals: i64, first: usize, types: &[String], src: &str) -> Result<Answer, String> {
    let mut r = begin("entry");
    defs(&mut r, have);
    for v in vars {
        write!(r, "{SECTION}var{FIELD}{}{FIELD}{}{FIELD}{}", v.name, v.slot, v.ty).unwrap();
    }
    write!(r, "{SECTION}slot{FIELD}{slot}{SECTION}globals{FIELD}{globals}{SECTION}first{FIELD}{first}{FIELD}0").unwrap();
    types.iter().for_each(|t| write!(r, "{SECTION}type{FIELD}{t}").unwrap());
    write!(r, "{SECTION}source{FIELD}{}", clean(src)).unwrap();
    ask(r)
}
