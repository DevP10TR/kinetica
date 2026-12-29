//! The interactive shell. Definitions and variables stay between entries.

use crate::diag::Diag;
use crate::edit::{Editor, Entry};
use crate::front::{self, Def, Variable};
use crate::project::split;
use crate::project::Sources;
use crate::system::{self, Kind};
use std::io::{BufRead, IsTerminal, Write};
use std::sync::mpsc;

const SLOTS: usize = 1 << 16;

pub struct Shell {
    /// Source of every definition, by name.
    defs: Vec<Def>,
    vars: Vec<Variable>,
    next: usize,
    slots: *mut i64,
    /// The types so far, as the compiler writes them, and their lines in the table.
    codes: Vec<String>,
    types: Vec<String>,
    /// Lines of types whose things have changed since. Running code may still use them.
    old: Vec<String>,
}

fn show(d: &[Diag]) {
    for x in d.iter().take(3) {
        println!("{}", x.render(&["shell"], None));
        if let Some((l, _)) = &x.fix {
            println!("  try: {l}");
        }
    }
}

/// Whether a type, as the compiler writes it, has the thing or kind `name` in it: `LSPoint;`.
fn mentions(ty: &str, name: &str) -> bool {
    let mut rest = ty;
    while let Some(i) = rest.find(['S', 'K', 'A']) {
        let (n, more) = rest[i + 1..].split_once(';').unwrap_or((&rest[i + 1..], ""));
        if n == name {
            return true;
        }
        rest = more;
    }
    false
}

/// The compiler made a mistake; what the shell has stays as it was.
fn stopped(e: String) -> Result<bool, Vec<Diag>> {
    println!("the compiler stopped: {e}\nthis is a mistake in Kinetica, not in your line");
    Ok(false)
}

impl Default for Shell {
    fn default() -> Self {
        let slots = Box::leak(vec![0i64; SLOTS].into_boxed_slice()).as_mut_ptr();
        Shell { defs: vec![], vars: vec![], next: 0, slots, codes: vec![], types: vec![], old: vec![] }
    }
}

impl Shell {
    /// Runs one entry. Returns false if it failed.
    pub fn eval(&mut self, src: &str) -> bool {
        let first = src.split(|c: char| !c.is_alphabetic()).next().unwrap_or("");
        let r = if ["to", "thing", "kind", "use", "fn", "struct", "enum", "const", "def", "class", "import"].contains(&first) {
            self.define(src)
        } else {
            self.run(src)
        };
        match r {
            Ok(ok) => ok,
            Err(d) => {
                show(&d);
                false
            }
        }
    }

    /// Defines everything that a file contains.
    fn import(&mut self, line: &str) -> Result<bool, Vec<Diag>> {
        let mut s = Sources::load("shell", format!("{line}\n"));
        if !s.missing.is_empty() {
            return Err(s.missing);
        }
        let c = front::check("check", &s);
        if !c.diags.is_empty() {
            for d in c.diags.iter().take(3) {
                println!("{}", d.render(&s.names(), None));
            }
            return Ok(false);
        }
        s.files.remove(0);
        let mut text = String::new();
        for c in s.files.iter().flat_map(|f| split(&f.1)) {
            if !crate::project::is_start(&c.text) && !c.text.starts_with("use ") {
                text += &c.text;
                text.push('\n');
            }
        }
        self.define(&text)
    }

    fn define(&mut self, src: &str) -> Result<bool, Vec<Diag>> {
        let a = match front::define(&self.defs, src) {
            Ok(a) => a,
            Err(e) => return stopped(e),
        };
        if !a.diags.is_empty() {
            return Err(a.diags);
        }
        if a.uses {
            return self.import(src.trim());
        }
        let is_type = |d: &&Def| d.fresh && (d.sort == "thing" || d.sort == "kind");
        for d in a.defs.iter().filter(|d| d.fresh) {
            // Old values of a changed thing have the wrong layout.
            self.vars.retain(|v| {
                let gone = mentions(&v.ty, &d.name) || v.name == d.name;
                if gone {
                    println!("note: `{}` is gone, because `{}` changed", v.name, d.name);
                }
                !gone
            });
        }
        if a.defs.iter().any(|d| is_type(&d)) {
            // From now on every type gets a new number; the old ones keep their meaning.
            self.old.append(&mut self.types);
            self.codes.clear();
        }
        self.defs = a.defs;
        Ok(true)
    }

