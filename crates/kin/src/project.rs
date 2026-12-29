//! Reading whole programs from their files.

use crate::diag::{Diag, Edit, FILE_BITS, Pos, apply_edits};

/// A top-level piece of a file and the line where it starts.
pub struct Chunk {
    pub text: String,
    pub line: u32,
}

/// Cuts a file into its functions, things and so on; each begins at the edge.
pub fn split(src: &str) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = vec![];
    for (n, line) in src.split_inclusive('\n').enumerate() {
        let first = line.chars().next().unwrap_or('\n');
        let starts = first.is_alphabetic() || first == '_' || first == '@';
        if starts || out.is_empty() {
            if out.is_empty() && !starts && (first == '#' || line.trim().is_empty()) {
                continue;
            }
            out.push(Chunk { text: String::new(), line: n as u32 + 1 });
        }
        out.last_mut().unwrap().text += line;
    }
    out
}

/// The path in `use lib/shapes`, and where its last name stands. Anything else is an
/// error, which the compiler tells.
fn used(c: &Chunk) -> Option<(String, Pos)> {
    let line = c.text.lines().next()?.split('#').next()?;
    let path = line.strip_prefix("use ")?;
    let parts: Vec<&str> = path.split('/').map(str::trim).collect();
    let up = parts.iter().take_while(|p| **p == "..").count();
    let word = |p: &&str| !p.is_empty() && !p.starts_with(|c: char| c.is_ascii_digit()) && p.chars().all(|c| c.is_alphanumeric() || c == '_');
    if up == parts.len() || !parts[up..].iter().all(word) {
        return None;
    }
    let at = line.rfind(parts.last()?)?;
    Some((parts.join("/"), Pos { line: c.line, col: line[..at].chars().count() as u32 + 1 }))
}

/// A program: the main file and everything it imports, directly or not.
#[derive(Clone, PartialEq, Default)]
pub struct Sources {
    /// Name and text. The number of a file is its place here.
    pub files: Vec<(String, String)>,
    /// Imports that could not be read.
    pub missing: Vec<Diag>,
}

impl Sources {
    pub fn load(main: &str, text: String) -> Sources {
        let mut s = Sources { files: vec![(main.into(), text)], missing: vec![] };
        let mut i = 0;
        while i < s.files.len() {
            let dir = std::path::Path::new(&s.files[i].0).parent().map(|p| p.to_path_buf()).unwrap_or_default();
            for c in s.chunks_of(i).iter().filter(|c| c.text.starts_with("use ")) {
                let Some((n, pos)) = used(c) else { continue };
                let path = n.split('/').take_while(|p| *p == "..").fold(dir.clone(), |d, _| match d.file_name() {
                    // `lib/..` is this folder, so that one file has one name.
                    Some(f) if f != ".." => d.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
                    _ => d.join(".."),
                });
                let path = path.join(format!("{}.kin", n.trim_start_matches("../"))).to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR);
                if s.files.iter().any(|f| f.0 == path) {
                    continue;
                }
                let near = std::fs::read_to_string(&path);
                let name = n.rsplit('/').next().unwrap();
                if near.is_err() && !n.contains("..") {
                    let root = std::path::Path::new(main).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                    if let Some((path, t)) = crate::packages::find(&root, name) {
                        if !s.files.iter().any(|f| f.0 == path) {
                            s.files.push((path, t));
                        }
                        continue;
                    }
                }
                match near {
                    Ok(t) if s.files.len() < 1 << (31 - FILE_BITS) => s.files.push((path, t.trim_start_matches('\u{feff}').into())),
                    _ => s.missing.push(Diag::new("E124", pos, format!("cannot read {n}.kin")).hint("the path starts at the folder of this file: `use lib/shapes`")),
                }
            }
            i += 1;
        }
        s
    }
    fn chunks_of(&self, i: usize) -> Vec<Chunk> {
        let mut v = split(&self.files[i].1);
        v.iter_mut().for_each(|c| c.line += (i as u32) << FILE_BITS);
        // An imported file may keep a `main` of its own, for trying it out.
        v.retain(|c| i == 0 || !is_start(&c.text));
        v
    }
    pub fn names(&self) -> Vec<&str> {
        self.files.iter().map(|f| f.0.as_str()).collect()
    }
    pub fn line(&self, p: Pos) -> &str {
        self.files.get(p.file()).and_then(|f| f.1.lines().nth(p.row() as usize - 1)).unwrap_or("").trim()
    }
    /// Applies a fix; all its edits are in one file, whose number is returned.
    pub fn apply(&mut self, e: &[Edit]) -> usize {
        let i = e.first().map_or(0, |e| e.start.file());
        self.files[i].1 = apply_edits(&self.files[i].1, e);
        i
    }
}

