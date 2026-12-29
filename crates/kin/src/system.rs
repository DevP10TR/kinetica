//! The shell as a full command line: which lines are commands, and how to run them.

use crate::words::{self, WORDS};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Commands of `kin` that need no `kin` in front.
pub const OWN: &[&str] = &["run", "debug", "check", "fix", "build", "live", "learn", "explain", "into", "install", "update", "version", "doc", "test", "short", "nice"];
const KEYWORDS: &[&str] = &["to", "thing", "kind", "use", "each", "repeat", "say", "give", "fn", "struct", "enum", "match", "const", "import", "if", "else", "while", "for", "return", "break", "continue", "not", "true", "false", "none", "animate", "print", "let", "def", "class"];
/// What `cmd` knows without a program.
const CMD: &[&str] = &[
    "assoc", "call", "chcp", "copy", "date", "del", "dir", "echo", "erase", "ftype", "md", "mkdir", "mklink", "move", "path", "pause", "popd", "pushd", "rd", "rem", "ren", "rename", "rmdir", "set",
    "start", "time", "title", "type", "ver", "verify", "vol",
];
/// Short names of PowerShell, used when there is no program with that name.
const PS: &[&str] = &["ls", "cat", "rm", "cp", "mv", "ps", "kill", "pwd", "touch", "man", "history", "gc", "gci", "ii", "iwr", "irm", "iex", "sls", "gps", "gsv", "select", "sort", "measure", "tee", "wget", "curl", "echo", "sleep"];
const VERBS: &[&str] = &[
    "get", "set", "new", "remove", "start", "stop", "restart", "write", "read", "select", "out", "import", "export", "invoke", "test", "add", "clear", "copy", "move", "rename", "convertto", "convertfrom",
    "format", "where", "foreach", "sort", "measure", "resolve", "split", "join", "expand", "compress", "enable", "disable", "install", "uninstall", "find", "update", "save", "show", "wait", "enter", "exit",
    "register", "unregister", "unblock", "push", "pop", "compare", "group", "tee", "suspend", "resume",
];

#[derive(Debug, PartialEq)]
pub enum Kind {
    /// Kinetica code.
    Code,
    /// A `kin` command without `kin`.
    Own,
    Cd,
    /// One of our short commands.
    Word,
    /// A program or a command of `cmd`; the program, if there is one.
    Cmd(Option<PathBuf>),
    PowerShell,
    /// Our commands with `|`, `>` or `&` between them.
    Pipe,
    Unknown,
}

/// The first word of a line and the rest. A quoted path is one word.
pub fn first(line: &str) -> (&str, &str) {
    if let Some(r) = line.strip_prefix('"')
        && let Some(i) = r.find('"')
    {
        return (&r[..i], &r[i + 1..]);
    }
    let i = line.find([' ', '\t', '|', '<', '>', '&']).unwrap_or(line.len());
    line.split_at(i)
}

fn is_code(line: &str, is_name: &dyn Fn(&str) -> bool) -> bool {
    let n = line.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(line.len());
    let (name, after) = line.split_at(n);
    let next = after.trim_start().split_whitespace().next().unwrap_or("");
    let operator = ["=", "+=", "-=", "*=", "/=", "%=", "==", "!=", "<=", ">=", "+", "*", "/", "%", "and", "or", "??"].contains(&next);
    KEYWORDS.contains(&name) || is_name(name) || !name.is_empty() && (after.starts_with(['(', '[', '=', '+']) || operator) || after.starts_with(": ")
}

/// Places of `| < > &` outside of quotation marks.
pub fn joints(line: &str) -> Vec<usize> {
    let mut quote = false;
    line.char_indices()
        .filter(|(_, c)| {
            quote ^= *c == '"';
            !quote && ['|', '<', '>', '&'].contains(c)
        })
        .map(|x| x.0)
        .collect()
}

