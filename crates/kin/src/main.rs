mod debugger;
mod diag;
mod edit;
mod front;
mod guide;
mod jit;
mod jobs;
mod kir;
mod link;
mod links;
mod live;
mod llvm;
mod names;
mod packages;
mod project;
mod shell;
mod session;
mod setup;
mod system;
mod tools;
mod words;
mod update;

use diag::Diag;
use project::fixes::{State, automatic};
use front::{Answer, Refused};
use project::{Sources, need_main};
use std::process::exit;

const HELP: &str = "Kinetica - a fast language for people and AI

  kin                      open the shell; there you can leave out `kin`
  kin into [FOLDER]        put Kinetica into a project: AGENTS.md for AI models and the
                           language itself in `.kin`; without a name into this folder
  kin install              the command `kin`, icons, a double click and the terminal for
                           this user of Windows; `kin install off` takes it back
  kin update               the newest release; `kin update back` returns to the one before
  kin run FILE [ARGS]      run a program
  kin debug FILE [LINE..]  stop before lines, look at variables, go on step by step
  kin build FILE [-o EXE]  make a fast, standalone .exe
  kin check FILE           check a program; prints OK or errors
  kin fix F1               apply one suggested fix; `kin fix all` applies the safe ones
  kin code [FILE]          the editor; --window opens it in a window of its own
  kin open FILE.kinx       run it and keep the window open, as a double click does
  kin convert FILE...      write old Kinetica code in the present language
  kin read FILE [NAME]     what is in a file, or one function of it
  kin edit FILE            put functions from input in the place of the old ones, and check;
                           `kin edit FILE drop NAME` takes one out
  kin short FILE [-w]      the same program with the fewest tokens; -w writes it to the file
  kin nice FILE [-w]       the same program, easy to read
  kin live FILE            check on every save
  kin live --stream FILE   read a program from input, report errors while it
                           is still being written, then save it to FILE
  kin learn [TOPIC]        what to know before writing; also takes a description
  kin doc [TOPIC]          the documentation, in the browser
  kin test [FILE] [WORD]   runs the tests in a file, tells only failures
  kin add NAME/PROJECT     a package from GitHub, or from a folder; `kin remove NAME`
  kin explain E204         more about one error
  kin do COMMAND           run any command of cmd, PowerShell or Kinetica: short output, the exit
                           code, never stuck; `kin bg`, `wait`, `out`, `stop` for long ones
  kin hook                 check after an AI agent edits a file (see `kin learn agents`)
";

/// A sentence for a person; a program or an AI agent gets the short word.
pub fn done(short: &str, sentence: &str) {
    use std::io::IsTerminal;
    println!("{}", if std::io::stdout().is_terminal() { sentence } else { short });
}
/// An error with colors, for a person.
fn colored(t: &str) -> String {
    use std::io::IsTerminal;
    if !std::io::stdout().is_terminal() || std::env::var_os("NO_COLOR").is_some() {
        return t.into();
    }
    let (first, rest) = t.split_once('\n').unwrap_or((t, ""));
    let mut p = first.splitn(3, ' ');
    let (code, place, msg) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
    let mut o = format!("\x1b[1;91m{code}\x1b[0m \x1b[90m{place}\x1b[0m \x1b[1m{msg}\x1b[0m");
    for l in rest.lines() {
        let (a, b) = l.split_once(": ").map_or(("", l), |x| x);
        o += &if a.is_empty() { format!("\n{b}") } else { format!("\n\x1b[94m{a}\x1b[0m: {b}") };
    }
    o
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    exit(2)
}

pub fn read(file: &str) -> String {
    match std::fs::read(file) {
        Ok(b) => String::from_utf8(b).unwrap_or_else(|_| die(&format!("{file} is not UTF-8 text"))).trim_start_matches('\u{feff}').to_string(),
        Err(e) => die(&format!("cannot read {file}: {e}")),
    }
}

pub fn load(file: &str) -> Sources {
    Sources::load(file, read(file))
}

/// All errors of a program. A file that is only imported needs no `main`.
pub fn problems(file: &str, c: &Answer) -> Vec<Diag> {
    let mut d = c.diags.clone();
    if std::path::Path::new(file).file_stem().is_some_and(|s| s == "main") || c.functions == 0 {
        d.extend(need_main(c));
    }
    d
}

