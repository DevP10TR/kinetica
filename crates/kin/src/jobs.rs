//! Commands that run in the background, and `kin do`, which gives an AI agent a whole
//! shell in one call: never stuck, and with output that is short enough to read.
//!
//! A job is a few files in the temporary folder: `N.txt` the command, `N.log` what it
//! prints, `N.run` held open while it runs, `N.end` its exit code, `N.seen` how much was shown.

use crate::shell;
use std::fs::{File, read_to_string, write};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Agents usually give up on a command after two minutes.
const PATIENCE: u64 = 100;
const LINES: usize = 60;
const WIDTH: usize = 400;

fn dir() -> PathBuf {
    std::env::temp_dir().join("kin-jobs")
}
fn file(n: usize, end: &str) -> PathBuf {
    dir().join(format!("{n}.{end}"))
}
fn all() -> Vec<usize> {
    let mut v: Vec<usize> = std::fs::read_dir(dir()).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".log")?.parse().ok()).collect();
    v.sort();
    v
}
fn running(n: usize) -> bool {
    // The job holds this file so that nobody else can write to it.
    let p = file(n, "run");
    p.exists() && File::options().write(true).open(p).is_err()
}
fn code(n: usize) -> Option<i32> {
    read_to_string(file(n, "end")).ok()?.trim().parse().ok()
}
fn command(n: usize) -> String {
    read_to_string(file(n, "txt")).unwrap_or_default()
}
fn forget(n: usize) {
    for e in ["txt", "run", "end", "seen", "log"] {
        let _ = std::fs::remove_file(file(n, e));
    }
}

/// Starts a command that goes on without us. Returns its number.
pub fn start(line: &str) -> Result<usize, String> {
    start_as(line, false)
}
/// `own`: a person started it in our shell, where only our commands and links exist.
pub fn start_as(line: &str, own: bool) -> Result<usize, String> {
    let bad = |e: std::io::Error| format!("cannot start it: {e}");
    std::fs::create_dir_all(dir()).map_err(bad)?;
    let old = all();
    for n in &old {
        let age = std::fs::metadata(file(*n, "log")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a > Duration::from_secs(86400)) && !running(*n) {
            forget(*n);
        }
    }
    let mut n = all().last().map_or(1, |n| n + 1);
    // Two agents may start something at the same moment.
    let log = loop {
        match File::options().append(true).create_new(true).open(file(n, "log")) {
            Ok(f) => break f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(bad(e)),
        }
    };
    write(file(n, "txt"), line).map_err(bad)?;
    keep_output();
    let me = std::env::current_exe().map_err(bad)?;
    let mut child = None;
    // Out of the group of whoever started us, if that is allowed, and without a window.
    for flags in [0x0900_0000u32, 0x0800_0000] {
        let mut c = Command::new(&me);
        c.args(["job", &n.to_string()]).env_remove("KIN_SHELL").env(shell::OWN_ONLY, if own { "1" } else { "" }).stdin(Stdio::null());
        c.stdout(log.try_clone().map_err(bad)?).stderr(log.try_clone().map_err(bad)?);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, flags);
        let _ = flags;
        child = Some(c.spawn());
        if matches!(child, Some(Ok(_))) {
            break;
        }
    }
    let mut child = child.unwrap().map_err(bad)?;
    let t = Instant::now();
    while !file(n, "run").exists() && t.elapsed() < Duration::from_secs(10) && matches!(child.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(3));
    }
    Ok(n)
}

/// A job must not hold on to the output of the program that started us:
/// that program would wait for the end of the job.
#[cfg(windows)]
fn keep_output() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n: u32) -> isize;
        fn SetHandleInformation(h: isize, mask: u32, flags: u32) -> i32;
    }
    for n in [-10i32, -11, -12] {
        unsafe { SetHandleInformation(GetStdHandle(n as u32), 1, 0) };
    }
}
#[cfg(not(windows))]
fn keep_output() {}

pub struct Task {
    pub n: usize,
    pub name: String,
    /// None while it runs; -1 after `stop`.
    pub code: Option<i32>,
    /// When it ended.
    pub end: Option<std::time::SystemTime>,
    pub time: String,
    pub last: String,
}

