//! What the commands in Kinetica (folder `commands`) cannot do themselves: make machine code and
//! run it, use LLVM, and read single keys. They ask with `kin.host(what, text)`.

use crate::names::{BUILTINS, STR_METHODS};
use crate::{inside, jit, kir, link, llvm};
use std::io::{BufRead, Read, Write};

/// They stand between the parts of a text, and between the fields of a part.
const SECTION: char = '\u{1}';
const FIELD: char = '\u{2}';

// ---- the compiler and the commands ----

/// Their code, made by itself: `kin parts seed compiler/seed.kin compiler/kin.seed`.
const SEED: &[u8] = include_bytes!("../../../compiler/kin.seed");

unsafe extern "system" {
    fn VirtualAlloc(at: *mut u8, size: usize, how: u32, access: u32) -> *mut u8;
    fn VirtualProtect(at: *mut u8, size: usize, access: u32, old: *mut u32) -> i32;
    fn SetConsoleCtrlHandler(f: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
}

/// Puts the code into memory and gives the address of its start.
fn load(seed: &[u8]) -> Option<usize> {
    let f = |i: usize| Some(u32::from_le_bytes(seed.get(4 * i..4 * i + 4)?.try_into().ok()?) as usize);
    let (entry, types, names, data, imports) = (f(0)?, seed.get(f(1)?..f(1)? + f(2)?)?, seed.get(f(3)?..f(3)? + f(4)?)?, f(5)?, f(6)?);
    let mut table = vec![];
    let syms: std::collections::HashMap<&str, usize> = kinrt::symbols().into_iter().map(|s| (s.0, s.2)).collect();
    for n in std::str::from_utf8(names).ok()?.split('\n').skip(1).filter(|n| !n.is_empty()) {
        table.push(kinrt::plain_symbol(n).or_else(|| syms.get(n.strip_prefix("rt_")?).copied())?);
    }
    if table.len() != imports || data < seed.len() {
        return None;
    }
    let base = unsafe {
        let base = VirtualAlloc(std::ptr::null_mut(), data + 8 * imports.max(1), 0x3000, 0x04);
        if base.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(seed.as_ptr(), base, seed.len());
        std::ptr::copy_nonoverlapping(table.as_ptr(), base.add(data).cast(), table.len());
        let mut old = 0;
        // From now on the code can run, but nothing can change it.
        if VirtualProtect(base, data, 0x20, &mut old) == 0 {
            return None;
        }
        base as usize
    };
    kinrt::set_own_types(types);
    Some(base + entry)
}

/// Runs the commands. They end the program themselves, or give one to run.
pub fn commands() -> Result<String, String> {
    kinrt::host::more(answer);
    kinrt::host::ask(load(SEED).ok_or("the compiler in this file is damaged")?)
}

// ---- programs ----

/// The parts of a text by their names.
struct Parts<'a>(Vec<Vec<&'a str>>);
impl<'a> Parts<'a> {
    fn new(t: &'a str) -> Self {
        Parts(t.split(SECTION).map(|s| s.split(FIELD).collect()).collect())
    }
    fn all(&self, name: &str) -> &[&'a str] {
        self.0.iter().find(|p| p[0] == name).map_or(&[], |p| &p[1..])
    }
    fn one(&self, name: &str) -> &'a str {
        self.all(name).first().copied().unwrap_or("")
    }
}

/// The table of types for the runtime; see `kinrt::set_types`.
fn type_bytes(lines: &str) -> Vec<u8> {
    let mut b = vec![0; 4];
    let mut count = 0u32;
    for l in lines.lines() {
        count += 1;
        let v: Vec<&str> = l.split('\t').collect();
        let int = |i: usize| v.get(i).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        let tag = int(0) as u8;
        b.push(tag);
        let num = |b: &mut Vec<u8>, n: u32| b.extend(n.to_le_bytes());
        let text = |b: &mut Vec<u8>, s: &str| {
            b.extend((s.len() as u32).to_le_bytes());
            b.extend(s.as_bytes());
        };
        match tag {
            5 | 6 => num(&mut b, int(1)),
            8 => {
                num(&mut b, int(1));
                num(&mut b, int(2));
            }
            7 => {
                text(&mut b, v[1]);
                num(&mut b, (v.len() as u32 - 2) / 2);
                for i in (2..v.len()).step_by(2) {
                    text(&mut b, v[i]);
                    num(&mut b, int(i + 1));
                }
            }
            9 => {
                text(&mut b, v[1]);
                let at = b.len();
                let (mut i, mut cases) = (2, 0);
                num(&mut b, 0);
                while i < v.len() {
                    text(&mut b, v[i]);
                    let n = int(i + 1);
                    num(&mut b, n);
                    for k in 0..n as usize {
                        text(&mut b, v[i + 2 + 2 * k]);
                        num(&mut b, int(i + 3 + 2 * k));
                    }
                    i += 2 + 2 * n as usize;
                    cases += 1;
                }
                b[at..at + 4].copy_from_slice(&u32::to_le_bytes(cases));
            }
            11 => {
                num(&mut b, v.len() as u32 - 1);
                (1..v.len()).for_each(|i| num(&mut b, int(i)));
            }
            _ => {}
        }
    }
    b[..4].copy_from_slice(&count.to_le_bytes());
    b
}