/// Prints at most three errors, or `OK`. Returns true if there were none.
pub fn report(src: &Sources, d: &[Diag], ok: bool) -> bool {
    let mut st = State::for_file(&src.files[0].0);
    let ids = st.number(src, d);
    st.save();
    for (x, id) in d.iter().zip(ids).take(3) {
        println!("{}", colored(&x.render(&src.names(), id)));
    }
    if d.len() > 3 {
        println!("+{} more", d.len() - 3);
    }
    if d.is_empty() && ok {
        done("OK", &format!("No errors in {}", src.files[0].0));
    }
    d.is_empty()
}

/// Applies safe fixes until none is left. Returns the remaining errors.
pub fn fix_all(src: &mut Sources) -> Vec<Diag> {
    let file = src.files[0].0.clone();
    let check = |s: &Sources| problems(&file, &front::check("check", s));
    let mut d = check(src);
    let mut seen: Vec<Sources> = vec![];
    while !seen.contains(src) && seen.len() < 200 {
        seen.push(src.clone());
        let Some((_, e)) = d.iter().filter_map(|x| x.fix.as_ref()).find(|f| automatic(&f.1)) else { break };
        src.apply(e);
        d = check(src);
    }
    d
}

fn fix(which: &str, file: Option<&String>) -> bool {
    let file = match file {
        Some(f) => f.clone(),
        None => State::load().map(|s| s.file).unwrap_or_else(|| die("nothing to fix; run `kin check FILE` first")),
    };
    let mut src = load(&file);
    let old = src.clone();
    let d = if which == "all" {
        fix_all(&mut src)
    } else {
        let id: usize = which.trim_start_matches(['F', 'f']).parse().unwrap_or_else(|_| die("write `kin fix F1` or `kin fix all`"));
        let d = problems(&file, &front::check("check", &src));
        let mut st = State::for_file(&file);
        let ids = st.number(&src, &d);
        let Some(i) = ids.iter().position(|x| *x == Some(id)) else { die(&format!("F{id} does not exist (any more); run `kin check {file}`")) };
        st.save();
        src.apply(&d[i].fix.as_ref().unwrap().1);
        problems(&file, &front::check("check", &src))
    };
    for (n, o) in src.files.iter().zip(&old.files) {
        if n != o && std::fs::write(&n.0, &n.1).is_err() {
            die(&format!("cannot write {}", n.0));
        }
    }
    report(&src, &d, true)
}

/// Checks a program that is about to run and translates it: `code` for here, `llvm` for a file.
fn ready(mode: &str, src: &Sources) -> Answer {
    let a = front::check(mode, src);
    let mut d = a.diags.clone();
    d.extend(need_main(&a));
    if !report(src, &d, false) {
        exit(1);
    }
    a
}
fn code(src: &Sources) -> kir::Program {
    let mut p = ready("code", src).code.unwrap_or_else(|| die("this program cannot be translated"));
    p.entry = "main".into();
    p
}

fn run(file: &str, args: Vec<String>) {
    let src = load(file);
    start(&src, &code(&src), args);
}
fn start(src: &Sources, prog: &kir::Program, args: Vec<String>) {
    kinrt::set_file(&src.names().join("\t"));
    kinrt::set_args(args);
    kinrt::set_types(&prog.types);
    kinrt::run_entry(jit::compile(prog));
}

/// `kin debug main.kin 12 30 [-- words for the program]`: stops at these lines, or at the first one.
fn debug(args: &[String]) {
    let file = args.first().unwrap_or_else(|| die("which file? for example: kin debug main.kin"));
    let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let src = load(file);
    let stops = args[1..end].iter().map(|a| match a.parse::<i64>() {
        Ok(n) if n > 0 && n <= src.files[0].1.lines().count() as i64 => (0, n),
        _ => die(&format!("`{a}` is no line of {file}; words for the program come after --")),
    });
    kinrt::debug::begin(src.files.clone(), stops.collect());
    let a = front::check("debug", &src);
    if !report(&src, &need_main(&a).into_iter().chain(a.diags.clone()).collect::<Vec<_>>(), false) {
        exit(1);
    }
    let mut prog = a.code.unwrap_or_else(|| die("this program cannot be translated"));
    prog.entry = "main".into();
    start(&src, &prog, args.get(end + 1..).unwrap_or(&[]).to_vec());
}

