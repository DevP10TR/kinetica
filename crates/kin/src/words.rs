//! Kinetica's own short commands: `go up show add copy bin`, and `bg jobs wait out stop` for work in the background.

use crate::system::{first, here, home, program};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const WORDS: &[&str] = &["go", "up", "show", "add", "copy", "bin", "bg", "jobs", "wait", "out", "stop"];
/// What the program `go` of the Go language can do.
const GO: &[&str] = &["build", "run", "test", "mod", "get", "fmt", "vet", "install", "version", "env", "doc", "generate", "tool", "work", "clean", "list", "help"];

static LAST: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Whether a line with one of our words is for us and not for Windows.
pub fn ours(line: &str) -> bool {
    let (word, rest) = first(line.trim());
    let a = split(rest);
    match word {
        "go" => !(a.first().is_some_and(|a| GO.contains(&a.as_str())) && program("go").is_some()),
        // The old `copy` with options, patterns and `a+b` stays.
        "copy" => !a.iter().any(|a| a.starts_with('/') || a.contains(['*', '?', '+'])),
        _ => WORDS.contains(&word),
    }
}

/// Words of a command; quoted text is one word.
pub fn split(t: &str) -> Vec<String> {
    let (mut v, mut s, mut quote, mut some) = (vec![], String::new(), false, false);
    for c in t.chars() {
        match c {
            '"' => (quote, some) = (!quote, true),
            ' ' | '\t' if !quote => {
                if some {
                    v.push(std::mem::take(&mut s));
                }
                some = false;
            }
            _ => {
                s.push(c);
                some = true;
            }
        }
    }
    if some {
        v.push(s);
    }
    v
}

const SEP: char = std::path::MAIN_SEPARATOR;