/// Whether a piece of a file is the program itself.
pub fn is_start(text: &str) -> bool {
    text.lines().next().is_some_and(|l| l.split('#').next().unwrap().trim_end() == "start")
}

/// A program needs a place to start.
pub fn need_main(c: &crate::front::Answer) -> Option<Diag> {
    (c.diags.is_empty() && !c.main).then(|| Diag::new("E223", Pos { line: 1, col: 1 }, "no `start`").hint("the program starts there"))
}

/// Keeps fix numbers stable between checks, so `F2` still means the same thing
/// after `F1` was applied.
pub mod fixes {
    use super::Sources;
    use crate::diag::{Diag, Edit};
    use std::collections::HashMap;
    use std::path::Path;

    pub struct State {
        pub file: String,
        ids: Vec<(usize, String)>,
        next: usize,
    }

    const PATH: &str = ".kin/fixes";

    impl State {
        pub fn load() -> Option<State> {
            let t = std::fs::read_to_string(PATH).ok()?;
            let mut l = t.lines();
            let file = l.next()?.to_string();
            let next = l.next()?.parse().ok()?;
            let ids = l.filter_map(|l| l.split_once('\t')).filter_map(|(a, b)| Some((a.parse().ok()?, b.to_string()))).collect();
            Some(State { file, ids, next })
        }
        /// The numbers of earlier errors in the same file carry over.
        pub fn for_file(file: &str) -> State {
            match State::load() {
                Some(s) if s.file == file => s,
                _ => State { file: file.into(), ids: vec![], next: 1 },
            }
        }
        /// Gives every fixable error its number.
        pub fn number(&mut self, src: &Sources, d: &[Diag]) -> Vec<Option<usize>> {
            let mut seen: HashMap<String, usize> = HashMap::new();
            let mut ids = vec![];
            let out = d
                .iter()
                .map(|x| {
                    x.fix.as_ref()?;
                    let line = src.line(x.pos);
                    let base = format!("{} {} {}", x.code, x.msg, line).replace('\t', " ");
                    let n = seen.entry(base.clone()).or_insert(0);
                    *n += 1;
                    let key = format!("{base} #{n}");
                    let id = self.ids.iter().find(|i| i.1 == key).map_or_else(
                        || {
                            self.next += 1;
                            self.next - 1
                        },
                        |i| i.0,
                    );
                    ids.push((id, key));
                    Some(id)
                })
                .collect();
            self.ids = ids;
            out
        }
        pub fn save(&self) {
            if self.ids.is_empty() {
                let _ = std::fs::remove_file(PATH);
                return;
            }
            let _ = std::fs::create_dir_all(Path::new(PATH).parent().unwrap());
            let mut t = format!("{}\n{}\n", self.file, self.next);
            for (i, k) in &self.ids {
                t += &format!("{i}\t{k}\n");
            }
            let _ = std::fs::write(PATH, t);
        }
    }

    /// Fixes that pick a default value change what the program does, so they
    /// are applied only when asked for by number.
    pub fn automatic(e: &[Edit]) -> bool {
        !e.iter().any(|e| e.text.contains("??"))
    }
}
