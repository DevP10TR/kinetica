//! The library that is inside of kin.exe, and packages of other people: `kin add`, `kin remove`.
//! A package is a folder with NAME.kin (or main.kin) in `packages` next to the program;
//! `packages.txt` remembers where each came from, its exact version and the sum of its files.

use std::path::{Path, PathBuf};
use std::process::Command;

pub const LIBRARY: &[(&str, &str)] = &[
    ("lists", include_str!("../lib/lists.kin")),
    ("maths", include_str!("../lib/maths.kin")),
    ("stats", include_str!("../lib/stats.kin")),
    ("texts", include_str!("../lib/texts.kin")),
    ("csv", include_str!("../lib/csv.kin")),
    ("folders", include_str!("../lib/folders.kin")),
    ("matrix", include_str!("../lib/matrix.kin")),
    ("big", include_str!("../lib/big.kin")),
];

/// The module of the library that has this function.
pub fn has(function: &str) -> Option<&'static str> {
    let begin = format!("to {function}(");
    LIBRARY.iter().find(|m| m.1.lines().any(|l| l.starts_with(&begin))).map(|m| m.0)
}

/// Where `use NAME` finds a file that is not next to the program.
pub fn find(root: &Path, name: &str) -> Option<(String, String)> {
    let d = root.join("packages").join(name);
    for f in [d.join(format!("{name}.kin")), d.join("main.kin")] {
        if let Ok(t) = std::fs::read_to_string(&f) {
            return Some((f.to_string_lossy().into_owned(), t));
        }
    }
    LIBRARY.iter().find(|m| m.0 == name).map(|m| (format!("kinetica{}{name}.kin", std::path::MAIN_SEPARATOR), m.1.replace('\r', "")))
}

struct Entry {
    name: String,
    source: String,
    commit: String,
    /// SHA-256 of all its files; empty in lists of older versions.
    sum: String,
}
fn entries(root: &Path) -> Vec<Entry> {
    let t = std::fs::read_to_string(root.join("packages.txt")).unwrap_or_default();
    t.lines()
        .filter_map(|l| {
            let mut w = l.split('\t');
            Some(Entry { name: w.next()?.into(), source: w.next()?.into(), commit: w.next().unwrap_or("").into(), sum: w.next().unwrap_or("").into() })
        })
        .collect()
}
fn save(root: &Path, v: &[Entry]) -> Result<(), String> {
    let t: String = v.iter().map(|e| format!("{}\t{}\t{}\t{}\n", e.name, e.source, e.commit, e.sum)).collect();
    std::fs::write(root.join("packages.txt"), t).map_err(|e| format!("cannot write packages.txt: {e}"))
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let n = e.file_name();
        let s = n.to_string_lossy();
        if s.starts_with('.') || s == "packages" || s.ends_with(".exe") {
            continue;
        }
        if e.file_type()?.is_dir() {
            copy(&e.path(), &to.join(&n))?;
        } else {
            std::fs::copy(e.path(), to.join(&n))?;
        }
    }
    Ok(())
}
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let o = Command::new("git").current_dir(dir).env("GIT_TERMINAL_PROMPT", "0").args(args).output().map_err(|_| "packages from the internet need git: https://git-scm.com".to_string())?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if o.status.success() { Ok(text(&o.stdout)) } else { Err(text(&o.stderr)) }
}

/// The sum of all files with their names, the same on every computer: git may write other ends of lines.
fn sum(d: &Path) -> Result<String, String> {
    fn all(d: &Path, before: &str, v: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
        for e in std::fs::read_dir(d)? {
            let e = e?;
            let n = format!("{before}{}", e.file_name().to_string_lossy());
            if e.file_type()?.is_dir() { all(&e.path(), &format!("{n}/"), v)? } else { v.push((n, e.path())) }
        }
        Ok(())
    }
    let wrong = |e: std::io::Error| format!("cannot read {}: {e}", d.display());
    let mut v = vec![];
    all(d, "", &mut v).map_err(wrong)?;
    v.sort();
    let mut list = String::new();
    for (n, p) in v {
        let b = std::fs::read(p).map_err(wrong)?;
        let b = String::from_utf8(b).map_or_else(|e| e.into_bytes(), |t| t.replace("\r\n", "\n").into_bytes());
        list += &format!("{}  {n}\n", crate::update::sum(&b)?);
    }
    crate::update::sum(list.as_bytes())
}

