//! The other own commands of the shell: `move name find files open size programs end net get now info set`.
//! With them the shell needs no command of Windows.

use crate::words::{fits, full, inside, letters, size, tidy};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const WORDS: &[&str] = &["move", "name", "find", "files", "open", "size", "programs", "end", "net", "get", "now", "info", "set"];

/// What somebody may type out of habit, and what it is called here.
const HABITS: &[(&str, &str)] = &[
    ("dir", "show"), ("ls", "show"), ("tree", "files"), ("cat", "show FILE"), ("type", "show FILE"), ("more", "show FILE"), ("cd", "go FOLDER"), ("chdir", "go FOLDER"), ("pwd", "show"), ("mkdir", "add FOLDER"), ("md", "add FOLDER"),
    ("del", "bin FILE"), ("rm", "bin FILE"), ("erase", "bin FILE"), ("rmdir", "bin FOLDER"), ("rd", "bin FOLDER"), ("cp", "copy FILE PLACE"), ("xcopy", "copy FILE PLACE"), ("mv", "move FILE PLACE"), ("ren", "name FILE NEW"),
    ("rename", "name FILE NEW"), ("grep", "find TEXT"), ("findstr", "find TEXT"), ("where", "links"), ("which", "links"), ("start", "open FILE"), ("explorer", "open FOLDER"), ("tasklist", "programs"), ("ps", "programs"),
    ("taskkill", "end PROGRAM"), ("kill", "end PROGRAM"), ("ping", "net ADDRESS"), ("ipconfig", "net"), ("curl", "get ADDRESS"), ("wget", "get ADDRESS FILE"), ("date", "now"), ("time", "now"), ("systeminfo", "info"), ("ver", "info"),
    ("env", "set"), ("export", "set NAME = VALUE"), ("echo", "say \"text\""), ("print", "say \"text\""), ("sleep", "wait 5s"), ("timeout", "wait 5s"), ("cls", "clear"), ("alias", "link NAME = FILE"), ("man", "learn TOPIC"),
];
pub fn habit(word: &str) -> Option<&'static str> {
    HABITS.iter().find(|h| h.0.eq_ignore_ascii_case(word)).map(|h| h.1)
}

type Done = Result<(), String>;

/// None when it is not one of these words. `input`: the text comes from the command before `|`.
pub fn run(word: &str, a: &[String], input: bool) -> Option<Done> {
    let all = a.join(" ");
    Some(match word {
        "move" => relocate(a),
        "name" => rename(a),
        "find" => find(a, input),
        "files" => files(&all),
        "open" => open(&all),
        "size" => sizes(&all),
        "programs" => programs(&all),
        "end" => end(&all),
        "net" => net(&all),
        "get" => get(a),
        "now" => {
            println!("{}", now());
            Ok(())
        }
        "info" => info(),
        "set" => set(&all),
        _ => return None,
    })
}

fn there(p: &str) -> Result<PathBuf, String> {
    let f = full(p);
    if std::fs::symlink_metadata(&f).is_ok() { Ok(f) } else { Err(format!("there is no file or folder `{}`", tidy(&f))) }
}
fn put(from: &Path, to: &Path) -> Done {
    // Another way of writing the same name, `a.txt` and `A.txt`, is allowed.
    let same = std::fs::canonicalize(from).ok().is_some_and(|f| std::fs::canonicalize(to).is_ok_and(|t| t == f));
    if to.exists() && !same {
        return Err(format!("`{}` already exists", tidy(to)));
    }
    std::fs::rename(from, to).map_err(|e| match e.raw_os_error() {
        Some(17) => "that is another drive; use `copy` and then `bin`".into(),
        _ => format!("cannot move to `{}`: {e}", tidy(to)),
    })?;
    println!("{}", tidy(to));
    Ok(())
}
fn relocate(a: &[String]) -> Done {
    let [from @ .., to] = a else { return Err("move FILE PLACE".into()) };
    if from.is_empty() {
        return Err("move FILE PLACE".into());
    }
    let place = full(to);
    if from.len() > 1 && !place.is_dir() {
        return Err(format!("no folder `{}`", tidy(&place)));
    }
    for f in from {
        let f = there(f)?;
        put(&f, &if place.is_dir() { place.join(f.file_name().unwrap_or_default()) } else { place.clone() })?;
    }
    Ok(())
}
fn rename(a: &[String]) -> Done {
    let [from, to] = a else { return Err("name FILE NEW; a name with spaces needs quotation marks".into()) };
    if to.contains(['\\', '/']) {
        return Err("a new name has no folder in it; use `move FILE PLACE`".into());
    }
    let f = there(from)?;
    put(&f, &f.with_file_name(to))
}

