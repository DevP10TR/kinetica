//! Colors of code: which letters of a line are keywords, texts, comments and so on.

pub const PLAIN: u8 = 0;
pub const WORD: u8 = 1;
pub const TEXT: u8 = 2;
pub const NOTE: u8 = 3;
pub const DIGIT: u8 = 4;
pub const CALL: u8 = 5;
pub const TYPE: u8 = 6;
pub const PLUS: u8 = 7;
pub const MINUS: u8 = 8;

pub struct Lang {
    words: &'static str,
    types: &'static str,
    note: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static str,
    /// `"""` texts over many lines.
    triple: bool,
    /// After these a line begins a block, so the next line goes inward.
    pub opens: &'static str,
}
const C_LIKE: Lang = Lang { words: "", types: "", note: &["//"], block: Some(("/*", "*/")), quotes: "\"'", triple: false, opens: "{([" };
const HASH: Lang = Lang { words: "", types: "", note: &["#"], block: None, quotes: "\"'", triple: false, opens: "{([" };
static LANGS: &[(&str, Lang)] = &[
    ("kin kinetica", Lang { words: "start to give say ask each in repeat while if else match thing kind const use and or not true false none let break continue test expect mut animate over", types: "int uint num text flag", quotes: "\"", triple: true, opens: "", ..HASH }),
    ("py python pyw", Lang { words: "def class return if elif else for while in import from as with try except finally raise pass break continue and or not is None True False lambda yield global nonlocal assert del async await match case self", types: "int str float bool list dict set tuple bytes", triple: true, opens: ":{([", ..HASH }),
    ("rs rust", Lang { words: "fn let mut pub struct enum impl trait for in while loop if else match return use mod crate self super const static ref move async await where as unsafe extern dyn type break continue true false", types: "i8 i16 i32 i64 u8 u16 u32 u64 usize isize f32 f64 bool char str String Vec Option Result Box Self", quotes: "\"", ..C_LIKE }),
    ("js jsx ts tsx javascript typescript mjs", Lang { words: "function const let var return if else for while do switch case break continue new class extends super this import export from default async await try catch finally throw typeof instanceof in of null undefined true false interface type enum implements", types: "string number boolean any void Promise Array Object", quotes: "\"'`", ..C_LIKE }),
    ("c h cpp hpp cc cs java go php swift kt dart", Lang { words: "if else for while do switch case break continue return struct class enum union typedef static const void public private protected new delete this using namespace template typename virtual override import package func var let type interface map range go defer chan select null nullptr nil true false try catch finally throw throws extends implements final abstract function echo fun val when", types: "int long short char float double bool boolean string String byte uint size_t auto unsigned signed", ..C_LIKE }),
    ("json", Lang { words: "true false null", quotes: "\"", ..C_LIKE }),
    ("css scss less", Lang { words: "important media import from to keyframes", ..C_LIKE }),
    ("toml yaml yml ini cfg conf env", Lang { words: "true false yes no on off null", ..HASH }),
    ("sh bash zsh", Lang { words: "if then else elif fi for in do done while case esac function return export local echo cd exit set source", ..HASH }),
    ("ps1 psm1 powershell", Lang { words: "if else elseif foreach for while do function return param try catch finally switch throw break continue in", block: Some(("<#", "#>")), ..HASH }),
    ("bat cmd", Lang { words: "echo set if else for in do goto call exit rem off on not exist setlocal endlocal pause start cd", note: &["::", "rem ", "REM "], quotes: "\"", ..HASH }),
    ("sql", Lang { words: "select from where insert into values update set delete create table drop alter index join left right inner outer on group by order having limit as and or not null primary key unique distinct SELECT FROM WHERE INSERT INTO VALUES UPDATE SET DELETE CREATE TABLE DROP ALTER INDEX JOIN LEFT RIGHT INNER OUTER ON GROUP BY ORDER HAVING LIMIT AS AND OR NOT NULL PRIMARY KEY UNIQUE DISTINCT", types: "int integer text real blob varchar date INT INTEGER TEXT REAL BLOB VARCHAR DATE", note: &["--"], ..C_LIKE }),
    ("lua", Lang { words: "function local if then else elseif end for while do repeat until return break in and or not nil true false", note: &["--"], ..HASH }),
    ("rb ruby", Lang { words: "def class module end if elsif else unless while until do return yield begin rescue ensure require include attr_accessor nil true false and or not self puts then case when", ..HASH }),
    ("html htm xml svg vue", Lang { words: "", note: &[], block: Some(("<!--", "-->")), ..C_LIKE }),
];
/// The language of a file or a name such as `python`.
pub fn lang(name: &str) -> Option<&'static Lang> {
    let n = name.rsplit(['.', '/', '\\']).next().unwrap_or("").to_lowercase();
    LANGS.iter().find(|l| l.0.split(' ').any(|x| x == n)).map(|l| &l.1)
}
/// What begins a comment.
pub fn note(name: &str) -> &'static str {
    lang(name).and_then(|l| l.note.first().copied()).unwrap_or("#")
}
/// All words of a language, for suggestions.
pub fn words(name: &str) -> Vec<&'static str> {
    lang(name).map_or(vec![], |l| l.words.split(' ').chain(l.types.split(' ')).filter(|w| w.len() > 2).collect())
}