/// A line where our words work together with others: `show | findstr kin`.
fn joined(line: &str) -> Option<String> {
    let v = joints(line);
    let me = std::env::current_exe().ok()?;
    let mut s = String::new();
    let mut from = 0;
    for to in v.iter().copied().chain([line.len()]) {
        let part = &line[from..to];
        let t = part.trim_start_matches(['|', '&', ' ', '\t']);
        s += &part[..part.len() - t.len()];
        if WORDS.contains(&first(t).0) && !part.starts_with(['<', '>']) && words::ours(t) {
            s += &format!("\"{}\" word ", me.display());
        }
        s += t;
        from = to;
    }
    (!v.is_empty()).then_some(s)
}

/// Things that only PowerShell says.
fn is_power_shell(line: &str) -> bool {
    let word = line.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
    let brace = line.contains('{');
    ["function", "foreach", "switch", "try", "filter", "param"].contains(&word) && brace
        || ["if", "while", "for", "do"].contains(&word) && brace && line[word.len()..].trim_start().starts_with(['(', '{'])
        || line.starts_with('[') && line.contains("]::")
        || line.starts_with("@(") || line.starts_with("@{")
}

/// Brackets that are still open, so that more lines follow.
pub fn open_brackets(line: &str) -> bool {
    let (mut n, mut quote) = (0, None);
    for c in line.chars() {
        match (quote, c) {
            (Some(q), _) if q == c => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '{' | '(') => n += 1,
            (None, '}' | ')') => n -= 1,
            _ => {}
        }
    }
    n > 0
}

pub fn kind(line: &str, is_name: &dyn Fn(&str) -> bool) -> Kind {
    let line = line.trim();
    let n = line.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(line.len());
    let (name, after) = line.split_at(n);
    let next = after.trim_start().split_whitespace().next().unwrap_or("");
    if is_power_shell(line) {
        return Kind::PowerShell;
    }
    if is_code(line, is_name) {
        return Kind::Code;
    }
    let (word, _) = first(line);
    if WORDS.contains(&word) && words::ours(line) {
        // With other commands around it, `cmd` puts them together.
        return if joined(line).is_some() { Kind::Cmd(None) } else { Kind::Word };
    }
    let low = word.to_lowercase();
    if ["cd", "chdir", "cd..", "cd\\", "cd/", "..", "~"].contains(&low.as_str()) || low.len() == 2 && low.ends_with(':') {
        return Kind::Cd;
    }
    if OWN.contains(&word) || word == "kin" || crate::is_program(word) && Path::new(word).is_file() {
        return Kind::Own;
    }
    if CMD.contains(&low.as_str()) {
        return Kind::Cmd(None);
    }
    if word.parse::<f64>().is_err()
        && let Some(p) = program(word)
    {
        return Kind::Cmd(Some(p));
    }
    let cmdlet = low.split_once('-').is_some_and(|(v, n)| VERBS.contains(&v) && n.chars().all(char::is_alphanumeric) && !n.is_empty());
    if cmdlet || PS.contains(&low.as_str()) || line.starts_with(['$', '&']) {
        return Kind::PowerShell;
    }
    let path = word.contains('\\') || word.starts_with("./") || word.starts_with("../");
    let words = !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && !next.is_empty() && after.starts_with([' ', '-', '.']) && !after.starts_with(". ") && !next.starts_with(['<', '>']);
    if !line.starts_with(['"', '[', '(', '{']) && (path || words && next != "-") {
        // `x.len()` with an unknown `x` is still code.
        return if after.starts_with('.') && after.contains('(') { Kind::Code } else { Kind::Unknown };
    }
    if after.trim().is_empty() && !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) {
        return Kind::Unknown;
    }
    // `1..5 | % { $_ * 2 }`: code has no `|`.
    if joints(line).iter().any(|i| line[*i..].starts_with('|')) { Kind::PowerShell } else { Kind::Code }
}

