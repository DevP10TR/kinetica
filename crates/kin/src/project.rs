//! Reading whole programs, and checking them with the compiler in Rust.

use crate::ast::Item;
use crate::check::{Env, PRELUDE, TFunc, TK, check_fn, check_need};
use crate::diag::{Diag, Edit, FILE_BITS, Pos, apply_edits};
use crate::parser::{Chunk, parse_item, split};
use std::collections::HashMap;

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
                let Ok(Item::Import(n, pos)) = parse_item(c) else { continue };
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
    pub fn chunks(&self) -> Vec<Chunk> {
        (0..self.files.len()).flat_map(|i| self.chunks_of(i)).collect()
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

pub struct Checked {
    pub env: Env,
    pub funcs: Vec<TFunc>,
    pub diags: Vec<Diag>,
}

pub fn base_env() -> Env {
    let mut env = Env::default();
    let items: Vec<Item> = split(PRELUDE).iter().map(|c| parse_item(c).unwrap()).collect();
    env.collect(&items.iter().collect::<Vec<_>>());
    env
}

/// Checks a program. `crate::front` does the same with the compiler in Kinetica, which must
/// give exactly the same.
pub fn check(chunks: &[Chunk]) -> Checked {
    let mut diags = vec![];
    let mut items = vec![];
    // What the pieces that cannot be read were going to define.
    let mut broken: Vec<String> = vec![];
    for c in chunks {
        match parse_item(c) {
            Ok(i) => items.push(i),
            Err(d) => {
                diags.push(d);
                let mut w = c.text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty());
                if matches!(w.next(), Some("to" | "thing" | "kind" | "fn" | "test" | "struct" | "enum" | "const" | "def" | "class")) {
                    broken.extend(w.next().map(String::from));
                }
            }
        }
    }
    let mut env = base_env();
    diags.extend(env.collect(&items.iter().collect::<Vec<_>>()));
    let mut funcs = vec![];
    for it in &items {
        let Item::Fn(f) = it else { continue };
        let (t, d) = check_fn(&env, f);
        if let Some(f) = t {
            funcs.extend(f.inner.iter().cloned());
            funcs.push(f);
        }
        diags.extend(d);
    }
    // Functions for any type, once for each group of types they are called with.
    let mut done = std::collections::HashSet::new();
    let mut i = 0;
    while i < funcs.len() {
        for n in std::mem::take(&mut funcs[i].needs) {
            if !done.insert(n.name.clone()) {
                continue;
            }
            let (t, d) = check_need(&env, &n);
            for d in d {
                if !diags.iter().any(|o: &Diag| o.pos == d.pos && o.code == d.code) {
                    diags.push(d);
                }
            }
            if let Some(t) = t {
                funcs.extend(t.inner.iter().cloned());
                funcs.push(t);
            }
        }
        i += 1;
    }
    diags.extend(parallel_misuse(&funcs));
    // A broken function must not make its callers look wrong.
    diags.retain(|d| !(matches!(d.code, "E201" | "E216" | "E219" | "E227") && broken.iter().any(|b| d.msg.contains(&format!("`{b}`")))));
    diags.sort_by_key(|d| d.pos);
    diags.dedup();
    Checked { env, funcs, diags }
}

/// Functions that run in parallel cannot use the screen or read input.
fn parallel_misuse(funcs: &[TFunc]) -> Vec<Diag> {
    let mut starts: Vec<(String, Pos, &str)> = vec![];
    for f in funcs {
        crate::lower::walk_stmts(&f.body, &mut |e| {
            if let TK::Parallel(n, _) = &e.k {
                starts.push((n.clone(), e.pos, "in parallel"));
                // A function that is written in place.
                if let TK::Parallel(_, a) = &e.k
                    && let Some(TK::Closure(c, _) | TK::FnRef(c)) = a.get(1).map(|a| &a.k).filter(|_| n.is_empty())
                {
                    starts.last_mut().unwrap().0 = c.clone();
                }
            }
            if let TK::Inline("bg", a) = &e.k
                && let TK::Closure(n, _) = &a[0].k
            {
                starts.push((n.clone(), e.pos, "in the background"));
            }
        });
    }
    if starts.is_empty() {
        return vec![];
    }
    let by: HashMap<&str, &TFunc> = funcs.iter().map(|f| (f.name.as_str(), f)).collect();
    let mut out = vec![];
    for (n, pos, how) in starts {
        let (mut seen, mut todo, mut what) = (vec![n.clone()], vec![n.clone()], None);
        while let Some(f) = todo.pop().and_then(|n| by.get(n.as_str())) {
            crate::lower::walk_stmts(&f.body, &mut |e| match &e.k {
                TK::Call(c, _) | TK::Parallel(c, _) | TK::FnRef(c) | TK::Closure(c, _) if !seen.contains(c) => {
                    seen.push(c.clone());
                    todo.push(c.clone());
                }
                TK::Rt(s, _) if ["screen_", "draw_", "window_", "app_", "scene_"].iter().any(|p| s.starts_with(p)) => what = Some("draws on the screen"),
                TK::Rt(s, _) if s.starts_with("web_") || s.starts_with("page_") => what = Some("runs a web server"),
                TK::Rt("input", _) => what = Some("reads input"),
                _ => {}
            });
        }
        if let Some(w) = what {
            out.push(Diag::new("E227", pos, format!("{} {w}, so it cannot run {how}", if n.starts_with('<') { "this".into() } else { format!("`{n}`") })).hint("compute there, then draw or ask in `start`"));
        }
    }
    out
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