/// Folders that hold what programs made, not what people wrote.
const SKIP: &[&str] = &["node_modules", "target", "__pycache__", "dist", "build", "venv"];
/// Calls `f` for every file below `p` until it says stop. Links to folders are not followed.
fn each_file(p: &Path, f: &mut dyn FnMut(&Path) -> bool) -> bool {
    if p.is_file() {
        return f(p);
    }
    let Ok(v) = inside(p, None, false) else { return true };
    for (file, n, _) in v {
        let q = if p == Path::new(".") { PathBuf::from(&n) } else { p.join(&n) };
        if crate::system::interrupted() != STOP.with(|s| s.get()) {
            return false;
        }
        let link = std::fs::symlink_metadata(&q).is_ok_and(|m| m.is_symlink());
        if !(file || link || SKIP.contains(&n.as_str()) || each_file(&q, f)) || file && !f(&q) {
            return false;
        }
    }
    true
}
thread_local!(static STOP: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
fn walk(p: &Path, f: &mut dyn FnMut(&Path) -> bool) {
    STOP.with(|s| s.set(crate::system::interrupted()));
    each_file(p, f);
}

const MANY: usize = 200;
fn find(a: &[String], input: bool) -> Done {
    let Some(word) = a.first().filter(|w| !w.is_empty()) else { return Err("find TEXT [FILE OR FOLDER]".into()) };
    let low = word.to_lowercase();
    let mut n = 0;
    let mut out = std::io::stdout().lock();
    if input && a.len() == 1 {
        for l in std::io::stdin().lock().split(b'\n').map_while(Result::ok) {
            let l = String::from_utf8_lossy(&l);
            if l.to_lowercase().contains(&low) {
                n += 1;
                if writeln!(out, "{}", l.trim_end_matches('\r')).is_err() {
                    break;
                }
            }
        }
        return if n > 0 { Ok(()) } else { Err(format!("nothing has `{word}`")) };
    }
    let mut places = vec![];
    for p in &a[1..] {
        places.push(there(p)?);
    }
    if places.is_empty() {
        places.push(".".into());
    }
    for p in places {
        walk(&p, &mut |f| {
            // Big files are data, and a zero byte means that it is not text.
            if std::fs::metadata(f).is_ok_and(|m| m.len() > 20_000_000) {
                return true;
            }
            let Ok(b) = std::fs::read(f) else { return true };
            if b.iter().take(4000).any(|b| *b == 0) {
                return true;
            }
            for (i, l) in String::from_utf8_lossy(&b).lines().enumerate() {
                if l.to_lowercase().contains(&low) {
                    n += 1;
                    if n > MANY {
                        return false;
                    }
                    let l: String = l.trim().chars().take(300).collect();
                    let _ = writeln!(out, "{}:{}: {l}", tidy(f), i + 1);
                }
            }
            true
        });
    }
    if n > MANY {
        let _ = writeln!(out, "... and more; name a folder or a longer text");
    }
    if n > 0 { Ok(()) } else { Err(format!("nothing has `{word}`")) }
}
fn files(name: &str) -> Done {
    let pat = letters(&if name.is_empty() || name.contains(['*', '?']) { name.to_string() } else { format!("*{name}*") });
    let mut n = 0;
    walk(Path::new("."), &mut |f| {
        let last = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if pat.is_empty() || fits(&letters(&last), &pat) {
            n += 1;
            if n > MANY {
                println!("... and more");
                return false;
            }
            println!("{}", tidy(f));
        }
        true
    });
    if n > 0 { Ok(()) } else { Err("nothing fits".into()) }
}
fn sizes(p: &str) -> Done {
    fn whole(p: &Path) -> (u64, u64) {
        let Ok(m) = std::fs::symlink_metadata(p) else { return (0, 0) };
        if m.is_symlink() || !m.is_dir() {
            return (m.len(), 1);
        }
        std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| whole(&e.path())).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
    }
    let p = there(if p.is_empty() { "." } else { p })?;
    if p.is_dir() {
        let mut v: Vec<(u64, String)> = std::fs::read_dir(&p).map_err(|e| e.to_string())?.flatten().map(|e| (whole(&e.path()).0, e.file_name().to_string_lossy().into_owned())).collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.0));
        for (n, name) in v.iter().take(10) {
            println!("{:>8}  {name}", size(*n));
        }
    }
    let (n, k) = whole(&p);
    println!("{:>8}  {k} files", size(n));
    Ok(())
}