/// The same for the shell that a person uses: it knows our own commands and links, and none of Windows.
pub fn own_kind(line: &str, is_name: &dyn Fn(&str) -> bool) -> Kind {
    let line = line.trim();
    if is_code(line, is_name) || line.starts_with("$ ") {
        return Kind::Code;
    }
    let (word, _) = first(line);
    if WORDS.contains(&word) || crate::tools::WORDS.contains(&word) {
        return if joints(line).is_empty() { Kind::Word } else { Kind::Pipe };
    }
    let low = word.to_lowercase();
    if ["..", "~"].contains(&low.as_str()) || low.len() == 2 && low.ends_with(':') {
        return Kind::Cd;
    }
    if OWN.contains(&word) || word == "kin" || crate::is_program(word) && Path::new(word).is_file() {
        return if joints(line).is_empty() { Kind::Own } else { Kind::Pipe };
    }
    // A program that is named with its folder.
    if word.contains(['\\', '/'])
        && let Some(p) = program(word)
    {
        return if joints(line).is_empty() { Kind::Cmd(Some(p)) } else { Kind::Pipe };
    }
    match kind(line, is_name) {
        Kind::Code => Kind::Code,
        _ => Kind::Unknown,
    }
}

/// `git log | find fix > a.txt`: every command in it is ours or a link. Err: the word that nobody knows.
pub fn pipe(line: &str) -> Result<i32, String> {
    let v = joints(line);
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let me = me.display();
    let mut s = String::new();
    let mut from = 0;
    for to in v.iter().copied().chain([line.len()]) {
        let part = &line[from..to];
        let t = part.trim_start_matches(['|', '&', ' ', '\t']);
        let sign = &part[..part.len() - t.len()];
        s += sign;
        from = to;
        if part.starts_with(['<', '>']) || t.trim().is_empty() {
            s += t;
            continue;
        }
        let (word, rest) = first(t);
        if let Some(l) = crate::links::find(t) {
            s += &match l {
                crate::links::Run::File(p, rest) if p.extension().is_some_and(|e| e == "kin") => format!("\"{me}\" run \"{}\"{rest}", p.display()),
                crate::links::Run::File(p, rest) => format!("\"{}\"{rest}", p.display()),
                crate::links::Run::Line(l) => l,
            };
        } else if WORDS.contains(&word) || crate::tools::WORDS.contains(&word) {
            let input = sign.trim() == "|";
            s += &format!("\"{me}\" word {word}{}{rest}", if input && word == "find" { " -in" } else { "" });
        } else if word == "kin" {
            s += &format!("\"{me}\"{rest}");
        } else if OWN.contains(&word) {
            s += &format!("\"{me}\" {t}");
        } else if word.contains(['\\', '/']) && program(word).is_some() {
            s += &format!("\"{}\"{rest}", word.replace('/', "\\"));
        } else {
            return Err(word.into());
        }
    }
    let mut c = Command::new(std::env::var_os("ComSpec").unwrap_or("cmd.exe".into()));
    c.env("KIN_SHELL", "1");
    Ok(finish(raw(&mut c, &format!("/D /S /C \"{s}\""))))
}

/// What to say about a command that nobody knows.
pub fn unknown(word: &str, names: impl Iterator<Item = String>) -> String {
    if let Some(h) = crate::tools::habit(word) {
        return format!("no command `{word}`; here it is `{h}`");
    }
    if !word.contains(['\\', '/']) && program(word).is_some() {
        return format!("`{word}` is not added here; type: link {word}");
    }
    let mut v: Vec<String> = names.chain(["help", "exit", "clear", "link", "links", "unlink"].iter().chain(OWN).chain(WORDS).chain(crate::tools::WORDS).map(|s| s.to_string())).collect();
    v.sort();
    match crate::check::closest(word, v.iter().map(|s| s.as_str())) {
        Some(m) if m.chars().next() == word.chars().next() || m.chars().nth(1) == word.chars().next() => format!("no command `{word}`; did you mean `{m}`?"),
        _ => format!("no command `{word}`; `help` shows them all"),
    }
}