/// Machine code of a program; `entry` is the function where it begins. The tests of a file come
/// one after another with the same code, which is made only once.
fn prepare(p: &Parts, entry: &str) -> Result<usize, String> {
    type Last = (String, std::collections::HashMap<String, usize>);
    static LAST: std::sync::Mutex<Option<Last>> = std::sync::Mutex::new(None);
    kinrt::set_file(p.one("names"));
    kinrt::set_types(&type_bytes(p.one("types")));
    let mut last = LAST.lock().unwrap();
    if last.as_ref().is_none_or(|l| l.0 != p.one("code")) {
        let prog = kir::read(p.one("code")).ok_or("the code cannot be read; this is a mistake in Kinetica")?;
        *last = Some((p.one("code").into(), jit::compile(&prog)));
    }
    last.as_ref().unwrap().1.get(entry).copied().ok_or("the program has no beginning; this is a mistake in Kinetica".into())
}

/// Runs a program that the commands have made ready.
pub fn run(t: &str) -> Result<(), String> {
    let p = Parts::new(t);
    if p.0.iter().any(|p| p[0] == "stops") {
        let files = p.0.iter().filter(|p| p[0] == "file").map(|f| (f[1].to_string(), f[2].to_string())).collect();
        kinrt::debug::begin(files, p.all("stops").iter().filter_map(|n| Some((0, n.parse().ok()?))).collect());
    }
    if p.one("quiet") == "1" {
        // The documentation ends when nobody has read for an hour. Counted in naps, so that a
        // computer that slept does not end it.
        std::thread::spawn(|| {
            let mut quiet = 0;
            while quiet < 120 {
                std::thread::sleep(std::time::Duration::from_secs(30));
                quiet = if kinrt::visited() { 0 } else { quiet + 1 };
            }
            std::process::exit(0);
        });
    }
    let start = prepare(&p, "main")?;
    kinrt::set_args(p.all("args").iter().map(|a| a.to_string()).collect());
    kinrt::run_entry(start);
    Ok(())
}

/// Runs a part of a program, a test or a line of the shell; an error in it ends only that part.
fn attempt(t: &str) -> Result<(), String> {
    let p = Parts::new(t);
    let start = prepare(&p, p.one("entry"))?;
    let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
    let failed = tx.clone();
    kinrt::set_hook(Box::new(move |e| drop(failed.send(Some(e)))));
    std::thread::spawn(move || {
        kinrt::run_entry(start);
        let _ = tx.send(None);
    });
    let r = match p.one("seconds").parse() {
        Ok(s) => rx.recv_timeout(std::time::Duration::from_secs(s)).unwrap_or(Some(format!("it did not end in {s} seconds"))),
        Err(_) => rx.recv().unwrap_or(None),
    };
    kinrt::flush();
    r.map_or(Ok(()), Err)
}

fn build(t: &str, seed: bool) -> Result<(), String> {
    let p = Parts::new(t);
    let o = llvm::object(p.one("llvm")).map_err(|e| format!("cannot build: {e}"))?;
    let types = type_bytes(p.one("types"));
    let b = if seed { link::image(&o, &types, "", 0, 4096).map(|r| r.0) } else { link::link(&o, &types, p.one("names"), p.one("window") == "1") };
    let out = p.one("out");
    std::fs::write(out, b.map_err(|e| format!("cannot build: {e}"))?).map_err(|e| format!("cannot write {out}: {e}"))
}

// ---- answers ----

/// The functions and the methods of text that the runtime has.
fn table(all: &[(&str, &str, &str, &str)]) -> String {
    all.iter().map(|b| format!("{}|{}|{}|{}\n", b.0, b.1, b.2, b.3)).collect()
}

/// ctrl+c stops the running command, not the shell.
fn survive_ctrl_c(on: bool) {
    unsafe extern "system" fn keep(kind: u32) -> i32 {
        if kind <= 1 {
            kinrt::host::STOPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            kinrt::interrupt();
        }
        (kind <= 1) as i32
    }
    unsafe {
        // Whoever started us may have turned ctrl+c off, and our commands would inherit that.
        SetConsoleCtrlHandler(None, 0);
        SetConsoleCtrlHandler(Some(keep), on as i32);
    }
}