/// Runs every `test "name"` of a file, or of all files in this folder. Only failures are told.
fn test(file: Option<&str>, word: String) -> i32 {
    let files: Vec<String> = match file {
        Some(f) => vec![f.into()],
        None => std::fs::read_dir(".").into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| is_program(n)).collect(),
    };
    let (mut good, mut bad) = (0, 0);
    for f in files {
        let src = load(&f);
        if file.is_none() && !src.files[0].1.lines().any(|l| l.starts_with("test \"")) {
            continue;
        }
        let a = front::check("test", &src);
        if !report(&src, &a.diags, false) {
            return 1;
        }
        let Some(mut prog) = a.code else { die("this program cannot be translated") };
        kinrt::set_file(&src.names().join("\t"));
        for n in a.tests.into_iter().filter(|n| n.contains(&word)) {
            prog.entry = format!("test {n}");
            kinrt::set_types(&prog.types);
            let addr = jit::compile(&prog);
            let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
            let failed = tx.clone();
            kinrt::set_hook(Box::new(move |e| drop(failed.send(Some(e)))));
            std::thread::spawn(move || {
                kinrt::run_entry(addr);
                let _ = tx.send(None);
            });
            let r = rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap_or(Some("it did not end in 60 seconds".into()));
            kinrt::flush();
            match r {
                None => good += 1,
                Some(e) => {
                    bad += 1;
                    println!("FAILED {n}\n  {e}");
                }
            }
        }
    }
    match (good, bad) {
        (0, 0) => println!("there are no tests; write one: `test \"adds\"` and below it `expect 1 + 1 == 2`"),
        (1, 0) => done("OK 1 tests", "1 test passed"),
        (g, 0) => done(&format!("OK {g} tests"), &format!("All {g} tests passed")),
        (g, b) => println!("{b} failed, {g} passed"),
    }
    (bad > 0) as i32
}

fn build(args: &[String]) {
    let mut file = None;
    let mut out = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => out = it.next().cloned(),
            // Built programs are always optimized.
            "--release" => {}
            _ => file = Some(a.as_str()),
        }
    }
    let file = file.unwrap_or_else(|| die("which file? for example: kin build main.kin"));
    let src = load(file);
    let a = ready("llvm", &src);
    let ir = a.ir;
    if std::env::var_os("KIN_DUMP").is_some() {
        eprintln!("{ir}");
    }
    // Every function is declared at the top; only calls count.
    let uses = |s: &str| ir.lines().any(|l| !l.starts_with("declare") && l.contains(s));
    let windowed = (uses("@rt_window_") || uses("@rt_app_") && !uses("@rt_app_terminal")) && !uses("@rt_screen_") && !uses("@rt_shell_") && !uses("@rt_input");
    let exe = llvm::object(&ir).and_then(|o| link::link(&o, &front::type_bytes(a.types.iter().map(|s| s.as_str())), &src.names().join("\t"), windowed)).unwrap_or_else(|e| die(&format!("cannot build: {e}")));
    let out = out.unwrap_or_else(|| std::path::Path::new(file).with_extension("exe").to_string_lossy().into_owned());
    if let Err(e) = std::fs::write(&out, &exe) {
        die(&format!("cannot write {out}: {e}"));
    }
    let kb = exe.len() / 1024;
    done(&format!("OK {out} ({kb} KB)"), &format!("Built {out}, {kb} KB"));
}

/// Runs a program that was opened with a double click: its window must not vanish with the message.
fn open(args: &[String]) -> i32 {
    let Some(file) = args.first() else { die("which file? for example: kin open start.kinx") };
    let path = std::path::absolute(file).unwrap_or_else(|_| file.into());
    let mut c = std::process::Command::new(std::env::current_exe().unwrap());
    c.arg("run").arg(&path).args(&args[1..]);
    // Like a .bat file, the program works in its own folder.
    if let Some(d) = path.parent().filter(|d| d.is_dir()) {
        c.current_dir(d);
    }
    let code = c.status().map_or(1, |s| s.code().unwrap_or(1));
    println!("\n{} Enter closes this window.", if code == 0 { "Done." } else { "Stopped by an error." });
    let _ = std::io::stdin().read_line(&mut String::new());
    code
}