/// The folders of PATH. A stray quotation mark in there must not hide the ones after it.
fn paths() -> Vec<PathBuf> {
    let p = std::env::var_os("PATH").unwrap_or_default();
    p.to_string_lossy().split(';').map(|d| d.trim().trim_matches('"')).filter(|d| !d.is_empty()).map(PathBuf::from).collect()
}

/// Finds the file that a command would start, like Windows does.
pub fn program(word: &str) -> Option<PathBuf> {
    if word.is_empty() || word.contains(['*', '?', '"', '|', '<', '>']) {
        return None;
    }
    let exts = std::env::var("PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD".into());
    let there = |p: PathBuf| -> Option<PathBuf> {
        let file = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir());
        if p.extension().is_some() && file(&p) {
            return Some(p);
        }
        exts.split(';').filter(|e| !e.is_empty()).map(|e| PathBuf::from(format!("{}{}", p.display(), e.to_lowercase()))).find(|p| file(p))
    };
    if word.contains(['\\', '/']) {
        return there(PathBuf::from(word.replace('/', "\\")));
    }
    there(PathBuf::from(word)).or_else(|| {
        paths().into_iter().find_map(|d| there(d.join(word)))
    })
}

/// Programs with a window do not hold up the shell.
fn has_window(p: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let read = || -> std::io::Result<bool> {
        let mut f = std::fs::File::open(p)?;
        let mut b = [0u8; 64];
        f.read_exact(&mut b)?;
        if &b[..2] != b"MZ" {
            return Ok(false);
        }
        f.seek(SeekFrom::Start(u32::from_le_bytes(b[60..64].try_into().unwrap()) as u64 + 92))?;
        f.read_exact(&mut b[..2])?;
        Ok(b[0] == 2)
    };
    read().unwrap_or(false)
}

pub fn cd(line: &str) -> bool {
    let line = line.trim();
    let low = line.to_lowercase();
    let mut to = if low.starts_with("chdir") {
        &line[5..]
    } else if low.starts_with("cd") {
        &line[2..]
    } else {
        line
    }
    .trim();
    if to.to_lowercase().starts_with("/d ") {
        to = to[3..].trim();
    }
    let to = to.trim_matches('"');
    match to {
        "" => {
            println!("{}", here());
            true
        }
        _ => words::run("go", &[to.to_string()]),
    }
}
pub fn home() -> String {
    std::env::var("USERPROFILE").or(std::env::var("HOME")).unwrap_or_default()
}
pub fn here() -> String {
    std::env::current_dir().map_or("?".into(), |d| d.to_string_lossy().trim_start_matches(r"\\?\").to_string())
}

/// Whether the whole line is only the name of a folder with `/` in it: then we go there.
pub fn is_folder(line: &str) -> bool {
    let l = line.trim();
    l.contains(['/', '\\']) && !l.starts_with(['/', '\\']) && !l.contains(['*', '?', '|', '>', '<']) && words::full(l).is_dir()
}

/// Runs a `kin` command in a process of its own, so that it cannot end the shell.
pub fn own(line: &str) -> i32 {
    let (word, rest) = first(line.trim());
    let Ok(me) = std::env::current_exe() else { return 1 };
    let mut c = Command::new(me);
    if crate::is_program(word) {
        c.arg("run").arg(word);
    } else if word != "kin" {
        c.arg(word);
    }
    finish(raw(&mut c, rest))
}
fn finish(c: &mut Command) -> i32 {
    match c.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            println!("cannot start it: {e}");
            1
        }
    }
}
#[cfg(windows)]
fn raw<'a>(c: &'a mut Command, t: &str) -> &'a mut Command {
    use std::os::windows::process::CommandExt;
    if t.trim().is_empty() { c } else { c.raw_arg(t) }
}
#[cfg(not(windows))]
fn raw<'a>(c: &'a mut Command, t: &str) -> &'a mut Command {
    c.args(t.split_whitespace())
}