/// All whole lines that the input has by now, at least one; the rest at its end.
fn whole_lines() -> String {
    let mut s = std::io::stdin().lock();
    let mut b = vec![];
    loop {
        let n = {
            let t = s.fill_buf().unwrap_or(&[]);
            // What follows the last line end stays for the next time.
            let n = t.iter().rposition(|b| *b == b'\n').map_or(t.len(), |i| i + 1);
            b.extend(&t[..n]);
            n
        };
        s.consume(n);
        if n == 0 || b.ends_with(b"\n") {
            return String::from_utf8_lossy(&b).into_owned();
        }
    }
}

/// The name of the next key, or `=` and letters. "" when none comes in `ms`, `again` when the
/// screen has another size now.
fn key(ms: u64) -> String {
    use crossterm::event::{Event, KeyCode::*, KeyEventKind, KeyModifiers, poll, read};
    static NEXT: std::sync::Mutex<Option<crossterm::event::KeyEvent>> = std::sync::Mutex::new(None);
    let ctrl = |k: &crossterm::event::KeyEvent| k.modifiers.contains(KeyModifiers::CONTROL) && !k.modifiers.contains(KeyModifiers::ALT);
    let kept = NEXT.lock().unwrap().take();
    if kept.is_none() && !poll(std::time::Duration::from_millis(ms)).unwrap_or(true) {
        return "".into();
    }
    let k = match kept.map_or_else(read, |k| Ok(Event::Key(k))) {
        Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => k,
        Ok(_) => return "again".into(),
        Err(_) => return "end of input".into(),
    };
    let with = |n: &str| if ctrl(&k) { format!("ctrl+{n}") } else { n.into() };
    match k.code {
        Char(c) if ctrl(&k) => format!("ctrl+{}", c.to_lowercase()),
        Char(c) => {
            // A pasted text comes in one go.
            let mut t = format!("={c}");
            while poll(std::time::Duration::ZERO).unwrap_or(false) {
                match read() {
                    Ok(Event::Key(k)) if k.kind == KeyEventKind::Release => {}
                    Ok(Event::Key(k)) => match k.code {
                        Char(c) if !ctrl(&k) => t.push(c),
                        _ => {
                            *NEXT.lock().unwrap() = Some(k);
                            break;
                        }
                    },
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            t
        }
        Enter => "enter".into(),
        Esc => "esc".into(),
        Tab => "tab".into(),
        BackTab => "back tab".into(),
        Backspace => with("backspace"),
        Delete => "delete".into(),
        Home => "home".into(),
        End => "end".into(),
        Left => with("left"),
        Right => with("right"),
        Up => "up".into(),
        Down => "down".into(),
        _ => "other".into(),
    }
}

fn answer(what: &str, t: &str) -> String {
    let bad = |r: Result<(), String>| r.err().unwrap_or_default();
    match what {
        "version" => env!("CARGO_PKG_VERSION").into(),
        "names" => table(BUILTINS),
        "texts" => table(STR_METHODS),
        "symbols" => kinrt::symbols().iter().map(|s| format!("{} {}\n", s.0, s.1)).collect(),
        // The number of the first type and constant of the commands themselves.
        "own" => kinrt::OWN.to_string(),
        "inside" => inside::find(t).into_iter().map(|(n, t)| format!("{n}{FIELD}{t}")).collect::<Vec<_>>().join(&SECTION.to_string()),
        "try" => bad(attempt(t)),
        "build" => bad(build(t, false)),
        "seed" => bad(build(t, true)),
        "flush" => {
            kinrt::flush();
            String::new()
        }
        // Text without a new line after it.
        "write" => {
            kinrt::flush();
            let mut o = std::io::stdout().lock();
            let _ = o.write_all(t.as_bytes()).and_then(|_| o.flush());
            String::new()
        }
        "error" => {
            kinrt::flush();
            eprintln!("{t}");
            String::new()
        }
        // The whole input after `ok`, or nothing when it is no text.
        "input" => {
            let mut b = vec![];
            let _ = std::io::stdin().lock().read_to_end(&mut b);
            String::from_utf8(b).map_or(String::new(), |t| format!("ok{t}"))
        }
        "lines" => whole_lines(),
        "raw" if t == "on" => crossterm::terminal::enable_raw_mode().err().map_or(String::new(), |e| e.to_string()),
        "raw" => crossterm::terminal::disable_raw_mode().err().map_or(String::new(), |e| e.to_string()),
        "key" => key(t.parse().unwrap_or(0)),
        "width" => crossterm::terminal::size().map_or(80, |s| s.0).to_string(),
        "ctrl" => {
            survive_ctrl_c(t == "on");
            String::new()
        }
        _ => String::new(),
    }
}