/// The editor, a program in Kinetica: in this terminal, or in a window of its own.
fn code_editor(mut args: Vec<String>) {
    const EDITOR: &str = include_str!("../../../examples/editor.kin");
    if args.first().is_some_and(|a| a == "--window") && std::env::var_os("KIN_WINDOW").is_none() && std::env::var_os("KIN_CODE").is_none() {
        // The window goes on without the console it was started from.
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.arg("code").args(&args).env("KIN_CODE", "1").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        if let Err(e) = c.spawn() {
            die(&format!("cannot open the editor: {e}"));
        }
        return;
    }
    if let Some(f) = args.iter_mut().rfind(|a| !a.starts_with("--")) {
        *f = std::path::absolute(&*f).map_or(f.clone(), |p| p.to_string_lossy().into_owned());
        // The terminal panel begins in the folder that is open.
        let p = std::path::Path::new(&*f);
        let _ = std::env::set_current_dir(if p.is_dir() { p } else { p.parent().unwrap_or(p) });
    }
    let src = Sources::load("editor.kin", EDITOR.replace('\r', ""));
    start(&src, &code(&src), args);
}

/// Programs, and scripts, which a double click runs.
pub fn is_program(name: &str) -> bool {
    name.ends_with(".kin") || name.ends_with(".kinx")
}

/// Writes files of the first version of the language in the present one.
fn convert(files: &[String]) -> i32 {
    if files.is_empty() {
        die("which files? for example: kin convert main.kin");
    }
    for f in files {
        let old = read(f);
        let new = text(front::tool(if f.ends_with(".md") { "page" } else { "convert" }, &old, &[]));
        if new == old {
            println!("{f}: nothing to change");
        } else if std::fs::write(f, new).is_err() {
            die(&format!("cannot write {f}"));
        } else {
            done(&format!("OK {f}"), &format!("Converted {f}"));
        }
    }
    0
}

/// Opens the documentation in the browser. It is a website in Kinetica (docs/site.kin), a part of
/// `kin.exe`; a process without a window serves it, and ends when nobody has read for an hour.
fn doc(topic: &str) {
    const BOOK: &str = include_str!("../../../docs/book.txt");
    let path = [format!("/{topic}"), format!("/ref/{topic}")].into_iter().find(|p| BOOK.contains(&format!("=== {p}\n"))).unwrap_or("/".into());
    if std::env::var_os("KIN_WEB").is_some() {
        return serve_doc(0);
    }
    // Our own server answers this request in a way that no other one does.
    let ours = |port: u16| {
        let a = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let Ok(mut c) = std::net::TcpStream::connect_timeout(&a, std::time::Duration::from_millis(300)) else { return false };
        let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(2)));
        let mut b = [0; 12];
        use std::io::{Read, Write};
        c.write_all(b"GET /_kin HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").is_ok() && c.read_exact(&mut b).is_ok() && b.ends_with(b"405")
    };
    // The number belongs to the version, so that a new `kin` does not show old pages.
    let first = 5400 + (BOOK.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 900) as u16;
    let port = (first..first + 20).find(|p| ours(*p) || std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok()).unwrap_or_else(|| die("no free port"));
    if !ours(port) {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap_or_else(|_| "kin".into()));
        c.args(["doc-server", &port.to_string()]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        if c.spawn().is_err() || !(0..100).any(|_| ours(port) || { std::thread::sleep(std::time::Duration::from_millis(50)); false }) {
            die("cannot start the documentation");
        }
    }
    let url = format!("http://127.0.0.1:{port}{path}");
    println!("{url}");
    if std::env::var_os("KIN_NO_BROWSER").is_none() {
        let _ = std::process::Command::new("explorer").arg(&url).spawn();
    }
}
fn serve_doc(port: u16) {
    const SITE: &str = include_str!("../../../docs/site.kin");
    const BOOK: &str = include_str!("../../../docs/book.txt");
    std::thread::spawn(|| {
        // Counted in naps, so that a computer that slept does not end it.
        let mut quiet = 0;
        while quiet < 120 {
            std::thread::sleep(std::time::Duration::from_secs(30));
            quiet = if kinrt::visited() { 0 } else { quiet + 1 };
        }
        exit(0);
    });
    let src = Sources::load("site.kin", SITE.replace('\r', ""));
    let prog = code(&src);
    start(&src, &prog, vec!["serve".into(), BOOK.into(), port.to_string()]);
}