/// A path the way Explorer writes it: `E:\work\notes.txt`.
pub fn tidy(p: &Path) -> String {
    p.to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// The path that somebody typed: `~/x`, `E/work` and `E:/work` all work.
pub fn full(p: &str) -> PathBuf {
    let p = p.trim_matches('"').replace('/', std::path::MAIN_SEPARATOR_STR);
    if p == "~" {
        return home().into();
    }
    if let Some(r) = p.strip_prefix("~\\") {
        return Path::new(&home()).join(r);
    }
    if p.len() == 2 && p.ends_with(':') {
        return format!("{p}\\").into();
    }
    // `E/work` is on drive E, unless there is a folder `E` right here.
    let (d, rest) = p.split_once('\\').unwrap_or((&p, ""));
    if cfg!(windows) && d.len() == 1 && d.as_bytes()[0].is_ascii_alphabetic() && !Path::new(d).exists() {
        let drive = format!("{}:\\", d.to_uppercase());
        if Path::new(&drive).is_dir() {
            return format!("{drive}{rest}").into();
        }
    }
    p.into()
}

pub fn go(to: &Path) -> bool {
    let old = std::env::current_dir().ok();
    if std::env::set_current_dir(to).is_err() {
        println!("no folder `{}`", tidy(&to));
        return false;
    }
    *LAST.lock().unwrap() = old;
    true
}

/// Runs one of `WORDS`; false when it failed.
pub fn run(word: &str, a: &[String]) -> bool {
    run_with(word, a, false)
}
pub fn run_with(word: &str, a: &[String], input: bool) -> bool {
    // A folder with spaces works without quotation marks too.
    let all = a.join(" ");
    let done = |r: Result<(), String>| {
        if let Err(e) = &r {
            println!("{e}");
        }
        r.is_ok()
    };
    match word {
        "go" => return match all.as_str() {
            "" => go(home().as_ref()),
            "back" if !Path::new("back").is_dir() => {
                let last = LAST.lock().unwrap().clone();
                go(&last.unwrap_or(here().into()))
            }
            p => go(&full(p)),
        },
        "up" => {
            let n = all.parse().unwrap_or(1).clamp(1, 50);
            return go(&(0..n).map(|_| "..").collect::<PathBuf>());
        }
        "show" => {
            let hidden = a.iter().any(|a| a == "-a");
            let a: Vec<&String> = a.iter().filter(|a| *a != "-a").collect();
            if a.is_empty() {
                return done(list(Path::new("."), None, hidden));
            }
            let whole = full(&all);
            if a.len() > 1 && whole.exists() {
                return done(show(&whole, hidden));
            }
            return a.iter().fold(true, |ok, p| done(show(&full(p), hidden)) && ok);
        }
        "add" => {
            if a.is_empty() {
                return done(Err("add what? for example: add games".into()));
            }
            return a.iter().fold(true, |ok, p| {
                let p = full(p);
                let r = if p.exists() { Err(format!("`{}` already exists", tidy(&p))) } else { std::fs::create_dir_all(&p).map_err(|e| format!("cannot make `{}`: {e}", tidy(&p))) };
                done(r) && ok
            });
        }
        "copy" => return done(copy(a)),
        "bin" => {
            if a.is_empty() {
                return done(Err("bin what? for example: bin old.txt".into()));
            }
            if a.len() > 1 && full(&all).exists() {
                return done(bin(&all));
            }
            return a.iter().fold(true, |ok, p| done(bin(p)) && ok);
        }
        _ => match crate::tools::run(word, a, input) {
            Some(r) => done(r),
            None => crate::jobs::run(word, a) == 0,
        },
    }
}

pub fn size(n: u64) -> String {
    match n {
        0..1000 => format!("{n}"),
        1000..1_000_000 => format!("{:.1}k", n as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.1}G", n as f64 / 1e9),
    }
}

/// `*` and `?` in names.
pub fn fits(name: &[char], pat: &[char]) -> bool {
    match pat {
        [] => name.is_empty(),
        ['*', r @ ..] => (0..=name.len()).any(|i| fits(&name[i..], r)),
        [p, r @ ..] => name.first().is_some_and(|n| p == &'?' || p == n) && fits(&name[1..], r),
    }
}
pub fn letters(s: &str) -> Vec<char> {
    s.to_lowercase().chars().collect()
}

/// Names in a folder that fit a pattern: folders first, then files.
pub fn inside(dir: &Path, pat: Option<&str>, hidden: bool) -> Result<Vec<(bool, String, u64)>, String> {
    let pat = pat.map(letters);
    let mut v = vec![];
    for e in std::fs::read_dir(dir).map_err(|e| format!("cannot read `{}`: {e}", tidy(dir)))?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Ok(m) = e.metadata() else { continue };
        #[cfg(windows)]
        let attr = std::os::windows::fs::MetadataExt::file_attributes(&m) & 2 != 0;
        #[cfg(not(windows))]
        let attr = false;
        if !hidden && (attr || n.starts_with('.')) || pat.as_ref().is_some_and(|p| !fits(&letters(&n), p)) {
            continue;
        }
        v.push((!e.path().is_dir(), n, m.len()));
    }
    v.sort_by_key(|x| (x.0, x.1.to_lowercase()));
    Ok(v)
}