/// The kind of every letter of a line, and what is still open at its end:
/// 0 nothing, 1 a comment, 2 a text of many lines.
pub fn line(l: &[char], open: u8, name: &str) -> (Vec<u8>, u8) {
    let mut k = vec![PLAIN; l.len()];
    let ext = name.rsplit(['.', '/', '\\']).next().unwrap_or("").to_lowercase();
    if ext == "diff" || ext == "patch" {
        let f = match l.first() { Some('+') => PLUS, Some('-') => MINUS, Some('@') => TYPE, _ => PLAIN };
        k.fill(f);
        return (k, 0);
    }
    if ext == "md" || ext == "markdown" {
        let block = l.starts_with(&['`', '`', '`']);
        if block || open == 1 {
            k.fill(TEXT);
            return (k, if block { 1 - open.min(1) } else { 1 });
        }
        if l.first() == Some(&'#') {
            k.fill(WORD);
        }
        let mut i = 0;
        while i < l.len() {
            if l[i] == '`' && let Some(n) = l[i + 1..].iter().position(|c| *c == '`') {
                k[i..i + n + 2].fill(TEXT);
                i += n + 2;
            } else if l[i..].starts_with(&['*', '*']) && let Some(n) = l[i + 2..].windows(2).position(|c| c == ['*', '*']) {
                k[i..i + n + 4].fill(CALL);
                i += n + 4;
            } else {
                i += 1;
            }
        }
        return (k, 0);
    }
    let Some(g) = lang(name) else { return (k, 0) };
    let has = |i: usize, t: &str| t.chars().enumerate().all(|(n, c)| l.get(i + n) == Some(&c));
    let tags = g.note.is_empty();
    let mut open = open;
    let mut i = 0;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    while i < l.len() {
        if open > 0 {
            let end = if open == 1 { g.block.map_or("", |b| b.1) } else { "\"\"\"" };
            let kind = if open == 1 { NOTE } else { TEXT };
            if has(i, end) {
                let n = end.len();
                k[i..i + n].fill(kind);
                i += n;
                open = 0;
            } else {
                k[i] = kind;
                i += 1;
            }
            continue;
        }
        if let Some((b, _)) = g.block && has(i, b) {
            open = 1;
            k[i..i + b.len()].fill(NOTE);
            i += b.len();
            continue;
        }
        if g.triple && has(i, "\"\"\"") {
            open = 2;
            k[i..i + 3].fill(TEXT);
            i += 3;
            continue;
        }
        if g.note.iter().any(|n| has(i, n)) && (i == 0 || g.note[0] != "#" || !word(l[i - 1])) {
            k[i..].fill(NOTE);
            break;
        }
        let c = l[i];
        if g.quotes.contains(c) {
            let from = i;
            i += 1;
            while i < l.len() && l[i] != c {
                i += if l[i] == '\\' { 2 } else { 1 };
            }
            i = (i + 1).min(l.len());
            k[from..i].fill(TEXT);
            // The name of a field in JSON.
            if ext == "json" && l[i..].iter().find(|c| **c != ' ') == Some(&':') {
                k[from..i].fill(CALL);
            }
            continue;
        }
        if c.is_ascii_digit() {
            let from = i;
            while i < l.len() && (word(l[i]) || l[i] == '.' && l.get(i + 1).is_some_and(|c| c.is_ascii_digit())) {
                i += 1;
            }
            k[from..i].fill(DIGIT);
            continue;
        }
        if word(c) {
            let from = i;
            while i < l.len() && (word(l[i]) || tags && l[i] == '-') {
                i += 1;
            }
            let w: String = l[from..i].iter().collect();
            let before = from.checked_sub(1).map(|i| l[i]);
            k[from..i].fill(if tags {
                if matches!(before, Some('<' | '/')) { WORD } else if l.get(i) == Some(&'=') { TYPE } else { PLAIN }
            } else if before != Some('.') && g.words.split(' ').any(|x| x == w) {
                WORD
            } else if g.types.split(' ').any(|x| x == w) && (ext != "kin" || l[..from].iter().rev().find(|c| **c != ' ').is_some_and(|c| ":>[{,(".contains(*c))) || c.is_uppercase() && w.chars().any(|c| c.is_lowercase()) {
                TYPE
            } else if l.get(i) == Some(&'(') {
                CALL
            } else {
                PLAIN
            });
            continue;
        }
        i += 1;
    }
    (k, open)
}