/// Writes a file whole or not at all, with the line ends it had.
fn put(file: &str, old: &str, new: &str) {
    let new = if old.contains("\r\n") { new.replace('\r', "").replace('\n', "\r\n") } else { new.to_string() };
    if new == old {
        return;
    }
    let part = format!("{file}.part");
    if let Err(e) = std::fs::write(&part, new).and_then(|_| std::fs::rename(&part, file)) {
        let _ = std::fs::remove_file(&part);
        die(&format!("cannot write {file}: {e}"));
    }
}

fn words(v: &[String]) -> Vec<&str> {
    v.iter().map(|s| s.as_str()).collect()
}
/// What a tool made; it cannot go on without.
fn text(r: Result<String, Refused>) -> String {
    r.unwrap_or_else(|e| match e {
        Refused::Error(d) => die(&d.render(&["input"], None)),
        Refused::Words(e) => die(&e),
    })
}

fn form_file(short: bool, args: &[String]) -> i32 {
    let write = args.iter().any(|a| a == "-w");
    let files: Vec<&String> = args.iter().filter(|a| *a != "-w").collect();
    if files.is_empty() {
        die("which file? for example: kin short main.kin");
    }
    let mut bad = 0;
    for f in files {
        let old = read(f);
        let errors = |s: &str| front::check("check", &Sources::load(f, s.to_string())).diags.len();
        // `()` is left out only if the program still means the same to the checker.
        let how = if short { "short" } else { "nice" };
        let mut new = front::tool(how, &old, if short { &["drop"] } else { &[] });
        if short && new.as_ref().is_ok_and(|s| errors(s) != errors(&old)) {
            new = front::tool(how, &old, &[]);
        }
        match new {
            Ok(s) if write => put(f, &old, &s),
            Ok(s) => print!("{s}"),
            Err(Refused::Error(d)) => {
                report(&Sources::load(f, old), &[d], false);
                bad = 1;
            }
            Err(Refused::Words(e)) => die(&e),
        }
    }
    bad
}