/// Puts one package into its place and returns its version and sum. With `known` it must be this one.
fn fetch(root: &Path, name: &str, source: &str, commit: &str, known: &str) -> Result<(String, String), String> {
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return Err(format!("`{name}` is no name for a package"));
    }
    let all = root.join("packages");
    let (new, place) = (all.join(format!(".new-{}", std::process::id())), all.join(name));
    std::fs::create_dir_all(&new).map_err(|e| format!("cannot create {}: {e}", new.display()))?;
    let r = (|| {
        let mut version = String::new();
        if source.contains("://") || source.starts_with("git@") {
            git(&new, &["init", "-q"])?;
            let take = |what: &str| git(&new, &["fetch", "-q", "--depth", "1", "--", source, what]);
            if commit.is_empty() {
                take("HEAD")?;
            } else if commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()) {
                take(commit)?;
            } else {
                // A version has a tag, with or without the `v`.
                let tag = commit.trim_start_matches('v');
                take(&format!("refs/tags/v{tag}")).or_else(|_| take(&format!("refs/tags/{tag}"))).map_err(|_| format!("{source} has no version {commit}"))?;
            }
            git(&new, &["-c", "core.symlinks=false", "-c", "core.autocrlf=false", "checkout", "-q", "FETCH_HEAD"])?;
            version = git(&new, &["rev-parse", "HEAD"])?;
            // Files of git may be read-only, which Windows does not delete.
            let out = all.join(format!(".out-{}", std::process::id()));
            copy(&new, &out).map_err(|e| e.to_string())?;
            clear(&new);
            std::fs::rename(&out, &new).map_err(|e| e.to_string())?;
        } else {
            copy(&root.join(source), &new).map_err(|e| format!("cannot copy {source}: {e}"))?;
        }
        if !new.join(format!("{name}.kin")).exists() && !new.join("main.kin").exists() {
            return Err(format!("{source} is not a package: it has no {name}.kin and no main.kin"));
        }
        let sum = sum(&new)?;
        if !known.is_empty() && known != sum {
            return Err(format!("{name} is not what it was when it was added: {source} has other files now; `kin add {source}` takes them"));
        }
        if place.exists() {
            clear(&place);
        }
        std::fs::rename(&new, &place).map_err(|e| format!("cannot write {}: {e}", place.display()))?;
        Ok((version, sum))
    })();
    if r.is_err() {
        clear(&new);
    }
    r
}
fn clear(d: &Path) {
    fn open(d: &Path) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                open(&e.path());
            } else if let Ok(m) = e.metadata() {
                let mut p = m.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                p.set_readonly(false);
                let _ = std::fs::set_permissions(e.path(), p);
            }
        }
    }
    open(d);
    let _ = std::fs::remove_dir_all(d);
}

fn name_of(source: &str) -> String {
    let last = source.trim_end_matches(['/', '\\']).rsplit(['/', '\\', ':']).next().unwrap_or("").trim_end_matches(".git");
    let s: String = last.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    s.trim_start_matches("kin_").to_string()
}

/// `kin add SOURCE...`, or only `kin add` for all that `packages.txt` names.
pub fn add(args: &[String]) -> Result<(), String> {
    let root = PathBuf::from(".");
    let mut v = entries(&root);
    if args.is_empty() {
        if v.is_empty() {
            println!("kin add FOLDER, kin add NAME/PROJECT, kin add NAME/PROJECT@1.2.0 or kin add https://github.com/NAME/PROJECT");
        }
        let mut old = false;
        for e in &mut v {
            let place = root.join("packages").join(&e.name);
            if !place.exists() {
                (e.commit, e.sum) = fetch(&root, &e.name, &e.source, &e.commit, &e.sum)?;
                old = true;
                println!("{} added", e.name);
            } else if e.sum.is_empty() || e.sum == sum(&place)? {
                println!("{} is here", e.name);
            } else {
                println!("{} was changed here; remove packages/{0} and write `kin add` to get it back", e.name);
            }
        }
        return if old { save(&root, &v) } else { Ok(()) };
    }
    // With the exact version, for what another package needs.
    let mut todo: Vec<(String, String, String)> = args.iter().map(|a| (a.clone(), String::new(), String::new())).collect();
    let mut first = args.len();
    while !todo.is_empty() {
        let (mut s, mut commit, known) = todo.remove(0);
        let asked = first > 0;
        first = first.saturating_sub(1);
        if s.starts_with('-') {
            return Err(format!("{s} is not a source"));
        }
        if asked
            && !root.join(&s).is_dir()
            && let Some((a, b)) = s.clone().rsplit_once('@')
            && a.contains('/')
            && !b.contains(['/', ':'])
        {
            (s, commit) = (a.into(), b.into());
        }
        let source = if !s.contains("://") && !root.join(&s).is_dir() && s.split('/').filter(|p| !p.is_empty()).count() == 2 && !s.contains('\\') { format!("https://github.com/{s}") } else { s };
        let name = name_of(&source);
        if name.is_empty() {
            return Err(format!("{source} has no name for a package"));
        }
        // What a package needs is taken once.
        if !asked && v.iter().any(|e| e.name == name) {
            continue;
        }
        let was = v.iter().find(|e| e.name == name).map(|e| e.sum.clone());
        let (commit, sum) = fetch(&root, &name, &source, &commit, &known)?;
        println!("{name} {}; write `use {name}`", if was.as_ref() == Some(&sum) { "is the same as before" } else if was.is_some() { "renewed" } else { "added" });
        v.retain(|e| e.name != name);
        todo.extend(entries(&root.join("packages").join(&name)).into_iter().filter(|e| e.source.starts_with("https://")).map(|e| (e.source, e.commit, e.sum)));
        v.push(Entry { name, source, commit, sum });
        save(&root, &v)?;
    }
    Ok(())
}

pub fn remove(name: &str) -> Result<(), String> {
    let root = PathBuf::from(".");
    let mut v = entries(&root);
    if !v.iter().any(|e| e.name == name) {
        let all: Vec<&str> = v.iter().map(|e| e.name.as_str()).collect();
        return Err(format!("no package `{name}`; here are: {}", all.join(" ")));
    }
    clear(&root.join("packages").join(name));
    v.retain(|e| e.name != name);
    save(&root, &v)?;
    println!("{name} removed");
    Ok(())
}