/// Takes over the folder and the variables that a command left behind.
pub fn adopt<'a>(dir: &str, vars: impl Iterator<Item = &'a str>) {
    if !dir.is_empty() && dir != here() {
        words::go(Path::new(dir));
    }
    let new: Vec<(&str, &str)> = vars.filter_map(|l| l.split_once('=')).filter(|(n, _)| !n.is_empty()).collect();
    if new.is_empty() {
        return;
    }
    for (n, _) in std::env::vars() {
        if !n.starts_with('=') && !new.iter().any(|x| x.0.eq_ignore_ascii_case(&n)) {
            set(&n, "");
        }
    }
    for (n, v) in new {
        if !n.eq_ignore_ascii_case("PROMPT") && std::env::var(n).as_deref() != Ok(v) {
            set(n, v);
        }
    }
}
pub fn set(name: &str, value: &str) {
    if name.is_empty() || name.contains(['=', '\0']) || value.contains('\0') {
        return;
    }
    // Only the thread of the shell runs while a command starts.
    unsafe {
        if value.is_empty() { std::env::remove_var(name) } else { std::env::set_var(name, value) }
    }
}

pub fn cmd(line: &str, prog: Option<PathBuf>) -> i32 {
    let text = line.trim();
    let line = &joined(text).unwrap_or(text.into());
    let (word, rest) = first(line);
    let plain = !rest.contains(['|', '<', '>', '&']);
    // `cmd` reads `/` in a path as the start of an option.
    // A program from this folder is named fully: `cmd` may be told not to look here.
    let local = prog.as_ref().filter(|p| p.is_relative() && !word.contains(['/', '\\']));
    let word = if let Some(p) = local { format!("\".\\{}\"", p.display()) } else if prog.is_some() && word.contains(['/', ' ']) { format!("\"{}\"", word.replace('/', "\\")) } else { word.to_string() };
    let mut full = format!("{word}{rest}");
    let script = prog.as_ref().and_then(|p| p.extension()).is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"));
    if let Some(p) = &prog
        && plain
        && !script
    {
        let exe = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        if !exe || has_window(p) {
            // Also documents, which open in their program.
            full = format!("start \"\" {full}");
        }
    }
    let low = word.to_lowercase();
    let keeps = script || ["set", "path", "pushd", "popd"].contains(&low.as_str()) && !rest.trim().is_empty() || low == "popd";
    let file = std::env::temp_dir().join(format!("kin-shell-{}.txt", std::process::id()));
    if keeps {
        // The variables and the folder that the command leaves behind come back to us.
        let call = if script && plain { "call " } else { "" };
        full = format!("{call}{full} & cmd /U /D /C \"cd & set\" > \"{}\"", file.display());
    }
    let mut c = Command::new(std::env::var_os("ComSpec").unwrap_or("cmd.exe".into()));
    if text != line {
        c.env("KIN_SHELL", "1");
    }
    let code = finish(raw(&mut c, &format!("/D /S /C \"{full}\"")));
    if keeps && let Ok(b) = std::fs::read(&file) {
        let _ = std::fs::remove_file(&file);
        let t = String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
        let mut l = t.lines();
        adopt(l.next().unwrap_or(""), l);
    }
    code
}