    fn run(&mut self, src: &str) -> Result<bool, Vec<Diag>> {
        let a = match front::entry(&self.defs, &self.vars, self.next, self.slots as i64, self.old.len(), &self.codes, src) {
            Ok(a) => a,
            Err(e) => return stopped(e),
        };
        let (Some(mut prog), true) = (a.code, a.diags.is_empty()) else { return Err(a.diags) };
        let new = a.vars;
        if self.next + new.len() > SLOTS {
            println!("the shell is out of variables; start a new one");
            return Ok(false);
        }
        (self.codes, self.types) = (a.codes, a.types);
        prog.entry = "<shell>".into();
        kinrt::set_types(&front::type_bytes(self.old.iter().chain(&self.types).map(|s| s.as_str())));
        let addr = crate::jit::compile(&prog);
        let (tx, rx) = mpsc::channel::<Option<String>>();
        let tx2 = tx.clone();
        kinrt::set_hook(Box::new(move |e| drop(tx2.send(Some(e)))));
        std::thread::spawn(move || {
            kinrt::run_entry(addr);
            let _ = tx.send(None);
        });
        match rx.recv() {
            Ok(Some(e)) => {
                kinrt::flush();
                println!("{e}");
                Ok(false)
            }
            _ => {
                // New variables count only once the entry has finished.
                self.next += new.len();
                for v in new {
                    self.vars.retain(|o| o.name != v.name);
                    self.vars.push(v);
                }
                Ok(true)
            }
        }
    }
}

const HELP: &str = "Files       show, show FILE         what is in the folder, the text of a file
            go FOLDER, go back, up  change the folder
            add FOLDER              make a folder
            copy, move, name, bin   copy, move, rename, put into the recycle bin
            find TEXT, files NAME   look inside of files, look for a file; `size`
            open FILE               in its program; also a folder or an address
Terminal    clear                   an empty screen (also Ctrl+L); `exit` ends
            link git python         add programs from Windows; link NAME = FILE for any file
            links, unlink NAME      what is added, take one away
Background  bg COMMAND, bg          run it in the background, what runs
            wait 1, out 1, stop 1   wait for it, its output, end it; `wait 5s` is a pause
Computer    programs, end NAME      what runs, end it
            net, net ADDRESS        the network, does it answer
            get ADDRESS [FILE]      fetch from the internet
            now, info, set          time, the computer, variables
Kinetica    run, check, build, fix, live, new, test, learn, doc, short, nice
            x = 5, 2 + 2, to ...    code; an empty line ends a block
Between     show | find kin, find error > a.txt
";

impl Shell {
    fn is_name(&self, n: &str) -> bool {
        self.vars.iter().any(|v| v.name == n) || self.defs.iter().any(|d| d.name == n)
    }
}

/// Red after a command that failed.
fn wave(code: i32) -> &'static str {
    if code == 0 { "\x1b[1;94m" } else { "\x1b[1;91m" }
}

/// Set for a job that a person started in our shell.
pub const OWN_ONLY: &str = "KIN_OWN";