fn edit_file(file: &str, args: &[String]) -> i32 {
    let old = if std::path::Path::new(file).exists() { read(file) } else { String::new() };
    let plain = old.replace('\r', "");
    let new = if args.first().is_some_and(|a| a == "drop") {
        text(front::tool("cut", &plain, &words(&args[1..])))
    } else {
        let mut s = String::new();
        if std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).is_err() {
            die("the input is not UTF-8 text");
        }
        match front::tool("edit", &plain, &[&s]) {
            Ok(n) => n,
            Err(Refused::Words(e)) => die(&e),
            Err(Refused::Error(d)) => {
                // Nothing is written; the place is in what came in.
                println!("{}\nnot written", d.render(&["input"], None));
                return 1;
            }
        }
    };
    put(file, &old, &new);
    let src = load(file);
    !report(&src, &problems(file, &front::check("check", &src)), true) as i32
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = || args.get(1).map(|s| s.as_str()).unwrap_or_else(|| die("which file? for example: kin run main.kin"));
    match args.first().map(|s| s.as_str()) {
        None => {
            setup::offer();
            exit(shell::repl(None))
        }
        Some("run") => run(file(), args[2..].to_vec()),
        Some("debug") => debug(&args[1..]),
        Some("debug-server") => debugger::serve(),
        Some("check") if args.get(2).is_some_and(|a| a == "--editor") => debugger::check(file()),
        Some("check") => {
            let f = file();
            let src = load(f);
            if !report(&src, &problems(f, &front::check("check", &src)), true) {
                exit(1);
            }
        }
        Some("fix") => {
            let which = args.get(1).unwrap_or_else(|| die("write `kin fix F1` or `kin fix all`"));
            // `kin fix FILE` means everything in that file.
            let ok = if is_program(which) { fix("all", Some(which)) } else { fix(which, args.get(2)) };
            exit(!ok as i32)
        }
        Some("open") => exit(open(&args[1..])),
        Some("code") => code_editor(args[1..].to_vec()),
        Some("convert") => exit(convert(&args[1..])),
        Some("live") => {
            let time = args.iter().any(|a| a == "--time");
            let stream = args.iter().any(|a| a == "--stream");
            let f = args[1..].iter().find(|a| !a.starts_with("--")).unwrap_or_else(|| die("which file? for example: kin live main.kin"));
            if stream { exit(!live::stream(f) as i32) } else { live::watch(f, time) }
        }
        Some("test") => exit(test(args.get(1).map(|s| s.as_str()), args.get(2..).unwrap_or(&[]).join(" "))),
        Some("build") => build(&args[1..]),
        Some("add") => packages::add(&args[1..]).unwrap_or_else(|e| die(&e)),
        Some("remove") => packages::remove(args.get(1).unwrap_or_else(|| die("which package? for example: kin remove shapes"))).unwrap_or_else(|e| die(&e)),
        Some("parts") => {
            let f = args.get(2).unwrap_or_else(|| die("which file? for example: kin parts llvm main.kin"));
            let o = match file() {
                "llvm" => ready("llvm", &load(f)).ir,
                "ask" => front::request("code", &load(f)),
                "errors" => {
                    let s = load(f);
                    front::check("check", &s).diags.iter().map(|d| d.render(&s.names(), Some(0)) + "\n").collect()
                }
                "seed" => {
                    let b = front::seed(&load(f)).unwrap_or_else(|e| die(&e));
                    let to = args.get(3).unwrap_or_else(|| die("where to? for example: kin parts seed compiler/seed.kin compiler/kin.seed"));
                    std::fs::write(to, &b).unwrap_or_else(|e| die(&format!("cannot write {to}: {e}")));
                    return println!("OK {to} ({} KB)", b.len() / 1024);
                }
                _ => die("a part is ask, errors, llvm or seed"),
            };
            match args.get(3) {
                Some(to) => std::fs::write(to, o).unwrap_or_else(|e| die(&format!("cannot write {to}: {e}"))),
                None => print!("{o}"),
            }
        }
        Some(w @ ("short" | "nice")) => exit(form_file(w == "short", &args[1..])),
        Some("read") => print!("{}", text(front::tool("read", &read(file()), &words(&args[2..])))),
        Some("edit") => exit(edit_file(file(), &args[2..])),
        Some("into") => setup::into(args.get(1).map(|s| s.as_str())).unwrap_or_else(|e| die(&e)),
        Some("install") => match args.get(1).map(|s| s.as_str()) {
            None => setup::install(),
            Some("off") => setup::remove(),
            Some(_) => Err("kin install   or   kin install off".into()),
        }
        .unwrap_or_else(|e| die(&e)),
        Some("update") => update::update(&args[1..]).unwrap_or_else(|e| die(&e)),
        Some("new") => die("a project is made with `kin into NAME`"),
        Some("doubleclick") => die("`kin install` does this now: a double click runs .kinx"),
        Some("learn") => print!("{}", guide::learn(&args[1..].join(" "))),
        Some("explain") => {
            let c = args.get(1).unwrap_or_else(|| die("which error? for example: kin explain E204"));
            println!("{}", guide::explain(c).unwrap_or_else(|| die(&format!("no error is called {c}"))));
        }
        // One of our short commands inside a line for `cmd`; they exist only in our shell.
        Some("word") if std::env::var_os("KIN_SHELL").is_some() => {
            // `-in`: the text comes from the command before `|`.
            let input = args.get(2).is_some_and(|a| a == "-in");
            exit(!words::run_with(file(), &args[2 + input as usize..], input) as i32)
        }
        Some("do") => exit(jobs::run_do(&args[1..])),
        Some(w @ ("bg" | "jobs" | "wait" | "out" | "stop")) => exit(jobs::run(w, &args[1..])),
        Some("job") => exit(jobs::job(file().parse().unwrap_or(0))),
        Some("doc") => doc(args.get(1).map_or("", |s| s)),
        Some("doc-server") => serve_doc(file().parse().unwrap_or(0)),
        Some("hook") => exit(live::hook()),
        Some("help" | "--help" | "-h") => print!("{HELP}"),
        Some("version" | "--version") => println!("kin {}", env!("CARGO_PKG_VERSION")),
        Some(x) => {
            let all = system::OWN.iter().chain(&["do", "bg", "jobs", "wait", "out", "stop", "hook", "help"]).copied();
            die(&match names::closest(x, all) {
                Some(m) => format!("no command `{x}`; did you mean `kin {m}`?"),
                None => format!("no command `{x}`"),
            })
        },
    }
}