/// All tasks, with the last line that each has written.
pub fn tasks() -> Vec<Task> {
    let one = |n: usize| {
        let on = running(n);
        let log = File::open(file(n, "log")).ok()?;
        let m = log.metadata().ok()?;
        let end = if on { None } else { std::fs::metadata(file(n, "end")).or_else(|_| std::fs::metadata(file(n, "log"))).ok()?.modified().ok() };
        let s = end.unwrap_or_else(std::time::SystemTime::now).duration_since(m.created().ok()?).unwrap_or_default().as_secs();
        let time = match s {
            0..60 => format!("{s} s"),
            60..3600 => format!("{} min", s / 60),
            _ => format!("{} h {} min", s / 3600, s / 60 % 60),
        };
        let mut b = vec![];
        let mut log = log;
        let _ = log.seek(SeekFrom::Start(m.len().saturating_sub(3000)));
        let _ = log.read_to_end(&mut b);
        let last = plain(&String::from_utf8_lossy(&b)).into_iter().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_string();
        let name = command(n).lines().next().unwrap_or("").to_string();
        Some(Task { n, name, code: if on { None } else { Some(code(n).unwrap_or(-1)) }, end, time, last })
    };
    all().into_iter().filter_map(one).collect()
}

/// Lines under the prompt: what runs, and what has ended since `since`. And how many run.
pub fn below(since: std::time::SystemTime, w: usize) -> (Vec<String>, usize) {
    let v: Vec<Task> = tasks().into_iter().filter(|t| t.end.is_none_or(|e| e > since)).collect();
    let mut out = vec![];
    for t in v.iter().take(4) {
        let (mark, how) = match t.code {
            None => ("\x1b[94m●", t.time.clone()),
            Some(0) => ("\x1b[92m✓", format!("done, {}", t.time)),
            Some(-1) => ("\x1b[90m■", "stopped".into()),
            Some(c) => ("\x1b[91m✗", format!("exit {c}, {}", t.time)),
        };
        let cut = |s: &str, n: usize| if s.chars().count() > n { s.chars().take(n.saturating_sub(1)).collect::<String>() + "…" } else { s.to_string() };
        let name = cut(&t.name, 34);
        let rest = cut(&format!("{how}  {}", t.last), w.saturating_sub(name.chars().count() + 12));
        out.push(format!("{mark} \x1b[0mbg {} {name}  \x1b[90m{rest}\x1b[0m", t.n));
    }
    if v.len() > 4 {
        out.push(format!("\x1b[90m  and {} more: bg\x1b[0m", v.len() - 4));
    }
    (out, v.iter().filter(|t| t.code.is_none()).count())
}