/// Reads lines from a person, a program or a script, and runs them. Returns the last exit code.
pub fn repl(script: Option<Vec<String>>) -> i32 {
    kinrt::set_file("shell");
    // `kin do` runs everything for an AI agent; a person gets our own commands and links.
    let own = std::env::var_os("KIN_ALL").is_none() && (script.is_none() || std::env::var(OWN_ONLY).is_ok_and(|v| v == "1"));
    unsafe { std::env::remove_var(OWN_ONLY) };
    let mut script = script.map(|s| s.into_iter());
    let tty = script.is_none() && std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if tty {
        println!("\x1b]0;Kinetica\x07\x1b[1;94m~\x1b[0m Kinetica {}", env!("CARGO_PKG_VERSION"));
    }
    let mut sh = Shell::default();
    let mut ed = Editor::default();
    let mut ps = crate::session::Session::default();
    let mut code = 0;
    // Tasks that ended before the last command were already seen.
    let mut seen = std::time::SystemTime::now();
    // How many tasks the title of the tab tells about.
    let told = std::cell::Cell::new(0);
    loop {
        let here = format!("{} ", crate::words::tidy(system::here().as_ref()));
        let before = seen;
        // Without a person there is no prompt; the lines come from a file or a program.
        let mut read = |p: &str, sh: &Shell| -> Entry {
            if tty {
                let known: Vec<String> = sh.vars.iter().map(|v| v.name.clone()).chain(crate::links::all().into_iter().map(|l| l.0)).chain(sh.defs.iter().map(|d| d.name.clone())).collect();
                let place = if p == "~ " { here.as_str() } else { "" };
                // Our own terminal has a list of the tasks at the top.
                let show = p == "~ " && std::env::var_os("KIN_ICONS").is_none();
                let title = |w| {
                    // The tab at the top tells what runs, with the moving ring of Windows Terminal.
                    let (lines, on) = crate::jobs::below(before, w);
                    if told.replace(on) != on {
                        if on == 0 {
                            print!("\x1b]0;Kinetica\x07\x1b]9;4;0;0\x07");
                        } else {
                            print!("\x1b]0;Kinetica · {on} bg\x07\x1b]9;4;3;0\x07");
                        }
                    }
                    lines
                };
                return ed.line(&|w| if show { title(w) } else { vec![] }, place, p, wave(code), &|t| system::names(t, &known));
            }
            if let Some(s) = &mut script {
                return s.next().map_or(Entry::End, Entry::Line);
            }
            let mut s = String::new();
            // The lock is released at once, so that programs can read input too.
            match std::io::stdin().lock().read_line(&mut s) {
                Ok(n) if n > 0 => Entry::Line(s.trim_end().to_string()),
                _ => Entry::End,
            }
        };
        let mut line = match read("~ ", &sh) {
            Entry::Line(l) => l,
            Entry::Stop => continue,
            Entry::End => break,
        };
        seen = std::time::SystemTime::now();
        match line.trim() {
            "" => continue,
            "exit" | "quit" => break,
            l if l.starts_with("exit ") && l[5..].trim().parse::<i32>().is_ok() => {
                code = l[5..].trim().parse().unwrap();
                break;
            }
            "help" | "?" => {
                print!("{HELP}");
                continue;
            }
            "clear" | "cls" => {
                if tty {
                    print!("\x1b[2J\x1b[3J\x1b[H");
                }
                continue;
            }
            _ => {}
        }
        if let Some(c) = crate::links::command(&line) {
            code = c;
            continue;
        }
        let linked = crate::links::find(&line);
        // `git log | find fix`: more than the link itself.
        let piped = own && linked.is_some() && !system::joints(&line).is_empty();
        let linked = linked.filter(|_| !piped);
        // The user has set what stands in a link, so there everything is allowed.
        let mut own = own;
        if let Some(crate::links::Run::Line(l)) = &linked {
            line = l.clone();
            own = false;
        }
        let linked = match linked {
            Some(crate::links::Run::File(p, rest)) => {
                if p.is_dir() {
                    code = !crate::words::go(&p) as i32;
                    continue;
                }
                line = format!("\"{}\"{rest}", p.display());
                let end = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
                Some(match end.as_str() {
                    "kin" => Kind::Own,
                    "ps1" => {
                        line = format!("& {line}");
                        Kind::PowerShell
                    }
                    _ => Kind::Cmd(Some(p)),
                })
            }
            _ => None,
        };
        if linked.is_none() && system::is_folder(&line) {
            code = !crate::words::go(&crate::words::full(line.trim())) as i32;
            continue;
        }
        let kind = linked.unwrap_or_else(|| if piped { Kind::Pipe } else if own { system::own_kind(&line, &|n| sh.is_name(n)) } else { system::kind(&line, &|n| sh.is_name(n)) });
        if kind != Kind::Code {
            let _ = std::io::stdout().flush();
            if kind == Kind::PowerShell {
                while system::open_brackets(&line)
                    && let Entry::Line(l) = read(">> ", &sh)
                {
                    line += "\n";
                    line += &l;
                }
            }
            system::survive_ctrl_c(true);
            let (word, rest) = system::first(line.trim());
            let one = |ok: bool| !ok as i32;
            let names = || sh.vars.iter().map(|v| v.name.clone()).chain(sh.defs.iter().map(|d| d.name.clone())).chain(crate::links::all().into_iter().map(|l| l.0));
            let strange = |w: &str| {
                println!("{}", system::unknown(w, names()));
                127
            };
            code = match kind {
                Kind::Word if word == "bg" && !rest.trim().is_empty() => {
                    let line = rest.trim();
                    if own && crate::links::find(line).is_none() && system::own_kind(line, &|n| sh.is_name(n)) == Kind::Unknown {
                        strange(system::first(line).0)
                    } else {
                        match crate::jobs::start_as(line, own) {
                            Ok(n) => {
                                println!("bg {n}");
                                0
                            }
                            Err(e) => {
                                println!("{e}");
                                1
                            }
                        }
                    }
                }
                Kind::Pipe => system::pipe(line.trim()).unwrap_or_else(|w| strange(&w)),
                Kind::Word if ["wait", "out"].contains(&word) => crate::jobs::run(word, &crate::words::split(rest)),
                Kind::Word => one(crate::words::run(word, &crate::words::split(rest))),
                Kind::Own => system::own(&line),
                Kind::Cd => one(system::cd(&line)),
                Kind::Cmd(p) => system::cmd(&line, p),
                Kind::PowerShell => ps.run(&line, "").unwrap_or(1),
                _ if own => strange(word),
                _ => {
                    // PowerShell may know it: a function, an alias, a command of a module.
                    let plain = word.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
                    let names = sh.vars.iter().map(|v| v.name.clone()).chain(sh.defs.iter().map(|d| d.name.clone()));
                    let meant = system::meant(word, names);
                    // Starting PowerShell takes a while; a plain typing mistake is not worth it.
                    let ask = plain && (ps.on() || meant.is_none());
                    ask.then(|| ps.run(&line, word)).flatten().unwrap_or_else(|| {
                        match meant {
                            Some(m) => println!("no command `{word}`; did you mean `{m}`?"),
                            None => println!("no command `{word}`"),
                        }
                        127
                    })
                }
            };
            system::survive_ctrl_c(false);
            if tty {
                // A program may have changed the title and left a color behind.
                print!("\x1b[0m\x1b]0;Kinetica\x07");
                told.set(0);
            }
            continue;
        }
        let mut src = line.clone();
        let word = line.split_whitespace().next().unwrap_or("");
        let open = |s: &str| {
            s.matches(['(', '[', '{']).count() > s.matches([')', ']', '}']).count()
        };
        let block = ["to", "thing", "kind", "each", "repeat", "fn", "struct", "enum", "match", "if", "while", "for"].contains(&word);
        let mut stop = false;
        while block || open(&src) {
            match read("... ", &sh) {
                Entry::Line(l) if block && l.trim().is_empty() => break,
                Entry::Line(l) => {
                    src += "\n";
                    src += &l;
                }
                Entry::Stop => {
                    stop = true;
                    break;
                }
                Entry::End => break,
            }
        }
        if !stop {
            system::survive_ctrl_c(true);
            code = !sh.eval(&src) as i32;
            system::survive_ctrl_c(false);
        }
    }
    kinrt::flush();
    code
}
