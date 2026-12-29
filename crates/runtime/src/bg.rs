//! Work that goes on while the program draws: commands, requests, searching. Nothing here ever waits.

use crate::process::{decode, shell};
use crate::{P, items, mk_str, st};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// A program that writes faster than we read has to wait.
const MOST: usize = 4 << 20;

#[derive(Default)]
struct Task {
    text: Mutex<Vec<u8>>,
    done: AtomicBool,
    stop: AtomicBool,
    code: AtomicI64,
    group: Mutex<Option<group::Group>>,
}
impl Task {
    /// False when nobody wants more.
    fn write(&self, b: &[u8]) -> bool {
        loop {
            if self.stop.load(Relaxed) {
                return false;
            }
            let mut t = self.text.lock().unwrap();
            if t.len() < MOST {
                t.extend_from_slice(b);
                return true;
            }
            drop(t);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
static TASKS: Mutex<Vec<Option<Arc<Task>>>> = Mutex::new(vec![]);
fn get(id: i64) -> Option<Arc<Task>> {
    TASKS.lock().unwrap().get(usize::try_from(id).ok()?)?.clone()
}
fn start(work: impl FnOnce(&Task) -> i64 + Send + 'static) -> i64 {
    let t = Arc::new(Task { code: AtomicI64::new(-1), ..Task::default() });
    let mine = t.clone();
    let started = std::thread::Builder::new().spawn(move || {
        let code = work(&mine);
        mine.code.store(code, Relaxed);
        *mine.group.lock().unwrap() = None;
        mine.done.store(true, Relaxed);
    });
    if started.is_err() {
        t.done.store(true, Relaxed);
    }
    let mut g = TASKS.lock().unwrap();
    g.push(Some(t));
    g.len() as i64 - 1
}

pub extern "C" fn bg_run(cmd: P) -> i64 {
    let cmd = unsafe { st(cmd) }.to_string();
    start(move |t| {
        let r = (|| {
            let (mut from, to) = std::io::pipe()?;
            let mut c = shell(&cmd);
            c.stdin(std::process::Stdio::null()).stdout(to.try_clone()?).stderr(to);
            let mut p = c.spawn()?;
            // Our copies of the writing end keep the pipe open.
            drop(c);
            *t.group.lock().unwrap() = group::Group::of(&p);
            if t.stop.load(Relaxed) {
                *t.group.lock().unwrap() = None;
            }
            let mut b = [0u8; 16384];
            loop {
                let n = from.read(&mut b)?;
                if n == 0 || !t.write(&b[..n]) {
                    break;
                }
            }
            Ok::<_, std::io::Error>(p.wait()?.code().unwrap_or(-1))
        })();
        r.unwrap_or_else(|e| {
            t.write(e.to_string().as_bytes());
            -1
        }) as i64
    })
}
pub extern "C" fn bg_ask(method: P, url: P, headers: P, body: P) -> i64 {
    let s = |p: P| unsafe { st(p) }.to_string();
    let (m, u, b) = (s(method), s(url), s(body));
    let h: Vec<String> = unsafe { items(headers) }.iter().map(|h| s(*h as P)).collect();
    start(move |t| {
        let h: Vec<&str> = h.iter().map(|h| h.as_str()).collect();
        let r = crate::http::ask(&m, &u, &h, b.as_bytes(), &mut |status, part| {
            t.code.store(status as i64, Relaxed);
            t.write(part)
        });
        match r {
            Ok(status) => status as i64,
            Err(e) => {
                t.write(e.as_bytes());
                0
            }
        }
    })
}

/// Folders with things that nobody wrote by hand.
const SKIP: &[&str] = &[".git", "node_modules", "__pycache__", "target", ".venv", "venv", ".idea", ".vs"];
/// Lines `path<tab>line<tab>column<tab>text`.
pub extern "C" fn bg_find(folder: P, word: P) -> i64 {
    let (folder, word) = unsafe { (PathBuf::from(st(folder)), st(word).to_lowercase()) };
    start(move |t| {
        let todo = Mutex::new(vec![folder]);
        // Folders and files that somebody still works on: they may add more.
        let open = AtomicUsize::new(1);
        let found = AtomicI64::new(0);
        let one = || {
            while open.load(Relaxed) > 0 && !t.stop.load(Relaxed) && !word.is_empty() {
                let Some(p) = todo.lock().unwrap().pop() else {
                    std::thread::sleep(std::time::Duration::from_micros(200));
                    continue;
                };
                for e in std::fs::read_dir(&p).into_iter().flatten().flatten() {
                    let Ok(k) = e.file_type() else { continue };
                    if k.is_dir() {
                        if !SKIP.contains(&e.file_name().to_string_lossy().as_ref()) {
                            open.fetch_add(1, Relaxed);
                            todo.lock().unwrap().push(e.path());
                        }
                    } else if k.is_file() && e.metadata().is_ok_and(|m| m.len() < 8 << 20) {
                        let n = in_file(&e.path(), &word, t);
                        found.fetch_add(n, Relaxed);
                    }
                    if t.stop.load(Relaxed) {
                        break;
                    }
                }
                open.fetch_sub(1, Relaxed);
            }
        };
        let cores = std::thread::available_parallelism().map_or(2, |c| c.get()).clamp(2, 16);
        std::thread::scope(|s| {
            for _ in 1..cores {
                s.spawn(one);
            }
            one();
        });
        found.load(Relaxed)
    })
}
fn in_file(p: &std::path::Path, word: &str, t: &Task) -> i64 {
    let Ok(b) = std::fs::read(p) else { return 0 };
    if b[..b.len().min(8000)].contains(&0) {
        return 0;
    }
    let text = String::from_utf8_lossy(&b);
    if !(if word.is_ascii() { text.to_ascii_lowercase() } else { text.to_lowercase() }).contains(word) {
        return 0;
    }
    let (mut out, mut n) = (String::new(), 0);
    for (i, l) in text.lines().enumerate() {
        let low = l.to_lowercase();
        if let Some(at) = low.find(word) {
            n += 1;
            let shown: String = l.trim().replace('\t', " ").chars().take(300).collect();
            out += &format!("{}\t{}\t{}\t{shown}\n", p.display().to_string().replace('/', std::path::MAIN_SEPARATOR_STR), i + 1, low[..at].chars().count() + 1);
        }
    }
    t.write(out.as_bytes());
    n
}

pub extern "C" fn bg_read(id: i64) -> P {
    mk_str(&get(id).map_or(String::new(), |t| {
        // Asked before reading: the last part may come in between.
        let done = t.done.load(Relaxed);
        decode(&mut t.text.lock().unwrap(), done)
    }))
}
/// Also true while there is text to read, so that a loop gets all of it.
pub extern "C" fn bg_running(id: i64) -> i64 {
    get(id).is_some_and(|t| !t.done.load(Relaxed) || !t.text.lock().unwrap().is_empty()) as i64
}
pub extern "C" fn bg_code(id: i64) -> i64 {
    get(id).map_or(-1, |t| t.code.load(Relaxed))
}
pub extern "C" fn bg_stop(id: i64) {
    let t = usize::try_from(id).ok().and_then(|i| TASKS.lock().unwrap().get_mut(i).and_then(|t| t.take()));
    if let Some(t) = t {
        t.stop.store(true, Relaxed);
        // With the group everything that the command started ends.
        *t.group.lock().unwrap() = None;
    }
}

#[cfg(windows)]
mod group {
    use std::os::windows::io::AsRawHandle;
    type H = *mut std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(a: H, n: *const u16) -> H;
        fn SetInformationJobObject(j: H, class: i32, v: *const u64, n: u32) -> i32;
        fn AssignProcessToJobObject(j: H, p: H) -> i32;
        fn CloseHandle(h: H) -> i32;
    }
    /// All that a command starts. It ends when this is dropped, also when our program ends.
    pub struct Group(usize);
    impl Group {
        pub fn of(p: &std::process::Child) -> Option<Group> {
            unsafe {
                let j = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
                if j.is_null() {
                    return None;
                }
                let g = Group(j as usize);
                let mut limits = [0u64; 18];
                limits[2] = 0x2000;
                let ok = SetInformationJobObject(j, 9, limits.as_ptr(), 144) != 0 && AssignProcessToJobObject(j, p.as_raw_handle() as H) != 0;
                ok.then_some(g)
            }
        }
    }
    impl Drop for Group {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0 as H) };
        }
    }
}
#[cfg(not(windows))]
mod group {
    pub struct Group;
    impl Group {
        pub fn of(_: &std::process::Child) -> Option<Group> {
            None
        }
    }
}
