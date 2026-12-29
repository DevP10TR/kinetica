//! Commands of the user: `link git`, `link cmdai code = E:\CMDAI CODE\cmdai code.bat`. Only Kinetica knows them; Windows and PATH stay as they are.

use std::path::{Path, PathBuf};

fn file() -> PathBuf {
    std::env::var_os("KIN_LINKS").map(PathBuf::from).unwrap_or_else(|| {
        let me = std::env::current_exe().unwrap_or_default();
        me.with_file_name("links.txt")
    })
}
/// Names and what they run; long names first, so that `cmdai code` wins over `cmdai`.
pub fn all() -> Vec<(String, String)> {
    let t = std::fs::read_to_string(file()).unwrap_or_default();
    let mut v: Vec<_> = t.lines().filter_map(|l| l.split_once(" = ")).map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).collect();
    v.sort_by_key(|l| (std::cmp::Reverse(l.0.len()), l.0.clone()));
    v
}
fn save(v: &[(String, String)]) -> i32 {
    let mut v = v.to_vec();
    v.sort();
    let t: String = v.iter().map(|(a, b)| format!("{a} = {b}\n")).collect();
    match std::fs::write(file(), t) {
        Ok(()) => 0,
        Err(e) => {
            println!("cannot write {}: {e}", file().display());
            1
        }
    }
}
/// Whether the shell has this word already.
fn ours(w: &str) -> bool {
    crate::system::OWN.iter().chain(crate::words::WORDS).chain(crate::tools::WORDS).chain(&["kin", "link", "links", "unlink", "help", "clear", "cls", "exit", "quit"]).any(|x| *x == w)
}
fn bare(t: &str) -> &str {
    let t = t.trim();
    t.strip_prefix('"').and_then(|x| x.strip_suffix('"')).filter(|x| !x.contains('"')).unwrap_or(t)
}

/// `link NAME = COMMAND`, `links`, `unlink NAME`. None if the line is something else.
pub fn command(line: &str) -> Option<i32> {
    let line = line.trim();
    let (word, rest) = line.split_once([' ', '\t']).map_or((line, ""), |(a, b)| (a, b.trim()));
    let mut v = all();
    match word {
        "links" | "link" if rest.is_empty() => {
            if v.is_empty() {
                println!("no links yet; `link git` adds a program, `link NAME = FILE` anything else");
            }
            v.sort();
            for (a, b) in v {
                println!("{a} = {b}");
            }
            Some(0)
        }
        "unlink" if !rest.is_empty() => {
            let n = v.len();
            v.retain(|l| !l.0.eq_ignore_ascii_case(bare(rest)));
            if v.len() == n {
                println!("there is no link `{}`", bare(rest));
                return Some(1);
            }
            Some(save(&v))
        }
        "link" => {
            // `link git python`: programs that Windows knows, under their own names.
            if !rest.contains('=') {
                let mut code = 0;
                for n in crate::words::split(rest) {
                    match crate::system::program(&n).filter(|_| !n.contains(['\\', '/'])) {
                        Some(_) if ours(&n) => println!("`{n}` is a command of Kinetica; give it another name: link my {n} = {n}"),
                        Some(p) => {
                            let to = crate::words::tidy(&std::path::absolute(&p).unwrap_or(p));
                            v.retain(|l| !l.0.eq_ignore_ascii_case(&n));
                            println!("{n} = {to}");
                            v.push((n, to));
                            continue;
                        }
                        None => println!("Windows knows no program `{n}`; write: link {n} = FILE"),
                    }
                    code = 1;
                }
                return Some(save(&v).max(code));
            }
            let Some((name, to)) = rest.split_once('=').map(|(a, b)| (bare(a).split_whitespace().collect::<Vec<_>>().join(" "), bare(b).to_string())) else {
                println!("write: link NAME = FILE OR COMMAND");
                return Some(1);
            };
            let head = name.split(' ').next().unwrap_or("");
            if name.is_empty() || to.is_empty() || name.contains(['"', '|', '<', '>', '&', '(', '[']) {
                println!("write: link NAME = FILE OR COMMAND");
                return Some(1);
            }
            if ours(head) {
                println!("`{head}` is a command of Kinetica; take another name");
                return Some(1);
            }
            // A file is kept with its full path, for the link works in every folder.
            let path = std::path::absolute(crate::words::full(&to)).unwrap_or_default();
            let to = if path.exists() { crate::words::tidy(&path) } else { to };
            let first = crate::system::first(&to).0;
            if !Path::new(&to).exists() && (first.contains(['\\', '/']) || first.contains('.')) && crate::system::program(first).is_none() {
                println!("there is no file {to}");
                return Some(1);
            }
            v.retain(|l| !l.0.eq_ignore_ascii_case(&name));
            println!("{name} = {to}");
            v.push((name, to));
            Some(save(&v))
        }
        _ => None,
    }
}

pub enum Run {
    /// A file, and what follows it on the line.
    File(PathBuf, String),
    Line(String),
}
/// What a line means that starts with the name of a link.
pub fn find(line: &str) -> Option<Run> {
    let line = line.trim();
    let (name, to) = all().into_iter().find(|(n, _)| line.get(..n.len()).is_some_and(|s| s.eq_ignore_ascii_case(n)) && !line[n.len()..].starts_with(|c: char| !c.is_whitespace()))?;
    let rest = &line[name.len()..];
    // `code = 5` is a program, also when there is a link `code`.
    if rest.trim_start().starts_with("= ") {
        return None;
    }
    let p = PathBuf::from(&to);
    Some(if p.exists() { Run::File(p, rest.into()) } else { Run::Line(format!("{to}{rest}")) })
}