/// `kin bg --watch FILE`: keeps the list in a file as JSON, for a program that shows it.
fn watch(to: &str) -> i32 {
    let began = std::time::SystemTime::now();
    let mut old = String::new();
    let q = |s: &str| format!("\"{}\"", s.chars().filter(|c| *c >= ' ').collect::<String>().replace('\\', "\\\\").replace('"', "\\\""));
    loop {
        let v = tasks().into_iter().filter(|t| t.end.is_none_or(|e| e > began));
        let now = format!("[{}]", v.map(|t| format!("{{\"n\":{},\"name\":{},\"running\":{},\"code\":{},\"time\":{},\"last\":{}}}", t.n, q(&t.name), t.code.is_none(), t.code.unwrap_or(0), q(&t.time), q(&t.last))).collect::<Vec<_>>().join(","));
        // Written aside first: a reader never sees half of it.
        if now != old && write(format!("{to}.new"), &now).is_ok() && std::fs::rename(format!("{to}.new"), to).is_ok() {
            old = now;
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

/// The process of a job.
pub fn job(n: usize) -> i32 {
    let mut o = File::options();
    o.write(true).create(true).truncate(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 1);
    let Ok(mut f) = o.open(file(n, "run")) else { return 1 };
    let _ = std::io::Write::write_all(&mut f, std::process::id().to_string().as_bytes());
    let c = shell::repl(Some(command(n).lines().map(String::from).collect()));
    let _ = write(file(n, "end"), c.to_string());
    drop(f);
    c
}

/// Text without colors, without overwritten lines and without long repetitions.
fn plain(text: &str) -> Vec<String> {
    let mut out: Vec<(String, usize)> = vec![];
    for line in text.split('\n') {
        // A progress bar writes over its own line: the last state counts.
        let line = line.trim_end_matches('\r').rsplit('\r').next().unwrap_or("");
        let mut s = String::new();
        let mut it = line.chars().peekable();
        while let Some(c) = it.next() {
            if c != '\x1b' {
                if c == '\t' || c >= ' ' {
                    s.push(c);
                }
                continue;
            }
            match it.next() {
                Some('[') => while it.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
                Some(']') => while it.next().is_some_and(|c| c != '\x07' && c != '\x1b') {},
                _ => {}
            }
        }
        let mut s = s.trim_end().to_string();
        if s.chars().count() > WIDTH {
            s = s.chars().take(WIDTH).collect::<String>() + " ...";
        }
        match out.last_mut() {
            Some(l) if l.0 == s => l.1 += 1,
            _ => out.push((s, 1)),
        }
    }
    while out.last().is_some_and(|l| l.0.is_empty()) {
        out.pop();
    }
    out.into_iter()
        .flat_map(|(s, n)| match n {
            _ if s.is_empty() => vec![s],
            1 | 2 => vec![s; n],
            _ => vec![format!("{s}  (x{n})")],
        })
        .collect()
}

/// The start and the end of a long output; most of what matters is at the end.
fn brief(v: &[String], n: usize) -> String {
    let mut s = String::new();
    let top = LINES / 4;
    for (i, l) in v.iter().enumerate() {
        if v.len() > LINES + 10 {
            if i == top {
                s += &format!("... {} lines left out; `out {n} WORD` finds lines, `out {n} all` shows them\n", v.len() - LINES);
            }
            if i >= top && i < v.len() - (LINES - top) {
                continue;
            }
        }
        s += l;
        s.push('\n');
    }
    s
}

/// What a job printed since the last look.
fn news(n: usize) -> Vec<String> {
    let from: u64 = read_to_string(file(n, "seen")).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut b = vec![];
    if let Ok(mut f) = File::open(file(n, "log")) {
        let _ = f.seek(SeekFrom::Start(from));
        let _ = f.read_to_end(&mut b);
    }
    let _ = write(file(n, "seen"), (from + b.len() as u64).to_string());
    plain(&String::from_utf8_lossy(&b))
}

/// Waits for a job, then prints what is new. The exit code, or none if it still runs.
fn wait_for(n: usize, secs: u64) -> Option<i32> {
    let (t, stop) = (Instant::now(), crate::system::interrupted());
    let mut nap = 2;
    while running(n) && t.elapsed() < Duration::from_secs(secs) && stop == crate::system::interrupted() {
        std::thread::sleep(Duration::from_millis(nap));
        nap = (nap * 2).min(100);
    }
    let on = running(n);
    print!("{}", brief(&news(n), n));
    if on {
        return None;
    }
    let c = code(n);
    match c {
        Some(0) => {}
        Some(c) => println!("exit {c}"),
        None => println!("stopped"),
    }
    Some(c.unwrap_or(1))
}

/// `kin do [-t SECONDS] COMMAND`: a line, or several from the input with `-`.
pub fn run_do(a: &[String]) -> i32 {
    let (secs, a) = match a {
        [t, s, rest @ ..] if t == "-t" => (s.parse().unwrap_or(PATIENCE), rest),
        _ => (PATIENCE, a),
    };
    let line = match a {
        [] => {
            println!("do what? for example: kin do \"git status\"");
            return 2;
        }
        [x] if x == "-" => std::io::read_to_string(std::io::stdin()).unwrap_or_default(),
        [x] => x.clone(),
        _ => a.iter().map(|x| if x.contains(' ') { format!("\"{x}\"") } else { x.clone() }).collect::<Vec<_>>().join(" "),
    };
    let n = match start(&line) {
        Ok(n) => n,
        Err(e) => {
            println!("{e}");
            return 1;
        }
    };
    match wait_for(n, secs) {
        Some(c) => {
            // A long output stays, so that the rest can be read.
            if plain(&read_to_string(file(n, "log")).unwrap_or_default()).len() <= LINES + 10 {
                forget(n);
            }
            c
        }
        None => {
            println!("still running as bg {n}: `kin wait {n}`, `kin out {n}`, `kin stop {n}`");
            0
        }
    }
}

/// `bg COMMAND`, `bg` (what runs), `wait [N] [SECONDS]`, `out N [WORD]`, `stop N`.
pub fn run(word: &str, a: &[String]) -> i32 {
    let say = |s: String| {
        println!("{s}");
        1
    };
    let last = all().last().copied();
    let which = |i: usize| -> Result<usize, String> {
        match a.get(i) {
            None => last.ok_or("nothing runs in the background".into()),
            Some(s) => s.parse().ok().filter(|n| file(*n, "log").exists()).ok_or(format!("there is no bg {s}")),
        }
    };
    match word {
        "bg" if a.len() == 2 && a[0] == "--watch" => watch(&a[1]),
        "bg" if !a.is_empty() => {
            match start(&a.join(" ")) {
                Ok(n) => println!("bg {n}"),
                Err(e) => return say(e),
            }
            0
        }
        "jobs" | "bg" => {
            for n in all() {
                let how = if running(n) { "running".into() } else { code(n).map_or("stopped".into(), |c| if c == 0 { "done".to_string() } else { format!("exit {c}") }) };
                println!("{n} {how}  {}", command(n).lines().next().unwrap_or(""));
            }
            0
        }
        "wait" => {
            // `wait 5s` is just a pause.
            if let Some(s) = a.first().and_then(|s| s.strip_suffix('s')).and_then(|s| s.parse::<f64>().ok()) {
                let (t, stop) = (Instant::now(), crate::system::interrupted());
                while t.elapsed().as_secs_f64() < s && stop == crate::system::interrupted() {
                    std::thread::sleep(Duration::from_secs_f64((s - t.elapsed().as_secs_f64()).clamp(0.0, 0.05)));
                }
                return 0;
            }
            let secs = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(PATIENCE);
            let jobs = match a.is_empty() {
                true => all().into_iter().filter(|n| running(*n)).collect(),
                false => match which(0) {
                    Ok(n) => vec![n],
                    Err(e) => return say(e),
                },
            };
            let (t, many, mut worst) = (Instant::now(), jobs.len() > 1, 0);
            for n in jobs {
                if many {
                    println!("bg {n}  {}", command(n).lines().next().unwrap_or(""));
                }
                match wait_for(n, secs.saturating_sub(t.elapsed().as_secs())) {
                    Some(c) => worst = worst.max(c),
                    None => println!("bg {n} is still running"),
                }
            }
            worst
        }
        "out" => {
            let n = match which(0) {
                Ok(n) => n,
                Err(e) => return say(e),
            };
            let Some(w) = a.get(1) else {
                print!("{}", brief(&news(n), n));
                return 0;
            };
            let v = plain(&String::from_utf8_lossy(&std::fs::read(file(n, "log")).unwrap_or_default()));
            let w = a[1..].join(" ").to_lowercase().replace(if w == "all" { "all" } else { "\0" }, "");
            let found: Vec<String> = v.iter().enumerate().filter(|(_, l)| l.to_lowercase().contains(&w)).map(|(i, l)| if w.is_empty() { l.clone() } else { format!("{}: {l}", i + 1) }).collect();
            if found.is_empty() {
                return say(format!("no line with `{}`", a[1..].join(" ")));
            }
            if w.is_empty() {
                found.iter().for_each(|l| println!("{l}"));
            } else {
                print!("{}", brief(&found, n));
            }
            0
        }
        _ => {
            let n = match which(0) {
                Ok(n) => n,
                Err(e) => return say(e),
            };
            let pid = read_to_string(file(n, "run")).unwrap_or_default();
            if !running(n) || pid.parse::<u32>().is_err() {
                return say(format!("bg {n} has ended already"));
            }
            // With everything that it started.
            let ok = Command::new("taskkill").args(["/T", "/F", "/PID", &pid]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
            // It also complains when a part ended on its own meanwhile; what counts is whether it still runs.
            let ended = || (0..40).any(|_| !running(n) || { std::thread::sleep(Duration::from_millis(50)); false });
            if ok || ended() { 0 } else { say(format!("cannot stop bg {n}")) }
        }
    }
}

#[test]
fn output_becomes_short() {
    assert_eq!(plain("a\r\n\x1b[31mred\x1b[0m\r\n 1%\r 50%\r100%\n\n\n\nx\nx\nx\nx\n\n"), ["a", "red", "100%", "", "x  (x4)"]);
    let v: Vec<String> = (0..500).map(|i| i.to_string()).collect();
    let s = brief(&v, 3);
    assert!(s.lines().count() == LINES + 1 && s.ends_with("499\n") && s.contains("... 440 lines left out"), "{s}");
}
