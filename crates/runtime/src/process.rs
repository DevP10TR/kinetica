//! Other programs: `run` waits for one, `start` gives one a terminal of its own
//! and lets both work at the same time.

use crate::{P, mk_str, some, st};
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

static CODE: AtomicI64 = AtomicI64::new(0);

/// Runs a command line of the system shell and gives all that it writes,
/// errors included, in the order of writing.
pub extern "C" fn process_run(cmd: P) -> P {
    crate::flush();
    let cmd = unsafe { st(cmd) };
    let r = (|| {
        let (mut from, to) = std::io::pipe()?;
        let mut c = shell(cmd);
        c.stdin(std::process::Stdio::null()).stdout(to.try_clone()?).stderr(to);
        let mut p = c.spawn()?;
        // Our copies of the writing end keep the pipe open.
        drop(c);
        let mut b = vec![];
        std::io::Read::read_to_end(&mut from, &mut b)?;
        Ok::<_, std::io::Error>((p.wait()?.code().unwrap_or(-1), b))
    })();
    let (code, t) = match r {
        Ok((c, b)) => (c, String::from_utf8(b).unwrap_or_else(|e| sys::old_text(e.as_bytes()))),
        Err(e) => (-1, e.to_string()),
    };
    CODE.store(code as i64, Relaxed);
    mk_str(&t.replace("\r\n", "\n"))
}
/// `$ npm install` in a program: the command writes to the same screen, and a failure ends the program.
pub extern "C" fn command(cmd: P, pos: i64) {
    crate::flush();
    let cmd = unsafe { st(cmd) }.trim();
    let word = cmd.split([' ', '\t']).next().unwrap_or("").to_lowercase();
    let rest = cmd[word.len()..].trim();
    // These two change the program itself, or they would do nothing.
    if word == "cd" && !rest.is_empty() && !rest.contains(['&', '|', '>']) {
        let to = rest.strip_prefix("/d ").unwrap_or(rest).trim().trim_matches('"');
        if std::env::set_current_dir(to).is_err() {
            crate::fail("R10", pos, &format!("there is no folder `{to}`"));
        }
        return;
    }
    if word == "set"
        && let Some((n, v)) = rest.trim_matches('"').split_once('=')
        && !n.is_empty()
        && !rest.starts_with('/')
        && !rest.contains(['&', '|', '>'])
    {
        unsafe { std::env::set_var(n, v) };
        return;
    }
    let code = command_line(cmd).status().map_or(-1, |s| s.code().unwrap_or(-1));
    CODE.store(code as i64, Relaxed);
    if code != 0 {
        crate::fail("R10", pos, &format!("exit {code}: {cmd}"));
    }
}
#[cfg(windows)]
fn command_line(cmd: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("cmd");
    c.raw_arg(format!("/d /s /c \"{cmd}\""));
    c
}
#[cfg(not(windows))]
fn command_line(cmd: &str) -> std::process::Command {
    let mut c = std::process::Command::new("sh");
    c.args(["-c", cmd]);
    c
}
#[cfg(windows)]
pub fn shell(cmd: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("cmd");
    // Without a console window of its own.
    c.raw_arg(format!("/D /S /C \"{cmd}\"")).creation_flags(0x0800_0000);
    c
}
#[cfg(not(windows))]
pub fn shell(cmd: &str) -> std::process::Command {
    let mut c = std::process::Command::new("sh");
    c.args(["-c", cmd]);
    c
}
pub extern "C" fn process_code() -> i64 {
    CODE.load(Relaxed)
}

struct Child {
    text: Arc<Mutex<Vec<u8>>>,
    sys: sys::Sys,
}
static CHILDREN: Mutex<Vec<Option<Child>>> = Mutex::new(vec![]);
fn with<T>(id: i64, none: T, f: impl FnOnce(&mut Child) -> T) -> T {
    let mut g = CHILDREN.lock().unwrap();
    match usize::try_from(id).ok().and_then(|i| g.get_mut(i)) {
        Some(Some(c)) => f(c),
        _ => none,
    }
}

