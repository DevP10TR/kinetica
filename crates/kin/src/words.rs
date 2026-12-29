//! Kinetica's own short commands: `go up show add copy bin`, and `bg jobs wait out stop` for work in the background.

use crate::system::{first, home, program};
use std::path::{Path, PathBuf};

pub const WORDS: &[&str] = &["go", "up", "show", "add", "copy", "bin", "bg", "jobs", "wait", "out", "stop"];
/// What the program `go` of the Go language can do.
const GO: &[&str] = &["build", "run", "test", "mod", "get", "fmt", "vet", "install", "version", "env", "doc", "generate", "tool", "work", "clean", "list", "help"];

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
    crate::front::command("go", &[&to.to_string_lossy()], "") == "0"
}
/// Runs one of `WORDS` or of the words in tools.rs; false when it failed. See commands/files.kin and commands/computer.kin.
pub fn run(word: &str, a: &[String]) -> bool {
    run_with(word, a, false)
}
/// `input`: the text comes from the command before `|`.
pub fn run_with(word: &str, a: &[String], input: bool) -> bool {
    if ["bg", "jobs", "wait", "out", "stop"].contains(&word) {
        return crate::jobs::run(word, a) == 0;
    }
    let v: Vec<&str> = [env!("CARGO_PKG_VERSION"), if input { "-in" } else { "" }, word].into_iter().chain(a.iter().map(|s| s.as_str())).collect();
    crate::front::command("word", &v, "") == "0"
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_and_patterns() {
        assert_eq!(split(" a \"b c\" d"), ["a", "b c", "d"]);
        assert_eq!(split("\"\""), [""]);
        assert!(ours("copy a b") && !ours("copy /y a b") && !ours("copy *.txt x") && ours("go src") && !ours("dir"));
        assert_eq!(tidy(Path::new("E:\\a b\\c")), "E:\\a b\\c");
        assert_eq!((tidy(Path::new("C:\\")), tidy(Path::new("a\\b"))), ("C:\\".into(), "a\\b".into()));
        #[cfg(windows)]
        assert_eq!((full("c/Windows"), full("C"), full("src/x")), ("C:\\Windows".into(), "C:\\".into(), "src\\x".into()));
    }
}