/// Files, commands and names for the word at the end of `text`.
pub fn names(text: &str, known: &[String]) -> (usize, Vec<String>) {
    let quote = text.matches('"').count() % 2 == 1;
    let start = if quote { text.rfind('"').unwrap() } else { text.rfind([' ', '(', '|', '&', '>', '<', '=', ',']).map_or(0, |i| i + 1) };
    // In the text of a program `\` has a meaning of its own, so `/` stays there.
    let code = quote && text[..start].trim_end().ends_with(['(', ',', '=', '[']);
    let word = text[start..].trim_start_matches('"');
    let cut = word.rfind(['\\', '/']).map_or(0, |i| i + 1);
    let (dir, part) = word.split_at(cut);
    let starts = |n: &str| n.to_lowercase().starts_with(&part.to_lowercase());
    let only_dirs = ["cd ", "go "].iter().any(|c| text.trim_start().to_lowercase().starts_with(c));
    let look = if dir.is_empty() { ".".into() } else { words::full(dir) };
    let mut v: Vec<String> = std::fs::read_dir(look)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let is_dir = e.path().is_dir();
            if !starts(&n) || only_dirs && !is_dir || part.is_empty() && n.starts_with('.') {
                return None;
            }
            let full = if code { format!("{}{n}", dir.replace('\\', "/")) } else { format!("{}{n}", dir.replace('/', "\\")) };
            Some(if quote || full.contains(' ') { format!("\"{full}\"") } else { full })
        })
        .collect();
    v.sort_by_key(|s| s.to_lowercase());
    if start == 0 && cut == 0 && !part.is_empty() {
        let mut own: Vec<String> = known.iter().cloned().chain(OWN.iter().chain(WORDS).chain(crate::tools::WORDS).chain(&["help", "exit", "clear", "link", "links", "unlink"]).map(|s| s.to_string())).filter(|n| starts(n)).collect();
        own.sort();
        own.extend(v);
        v = own;
    } else if cut == 0 && !part.is_empty() {
        v.extend(known.iter().filter(|n| starts(n)).cloned());
    }
    let mut seen = std::collections::HashSet::new();
    v.retain(|n| seen.insert(n.clone()));
    // Places are counted in letters by the editor.
    (text[..start].chars().count(), v)
}

static INTERRUPTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Changes with every ctrl+c.
pub fn interrupted() -> u32 {
    INTERRUPTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// What a mistyped command could be.
pub fn meant(word: &str, known: impl Iterator<Item = String>) -> Option<String> {
    let near = |v: Vec<String>| crate::check::closest(word, v.iter().map(|s| s.as_str()));
    let text = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    // First what people type most.
    let mut often = text(&["help", "exit", "clear", "git", "cargo", "python", "node", "npm"]);
    often.extend(known.chain(text(OWN)).chain(text(WORDS)));
    let m = near(often).or_else(|| near([text(CMD), text(PS)].concat()))?;
    // `touch` is no help for `nosuch`.
    (m.chars().next() == word.chars().next() || m.chars().nth(1) == word.chars().next()).then_some(m)
}

/// ctrl+c stops the running command, not the shell.
#[cfg(windows)]
pub fn survive_ctrl_c(on: bool) {
    unsafe extern "system" fn keep(kind: u32) -> i32 {
        if kind <= 1 {
            INTERRUPTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            kinrt::interrupt();
        }
        (kind <= 1) as i32
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(f: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
    }
    unsafe {
        // Whoever started us may have turned ctrl+c off, and our commands would inherit that.
        SetConsoleCtrlHandler(None, 0);
        SetConsoleCtrlHandler(Some(keep), on as i32);
    }
}
#[cfg(not(windows))]
pub fn survive_ctrl_c(_: bool) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn our_shell_knows_no_commands_of_windows() {
        let is = |l: &str| own_kind(l, &|n| ["x", "xs"].contains(&n));
        for l in ["dir", "dir /b", "echo hi", "cd src", "ipconfig /all", "ls", "Get-Process", "$x = 3", "set-location a", "mkdir a", "notepad a.txt"] {
            assert_eq!(is(l), Kind::Unknown, "{l}");
        }
        for l in ["show", "move a b", "find text", "net", "now", "copy /y a b", "set A = 1", "go build", "size", "end x"] {
            assert_eq!(is(l), Kind::Word, "{l}");
        }
        for l in ["show | find a", "find a > b.txt", "check a.kin & show"] {
            assert_eq!(is(l), Kind::Pipe, "{l}");
        }
        for l in ["x + 1", "find(2)", "name = 3", "2 + 2", "say 1", "size += 1", "\"a|b\"", "$ npm run dev"] {
            assert_eq!(is(l), Kind::Code, "{l}");
        }
        assert_eq!((is(".."), is("D:"), is("check a.kin")), (Kind::Cd, Kind::Cd, Kind::Own));
        assert!(unknown("ls", [].into_iter()).contains("`show`") && unknown("shwo", [].into_iter()).contains("`show`"));
    }
    #[test]
    fn code_and_commands_are_told_apart() {
        let is = |l: &str| kind(l, &|n| ["x", "xs"].contains(&n));
        for l in ["x", "xs.push(3)", "x + 1", "y = 3", "y + 1", "y.len()", "1 / 2", "\"a b\"", "[1, 2]", "for i in 0..3", "if x == 2", "print(\"dir\")", "dir = 3", "set(3)", "-3 + 1", "3", "y: i64 = 3", "(1 + 2) * 3", "min(1, 2)"] {
            assert_eq!(is(l), Kind::Code, "{l}");
        }
        for l in ["run a.kin", "check main.kin", "learn", "learn \"a game\"", "kin help", "version"] {
            assert_eq!(is(l), Kind::Own, "{l}");
        }
        for l in ["cd", "cd ..", "cd..", "CD C:\\Windows", "D:", "..", "~", "cd /d D:\\a"] {
            assert_eq!(is(l), Kind::Cd, "{l}");
        }
        for l in ["dir", "echo hello world", "dir /b", "set A=1", "mkdir a b", "del *.txt", "type a.txt > b.txt"] {
            assert_eq!(is(l), Kind::Cmd(None), "{l}");
        }
        for l in ["go src", "up", "up 2", "show", "show a.txt", "add games", "copy a", "bin \"a b\"", "wait 3", "bg npm run dev", "jobs", "out 2 error"] {
            assert_eq!(is(l), Kind::Word, "{l}");
        }
        for l in ["show = 3", "add(2, 3)", "up + 1"] {
            assert_eq!(is(l), Kind::Code, "{l}");
        }
        for l in ["show | findstr a", "copy /y a b", "show a.txt > b.txt"] {
            assert_eq!(is(l), Kind::Cmd(None), "{l}");
        }
        assert!(joined("echo a | show").unwrap().starts_with("echo a | \"") && joined("echo \"a|b\"").is_none());
        assert!(joined("dir > show").unwrap() == "dir > show");
        for l in ["function f($x) { $x }", "foreach ($i in 1..3) { $i }", "if (Test-Path a) { 1 }", "[math]::Pi", "1..5 | % { $_ }", "@{a=1}"] {
            assert_eq!(is(l), Kind::PowerShell, "{l}");
        }
        assert!(open_brackets("function f {") && !open_brackets("f '{'") && !open_brackets("f { ( ) }"));
        for l in ["Get-ChildItem", "get-date | select Year", "$x = 3", "$env:A = \"1\""] {
            assert_eq!(is(l), Kind::PowerShell, "{l}");
        }
        for l in ["y", "nosuchthing --help", ".\\nosuch.exe", "nosuch-thing a"] {
            assert_eq!(is(l), Kind::Unknown, "{l}");
        }
        #[cfg(windows)]
        for l in ["ipconfig /all", "ipconfig", "C:/Windows/System32/ipconfig.exe", "\"C:\\Windows\\System32\\ipconfig.exe\" /all", "notepad a.txt", "ipconfig|findstr IP"] {
            assert!(matches!(is(l), Kind::Cmd(Some(_))), "{l}");
        }
    }
}