pub extern "C" fn process_start(cmd: P, cols: i64, rows: i64) -> P {
    let text = Arc::new(Mutex::new(vec![]));
    let Some(s) = sys::start(unsafe { st(cmd) }, cols.clamp(1, 1000) as i16, rows.clamp(1, 1000) as i16, text.clone()) else {
        return std::ptr::null_mut();
    };
    let mut g = CHILDREN.lock().unwrap();
    g.push(Some(Child { text, sys: s }));
    some(g.len() as i64 - 1)
}
/// The same for the runtime itself; -1 when it cannot start.
pub fn begin(cmd: &str, cols: i64, rows: i64) -> i64 {
    let text = Arc::new(Mutex::new(vec![]));
    let Some(s) = sys::start(cmd, cols.clamp(1, 1000) as i16, rows.clamp(1, 1000) as i16, text.clone()) else { return -1 };
    let mut g = CHILDREN.lock().unwrap();
    g.push(Some(Child { text, sys: s }));
    g.len() as i64 - 1
}
pub fn text(id: i64) -> String {
    with(id, String::new(), |c| decode(&mut c.text.lock().unwrap(), false))
}
pub fn send(id: i64, t: &str) {
    if !t.is_empty() {
        with(id, (), |c| c.sys.write(t.as_bytes()));
    }
}
/// What the program has written since the last call. Never waits.
pub extern "C" fn process_read(id: i64) -> P {
    let t = with(id, String::new(), |c| {
        decode(&mut c.text.lock().unwrap(), false)
    });
    mk_str(&t)
}
/// Takes the text out of `b`.
pub fn decode(b: &mut Vec<u8>, all: bool) -> String {
        // A letter whose bytes have not all come stays for the next call.
        let mut n = b.len();
        for k in 1..=if all { 0 } else { 3.min(n) } {
            let x = b[n - k];
            if x & 0xc0 == 0xc0 {
                let need = if x >= 0xf0 { 4 } else if x >= 0xe0 { 3 } else { 2 };
                if need > k {
                    n -= k;
                }
                break;
            }
            if x < 0x80 {
                break;
            }
        }
        let v: Vec<u8> = b.drain(..n).collect();
        String::from_utf8(v).unwrap_or_else(|e| sys::old_text(e.as_bytes()))
}
pub extern "C" fn process_write(id: i64, t: P) {
    let b = unsafe { st(t) }.as_bytes();
    if !b.is_empty() {
        with(id, (), |c| c.sys.write(b));
    }
}
pub extern "C" fn process_resize(id: i64, cols: i64, rows: i64) {
    with(id, (), |c| c.sys.resize(cols.clamp(1, 1000) as i16, rows.clamp(1, 1000) as i16));
}
pub extern "C" fn process_running(id: i64) -> i64 {
    with(id, false, |c| c.sys.running()) as i64
}
pub extern "C" fn process_stop(id: i64) {
    let c = usize::try_from(id).ok().and_then(|i| CHILDREN.lock().unwrap().get_mut(i).and_then(|c| c.take()));
    if let Some(c) = c {
        c.sys.stop();
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use std::ffi::c_void;
    type H = *mut c_void;
    #[repr(C)]
    struct Startup {
        cb: u32,
        text: [usize; 3],
        nums: [u32; 8],
        show: u16,
        cb2: u16,
        res: usize,
        std: [usize; 3],
        attrs: H,
    }
    #[repr(C)]
    struct Info {
        process: H,
        thread: H,
        ids: [u32; 2],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreatePipe(r: *mut H, w: *mut H, a: H, n: u32) -> i32;
        fn CreatePseudoConsole(size: u32, i: H, o: H, f: u32, c: *mut H) -> i32;
        fn ResizePseudoConsole(c: H, size: u32) -> i32;
        fn ClosePseudoConsole(c: H);
        fn InitializeProcThreadAttributeList(l: H, n: u32, f: u32, size: *mut usize) -> i32;
        fn UpdateProcThreadAttribute(l: H, f: u32, a: usize, v: H, n: usize, p: H, r: H) -> i32;
        fn CreateProcessW(n: H, cmd: *mut u16, a: H, b: H, inherit: i32, f: u32, env: H, dir: H, s: *mut Startup, i: *mut Info) -> i32;
        fn ReadFile(h: H, b: *mut u8, n: u32, got: *mut u32, o: H) -> i32;
        fn WriteFile(h: H, b: *const u8, n: u32, got: *mut u32, o: H) -> i32;
        fn CloseHandle(h: H) -> i32;
        fn WaitForSingleObject(h: H, ms: u32) -> u32;
        fn MultiByteToWideChar(page: u32, f: u32, b: *const u8, n: i32, o: *mut u16, m: i32) -> i32;
        fn TerminateProcess(h: H, code: u32) -> i32;
    }
    pub struct Sys {
        console: H,
        input: H,
        process: H,
    }
    unsafe impl Send for Sys {}
    fn size(c: i16, r: i16) -> u32 {
        (r as u32) << 16 | c as u32
    }

    /// Text of old commands such as `dir`, which do not write UTF-8.
    pub fn old_text(b: &[u8]) -> String {
        let mut o = vec![0u16; b.len()];
        let n = unsafe { MultiByteToWideChar(1, 0, b.as_ptr(), b.len() as i32, o.as_mut_ptr(), o.len() as i32) };
        String::from_utf16_lossy(&o[..n.max(0) as usize])
    }
    pub fn start(cmd: &str, cols: i16, rows: i16, text: Arc<Mutex<Vec<u8>>>) -> Option<Sys> {
        unsafe {
            let nil = std::ptr::null_mut();
            let (mut in_r, mut in_w, mut out_r, mut out_w, mut console) = (nil, nil, nil, nil, nil);
            if CreatePipe(&mut in_r, &mut in_w, nil, 0) == 0 || CreatePipe(&mut out_r, &mut out_w, nil, 0) == 0 {
                return None;
            }
            let bad = CreatePseudoConsole(size(cols, rows), in_r, out_w, 0, &mut console) < 0;
            CloseHandle(in_r);
            CloseHandle(out_w);
            if bad {
                return None;
            }
            let mut n = 0;
            InitializeProcThreadAttributeList(nil, 1, 0, &mut n);
            let mut list = vec![0u64; n.div_ceil(8)];
            let attrs = list.as_mut_ptr() as H;
            InitializeProcThreadAttributeList(attrs, 1, 0, &mut n);
            UpdateProcThreadAttribute(attrs, 0, 0x20016, console, 8, nil, nil);
            let mut s: Startup = std::mem::zeroed();
            s.cb = size_of::<Startup>() as u32;
            // Empty standard files, so that the program does not get ours.
            s.nums[7] = 0x100;
            s.attrs = attrs;
            let mut i: Info = std::mem::zeroed();
            let mut c: Vec<u16> = cmd.encode_utf16().chain([0]).collect();
            if CreateProcessW(nil, c.as_mut_ptr(), nil, nil, 0, 0x80000, nil, nil, &mut s, &mut i) == 0 {
                CloseHandle(in_w);
                CloseHandle(out_r);
                ClosePseudoConsole(console);
                return None;
            }
            CloseHandle(i.thread);
            let from = out_r as usize;
            std::thread::spawn(move || {
                let mut b = [0u8; 16384];
                let mut n = 0;
                while ReadFile(from as H, b.as_mut_ptr(), b.len() as u32, &mut n, std::ptr::null_mut()) != 0 && n > 0 {
                    // A program that writes faster than we read has to wait.
                    while text.lock().unwrap().len() > 1 << 22 {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    text.lock().unwrap().extend(&b[..n as usize]);
                }
                CloseHandle(from as H);
            });
            Some(Sys { console, input: in_w, process: i.process })
        }
    }
    impl Sys {
        pub fn write(&mut self, b: &[u8]) {
            let mut n = 0;
            unsafe { WriteFile(self.input, b.as_ptr(), b.len() as u32, &mut n, std::ptr::null_mut()) };
        }
        pub fn resize(&mut self, c: i16, r: i16) {
            unsafe { ResizePseudoConsole(self.console, size(c, r)) };
        }
        pub fn running(&mut self) -> bool {
            unsafe { WaitForSingleObject(self.process, 0) == 258 }
        }
        pub fn stop(self) {
            unsafe {
                TerminateProcess(self.process, 1);
                CloseHandle(self.input);
                CloseHandle(self.process);
                // This waits until the last output is read.
                let c = self.console as usize;
                std::thread::spawn(move || ClosePseudoConsole(c as H));
            }
        }
    }
}
#[cfg(not(windows))]
mod sys {
    use super::*;
    pub struct Sys;
    pub fn old_text(b: &[u8]) -> String {
        String::from_utf8_lossy(b).into_owned()
    }
    pub fn start(_: &str, _: i16, _: i16, _: Arc<Mutex<Vec<u8>>>) -> Option<Sys> {
        None
    }
    impl Sys {
        pub fn write(&mut self, _: &[u8]) {}
        pub fn resize(&mut self, _: i16, _: i16) {}
        pub fn running(&mut self) -> bool {
            false
        }
        pub fn stop(self) {}
    }
}