/// Color and shape (SVG paths in a square of 24) of the icon for a file.
fn picture(folder: bool, name: &str) -> (&'static str, &'static str) {
    if folder {
        return ("96;165;250", "M3 18v-12a1 1 0 0 1 1 -1h5l2 3h9a1 1 0 0 1 1 1v9a1 1 0 0 1 -1 1h-16a1 1 0 0 1 -1 -1z");
    }
    let end = name.rsplit_once('.').map_or("", |x| x.1);
    match end {
        // The logo: cosine is blue, sine in front of it is white.
        "kin" => ("59;130;246", "M3 4.5c4 0 5 15 9 15s5 -15 9 -15|#ffffff M3 12c3 -10 6 -10 9 0s6 10 9 0"),
        "kinx" => ("74;222;128", "M3 4.5c4 0 5 15 9 15s5 -15 9 -15|#ffffff M3 12c3 -10 6 -10 9 0s6 10 9 0"),
        "rs" | "py" | "js" | "ts" | "tsx" | "c" | "cpp" | "h" | "cs" | "java" | "go" | "html" | "css" | "ps1" | "bat" | "cmd" | "sh" => ("196;160;255", "M8 7l-5 5l5 5|M16 7l5 5l-5 5|M14 4l-4 16"),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg" => ("134;239;172", "M4 5h16v14h-16z|M4 16l5 -5l4 4l3 -3l4 4|M15 9l0 .01"),
        "db" | "sqlite" | "csv" | "sql" => ("251;191;36", "M4 6c0 -4 16 -4 16 0c0 4 -16 4 -16 0|M4 6v12c0 4 16 4 16 0v-12|M4 12c0 4 16 4 16 0"),
        "json" | "toml" | "yaml" | "yml" | "ini" | "lock" | "cfg" => ("148;163;184", "M4 7h10|M18 7h2|M16 5v4|M4 17h2|M10 17h10|M8 15v4"),
        "exe" | "msi" | "dll" => ("74;222;128", "M5 5h14v14h-14z|M10 9l5 3l-5 3z"),
        "zip" | "7z" | "rar" | "gz" | "tar" => ("251;146;60", "M4 8h16v12h-16z|M4 8l2 -4h12l2 4|M10 12h4"),
        "mp3" | "wav" | "ogg" | "flac" | "mp4" | "mkv" | "mov" => ("244;114;182", "M9 18v-12l10 -2v12|M6.5 15.5a2.5 2.5 0 1 0 .01 0z|M16.5 13.5a2.5 2.5 0 1 0 .01 0z"),
        "txt" | "md" | "pdf" | "docx" | "log" => ("212;212;216", "M7 3h7l5 5v12a1 1 0 0 1 -1 1h-11a1 1 0 0 1 -1 -1v-16a1 1 0 0 1 1 -1z|M14 3v5h5|M9 13h6|M9 17h6"),
        _ => ("212;212;216", "M7 3h7l5 5v12a1 1 0 0 1 -1 1h-11a1 1 0 0 1 -1 -1v-16a1 1 0 0 1 1 -1z|M14 3v5h5"),
    }
}

fn list(dir: &Path, pat: Option<&str>, hidden: bool) -> Result<(), String> {
    let v = inside(dir, pat, hidden)?;
    if v.is_empty() {
        return Err(if pat.is_some() { "nothing fits".into() } else { "empty".into() });
    }
    let tty = std::io::stdout().is_terminal();
    let wide = |s: &str| unicode_width::UnicodeWidthStr::width(s);
    let w = if tty { v.iter().map(|x| wide(&x.1)).max().unwrap_or(0).min(60) } else { 0 };
    let mut s = String::new();
    let pictures = tty && kinrt::sixel::how() != kinrt::sixel::How::Text;
    for (file, n, len) in v {
        if pictures {
            let (color, paths) = picture(!file, &n.to_lowercase());
            s += &format!("\x1b[38;2;{color}m{}\x1b[0m ", kinrt::icon_text(paths, "", 1));
        }
        if !file {
            s += &if tty { format!("\x1b[94m{n}{SEP}\x1b[0m\n") } else { format!("{n}{SEP}\n") };
        } else {
            s += &format!("{n}{} {}\n", " ".repeat(w.saturating_sub(wide(&n))), size(len));
        }
    }
    let _ = std::io::stdout().write_all(kinrt::sixel::out(&s).as_bytes());
    Ok(())
}