fn get(a: &[String]) -> Done {
    let (url, to) = match a {
        [u] => (u, None),
        [u, t] => (u, Some(full(t))),
        _ => return Err("get ADDRESS [FILE]".into()),
    };
    let url = if url.contains("://") { url.clone() } else { format!("https://{url}") };
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("an address begins with https:// or http://".into());
    }
    let to = to.map(|t| if t.is_dir() { t.join(url.split(['?', '#']).next().unwrap().rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("page.html")) } else { t });
    if to.as_ref().is_some_and(|t| t.exists()) {
        return Err(format!("`{}` already exists", tidy(to.as_ref().unwrap())));
    }
    let mut b = vec![];
    let code = kinrt::http::ask("GET", &url, &[], &[], &mut |_, part| {
        b.extend_from_slice(part);
        b.len() < 2_000_000_000
    })?;
    if code >= 400 {
        return Err(format!("{url} answered {code}"));
    }
    match to {
        Some(t) => {
            std::fs::write(&t, &b).map_err(|e| format!("cannot write `{}`: {e}", tidy(&t)))?;
            println!("{} {}", tidy(&t), size(b.len() as u64));
        }
        None if b.iter().take(4000).any(|b| *b == 0) => return Err(format!("it is not text ({}); write: get ADDRESS FILE", size(b.len() as u64))),
        None => {
            let _ = std::io::stdout().write_all(&b);
            println!();
        }
    }
    Ok(())
}
fn net(host: &str) -> Done {
    use std::net::{TcpStream, ToSocketAddrs, UdpSocket};
    if host.is_empty() {
        println!("name     {}", std::env::var("COMPUTERNAME").unwrap_or_default());
        // Nothing is sent: this only asks which address would be used.
        let me = UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect("1.1.1.1:53").and_then(|_| s.local_addr()));
        return match me {
            Ok(a) => {
                println!("address  {}", a.ip());
                Ok(())
            }
            Err(_) => Err("no network".into()),
        };
    }
    let bare = host.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or(host);
    let (name, port) = bare.rsplit_once(':').and_then(|(n, p)| Some((n, p.parse::<u16>().ok()?))).unwrap_or((bare, 443));
    let to = (name, port).to_socket_addrs().ok().and_then(|mut a| a.find(|x| x.is_ipv4())).ok_or(format!("nobody has the address `{name}`"))?;
    let mut ok = 0;
    for i in 0..4 {
        let t = Instant::now();
        match TcpStream::connect_timeout(&to, Duration::from_secs(2)) {
            Ok(_) => {
                ok += 1;
                println!("{} answers after {} ms", to.ip(), t.elapsed().as_millis().max(1));
            }
            Err(_) => println!("{} port {port}: no answer", to.ip()),
        }
        if i < 3 {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    if ok > 0 { Ok(()) } else { Err(format!("{name} does not answer")) }
}
fn set(t: &str) -> Done {
    if t.is_empty() {
        let mut v: Vec<_> = std::env::vars().filter(|v| !v.0.starts_with('=')).collect();
        v.sort_by_key(|v| v.0.to_lowercase());
        v.iter().for_each(|(n, v)| println!("{n} = {v}"));
        return Ok(());
    }
    match t.split_once('=') {
        Some((n, v)) if !n.trim().is_empty() => {
            crate::system::set(n.trim(), v.trim().trim_matches('"'));
            Ok(())
        }
        Some(_) => Err("set NAME = VALUE".into()),
        None => {
            println!("{}", std::env::var(t).map_err(|_| format!("there is no `{t}`"))?);
            Ok(())
        }
    }
}

#[cfg(windows)]
mod win {
    #[repr(C)]
    #[derive(Default)]
    pub struct Time {
        pub year: u16,
        pub month: u16,
        pub day_of_week: u16,
        pub day: u16,
        pub hour: u16,
        pub minute: u16,
        pub second: u16,
        pub ms: u16,
    }
    #[repr(C)]
    #[derive(Default)]
    pub struct Memory {
        pub size: u32,
        pub used: u32,
        pub all: u64,
        pub free: u64,
        pub rest: [u64; 5],
    }
    #[repr(C)]
    pub struct Process {
        pub size: u32,
        pub uses: u32,
        pub id: u32,
        pub heap: usize,
        pub module: u32,
        pub threads: u32,
        pub parent: u32,
        pub base: i32,
        pub flags: u32,
        pub name: [u16; 260],
    }
    #[repr(C)]
    #[derive(Default)]
    pub struct Use {
        pub size: u32,
        pub faults: u32,
        pub peak: usize,
        pub now: usize,
        pub rest: [usize; 6],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetLocalTime(t: *mut Time);
        pub fn GlobalMemoryStatusEx(m: *mut Memory) -> i32;
        pub fn GetDiskFreeSpaceExW(dir: *const u16, free: *mut u64, all: *mut u64, any: *mut u64) -> i32;
        pub fn CreateToolhelp32Snapshot(flags: u32, id: u32) -> isize;
        pub fn Process32FirstW(s: isize, p: *mut Process) -> i32;
        pub fn Process32NextW(s: isize, p: *mut Process) -> i32;
        pub fn OpenProcess(rights: u32, inherit: i32, id: u32) -> isize;
        pub fn TerminateProcess(p: isize, code: u32) -> i32;
        pub fn CloseHandle(h: isize) -> i32;
        pub fn K32GetProcessMemoryInfo(p: isize, u: *mut Use, size: u32) -> i32;
        pub fn GetTickCount64() -> u64;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        pub fn ShellExecuteW(w: isize, verb: *const u16, file: *const u16, args: *const u16, dir: *const u16, show: i32) -> isize;
    }
    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
}

#[cfg(windows)]
pub fn now() -> String {
    let mut t = win::Time::default();
    unsafe { win::GetLocalTime(&mut t) };
    let day = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][t.day_of_week as usize % 7];
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} {day}", t.year, t.month, t.day, t.hour, t.minute, t.second)
}
#[cfg(windows)]
fn info() -> Done {
    let mut m = win::Memory { size: 64, ..Default::default() };
    unsafe { win::GlobalMemoryStatusEx(&mut m) };
    println!("kinetica {}", env!("CARGO_PKG_VERSION"));
    println!("cores    {}", std::thread::available_parallelism().map_or(1, |n| n.get()));
    println!("memory   {} free of {}", size(m.free), size(m.all));
    let (mut free, mut all, mut any) = (0, 0, 0);
    let dir = win::wide(&crate::system::here());
    if unsafe { win::GetDiskFreeSpaceExW(dir.as_ptr(), &mut free, &mut all, &mut any) } != 0 {
        println!("disk     {} free of {}", size(free), size(all));
    }
    let up = unsafe { win::GetTickCount64() } / 60_000;
    println!("on for   {} h {} min", up / 60, up % 60);
    Ok(())
}
/// Id, name without `.exe`, and memory of what runs.
#[cfg(windows)]
fn running() -> Vec<(u32, String, u64)> {
    let mut v = vec![];
    unsafe {
        let s = win::CreateToolhelp32Snapshot(2, 0);
        if s == -1 {
            return v;
        }
        let mut p: win::Process = std::mem::zeroed();
        p.size = size_of::<win::Process>() as u32;
        let mut ok = win::Process32FirstW(s, &mut p);
        while ok != 0 {
            let n = p.name.iter().position(|c| *c == 0).unwrap_or(260);
            let name = String::from_utf16_lossy(&p.name[..n]);
            let mut u = win::Use::default();
            let h = win::OpenProcess(0x1000, 0, p.id);
            if h != 0 {
                win::K32GetProcessMemoryInfo(h, &mut u, size_of::<win::Use>() as u32);
                win::CloseHandle(h);
            }
            v.push((p.id, name.strip_suffix(".exe").unwrap_or(&name).to_string(), u.now as u64));
            ok = win::Process32NextW(s, &mut p);
        }
        win::CloseHandle(s);
    }
    v
}
#[cfg(windows)]
fn programs(word: &str) -> Done {
    // One line for all that have the same name.
    let mut v: Vec<(String, u64, Vec<u32>)> = vec![];
    for (id, n, m) in running().into_iter().filter(|p| p.0 != 0 && p.1.to_lowercase().contains(&word.to_lowercase())) {
        match v.iter_mut().find(|x| x.0 == n) {
            Some(x) => {
                x.1 += m;
                x.2.push(id);
            }
            None => v.push((n, m, vec![id])),
        }
    }
    if v.is_empty() {
        return Err(format!("no program `{word}` is running"));
    }
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    let few = if word.is_empty() { 25 } else { v.len() };
    for (n, m, ids) in v.iter().take(few) {
        let who = if ids.len() == 1 || !word.is_empty() { ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(" ") } else { format!("{} of them", ids.len()) };
        println!("{:>8}  {n}  {who}", size(*m));
    }
    if v.len() > few {
        println!("... and {} smaller ones; programs WORD finds one", v.len() - few);
    }
    Ok(())
}
#[cfg(windows)]
fn end(who: &str) -> Done {
    if who.is_empty() {
        return Err("end PROGRAM, by its name or number from `programs`".into());
    }
    let id = who.parse::<u32>().ok();
    let name = who.strip_suffix(".exe").unwrap_or(who);
    let me = std::process::id();
    let v: Vec<_> = running().into_iter().filter(|p| p.0 > 4 && p.0 != me && id.map_or(p.1.eq_ignore_ascii_case(name), |i| p.0 == i)).collect();
    if v.is_empty() {
        return Err(format!("no program `{who}` is running"));
    }
    let mut n = 0;
    for (id, ..) in &v {
        unsafe {
            let h = win::OpenProcess(1, 0, *id);
            if h != 0 {
                n += (win::TerminateProcess(h, 1) != 0) as usize;
                win::CloseHandle(h);
            }
        }
    }
    if n == v.len() { Ok(()) } else { Err(format!("{} of {} could not be ended; Windows does not allow it", v.len() - n, v.len())) }
}
#[cfg(windows)]
fn open(what: &str) -> Done {
    let to = if what.contains("://") || what.starts_with("mailto:") {
        if !["https://", "http://", "mailto:"].iter().any(|p| what.starts_with(p)) {
            return Err("only https, http and mailto addresses open".into());
        }
        what.to_string()
    } else {
        let p = there(if what.is_empty() { "." } else { what })?;
        std::path::absolute(&p).map_err(|e| e.to_string())?.to_string_lossy().into_owned()
    };
    let (verb, to) = (win::wide("open"), win::wide(&to));
    let r = unsafe { win::ShellExecuteW(0, verb.as_ptr(), to.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
    if r > 32 { Ok(()) } else { Err(format!("nothing in Windows opens `{what}`")) }
}
#[cfg(not(windows))]
pub fn now() -> String {
    String::new()
}
#[cfg(not(windows))]
fn info() -> Done {
    Err("only for Windows".into())
}
#[cfg(not(windows))]
fn programs(_: &str) -> Done {
    Err("only for Windows".into())
}
#[cfg(not(windows))]
fn end(_: &str) -> Done {
    Err("only for Windows".into())
}
#[cfg(not(windows))]
fn open(_: &str) -> Done {
    Err("only for Windows".into())
}