fn show(p: &Path, hidden: bool) -> Result<(), String> {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if p.is_dir() {
        return list(p, None, hidden);
    }
    if name.contains(['*', '?']) {
        let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        return list(dir, Some(&name), hidden);
    }
    let b = std::fs::read(p).map_err(|_| format!("there is no file or folder `{}`", tidy(&p)))?;
    let mut t = if b.starts_with(&[0xff, 0xfe]) {
        String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else if b.iter().take(4000).any(|b| *b == 0) {
        return Err(format!("`{}` is not text ({} bytes)", tidy(&p), b.len()));
    } else {
        String::from_utf8_lossy(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).into_owned()
    };
    if !t.is_empty() && !t.ends_with('\n') {
        t.push('\n');
    }
    let _ = std::io::stdout().write_all(t.as_bytes());
    Ok(())
}

fn copy(a: &[String]) -> Result<(), String> {
    let (from, to) = match a {
        [f] => (full(f), None),
        [f, t] => (full(f), Some(full(t))),
        _ => return Err("copy FILE makes a second one; copy FILE PLACE puts it there".into()),
    };
    if !from.exists() {
        return Err(format!("there is no file or folder `{}`", tidy(&from)));
    }
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let to = match to {
        None => {
            let (stem, ext) = match name(&from).rsplit_once('.') {
                Some((s, e)) if !s.is_empty() && from.is_file() => (s.to_string(), format!(".{e}")),
                _ => (name(&from), String::new()),
            };
            (2..).map(|n| from.with_file_name(format!("{stem} {n}{ext}"))).find(|p| !p.exists()).unwrap()
        }
        Some(t) if t.is_dir() => t.join(name(&from)),
        Some(t) => t,
    };
    if to.exists() {
        return Err(format!("`{}` already exists", tidy(&to)));
    }
    if from.is_dir() && std::path::absolute(&to).is_ok_and(|t| std::path::absolute(&from).is_ok_and(|f| t.starts_with(f))) {
        return Err("a folder cannot be copied into itself".into());
    }
    fn all(from: &Path, to: &Path) -> std::io::Result<()> {
        if !from.is_dir() {
            return std::fs::copy(from, to).map(|_| ());
        }
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            all(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    }
    all(&from, &to).map_err(|e| format!("cannot copy to `{}`: {e}", tidy(&to)))?;
    println!("{}", tidy(&to));
    Ok(())
}

/// Puts files into the recycle bin of Windows, from where they can come back.
fn bin(p: &str) -> Result<(), String> {
    let p = full(p);
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("name a file or a folder in here")?;
    let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let v: Vec<PathBuf> = if name.contains(['*', '?']) { inside(dir, Some(&name), false)?.iter().map(|x| dir.join(&x.1)).collect() } else { vec![p.clone()] };
    if v.is_empty() || std::fs::symlink_metadata(&v[0]).is_err() {
        return Err(format!("there is no file or folder `{}`", tidy(&p)));
    }
    for p in v {
        let p = std::path::absolute(&p).map_err(|e| e.to_string())?;
        if !recycle(&p) || std::fs::symlink_metadata(&p).is_ok() {
            return Err(format!("cannot remove `{}`: something may still use it", tidy(&p)));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn recycle(p: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[repr(C)]
    struct Op {
        window: usize,
        func: u32,
        from: *const u16,
        to: *const u16,
        flags: u16,
        aborted: i32,
        names: usize,
        title: *const u16,
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHFileOperationW(op: *mut Op) -> i32;
    }
    // The list of names ends with an empty one.
    let from: Vec<u16> = p.as_os_str().encode_wide().chain([0, 0]).collect();
    // Undo allowed, no questions, no windows; but do ask when a drive has no bin.
    let flags = 0x40 | 0x10 | 0x4 | 0x400 | 0x4000;
    let mut op = Op { window: 0, func: 3, from: from.as_ptr(), to: std::ptr::null(), flags, aborted: 0, names: 0, title: std::ptr::null() };
    unsafe { SHFileOperationW(&mut op) == 0 && op.aborted == 0 }
}
#[cfg(not(windows))]
fn recycle(p: &Path) -> bool {
    let _ = p;
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_and_patterns() {
        assert_eq!(split(" a \"b c\" d"), ["a", "b c", "d"]);
        assert_eq!(split("\"\""), [""]);
        let f = |n: &str, p: &str| fits(&letters(n), &letters(p));
        assert!(f("Game.kin", "*.kin") && f("a.b.c", "a*c") && f("ab", "a?") && f("x", "*"));
        assert!(!f("game.kin", "*.txt") && !f("a", "a?"));
        assert!(ours("copy a b") && !ours("copy /y a b") && !ours("copy *.txt x") && ours("go src") && !ours("dir"));
        assert_eq!(tidy(Path::new("E:\\a b\\c")), "E:\\a b\\c");
        assert_eq!((tidy(Path::new("C:\\")), tidy(Path::new("a\\b"))), ("C:\\".into(), "a\\b".into()));
        #[cfg(windows)]
        assert_eq!((full("c/Windows"), full("C"), full("src/x")), ("C:\\Windows".into(), "C:\\".into(), "src\\x".into()));
        assert_eq!((size(999), size(2434), size(5_000_000)), ("999".into(), "2.4k".into(), "5.0M".into()));
    }
}
