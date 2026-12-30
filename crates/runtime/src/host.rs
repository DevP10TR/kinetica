//! What the compiler and the commands in Kinetica ask the program around it: `kin.host(what, text)`.

use crate::{P, mk_str, st};
use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};

static ANSWER: Mutex<Option<String>> = Mutex::new(None);

thread_local!(static MINE: RefCell<Option<Sender<String>>> = const { RefCell::new(None) });

/// Runs the compiler and the commands, whose code starts at `code`. An error is a bug in them.
pub fn ask(code: usize) -> Result<String, String> {
    let (tx, rx) = channel();
    let run = move || {
        // It ends with the thread, so that the other side stops waiting.
        MINE.set(Some(tx));
        crate::start(code);
        MINE.take();
    };
    std::thread::Builder::new().stack_size(crate::STACK).spawn(run).map_err(|e| e.to_string())?;
    match rx.recv() {
        Ok(e) => Err(e),
        Err(_) => ANSWER.lock().unwrap().take().ok_or("no answer".into()),
    }
}
/// Whether this thread runs the compiler or a command.
pub fn here() -> bool {
    MINE.with_borrow(|m| m.is_some())
}
/// An error in the thread of the compiler.
pub fn broke(text: &str) -> bool {
    MINE.with_borrow(|m| m.as_ref().is_some_and(|tx| tx.send(text.into()).is_ok()))
}

/// Answers to questions that only kin.exe knows.
static MORE: std::sync::OnceLock<fn(&str, &str) -> String> = std::sync::OnceLock::new();
pub fn more(f: fn(&str, &str) -> String) {
    let _ = MORE.set(f);
}

/// Grows with every ctrl+c.
pub static STOPS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// What one command leaves for the next one.
static KEPT: Mutex<String> = Mutex::new(String::new());

/// The checks of texts that the runtime reads itself. "" means that all is well.
fn look(what: &str, t: &str) -> String {
    match what {
        "stops" => STOPS.load(std::sync::atomic::Ordering::Relaxed).to_string(),
        "keep" => std::mem::replace(&mut *KEPT.lock().unwrap(), t.into()),
        "kept" => KEPT.lock().unwrap().clone(),
        // One line with its end; "" when there are no more.
        "line" => {
            let mut b = vec![];
            let _ = std::io::BufRead::read_until(&mut std::io::stdin().lock(), b'\n', &mut b);
            String::from_utf8_lossy(&b).into_owned()
        }
        // `100\nC:\a.log`: the text of a file from byte 100 on, after the number of its last byte.
        "tail" => {
            use std::io::{Read, Seek, SeekFrom};
            let (from, p) = t.split_once('\n').unwrap_or(("0", t));
            let from: u64 = from.parse().unwrap_or(0);
            let mut b = vec![];
            if let Ok(mut f) = std::fs::File::open(p) {
                let _ = f.seek(SeekFrom::Start(from)).and_then(|_| f.read_to_end(&mut b));
            }
            format!("{}\n{}", from + b.len() as u64, String::from_utf8_lossy(&b))
        }
        // `https://...\nC:\a.zip`: the number that the server answers, or an error.
        "fetch" => {
            let (url, to) = t.split_once('\n').unwrap_or((t, ""));
            let (url, to) = (crate::mk_str(url), crate::mk_str(to));
            let r = lib!(web_fetch(url => P, to => P) -> P);
            let all = unsafe { crate::st(r) }.to_string();
            [url, to, r].into_iter().for_each(|p| unsafe { crate::release_str(p) });
            all
        }
        "style" => crate::by_library(t, |p| crate::lib!(wrong_look(p => P) -> P)),
        "motion" => crate::by_library(t, |p| crate::lib!(motion_wrong(p => P) -> P)),
        "solid" => crate::by_library(t, |p| crate::lib!(wrong_solid(p => P) -> P)),
        "part" => crate::by_library(t, |p| crate::lib!(wrong_name(p => P) -> P)),
        "color" => crate::by_library(t, |p| crate::lib!(wrong_color(p => P) -> P)),
        "colors" => crate::by_library(t, |_| crate::lib!(color_names() -> P)),
        "path" => crate::by_library(t, |p| crate::lib!(path_wrong(p => P) -> P)),
        "pattern" => crate::by_library(t, |p| crate::lib!(pattern_error(p => P) -> P)),
        _ => MORE.get().map_or(String::new(), |f| f(what, t)),
    }
}
pub extern "C" fn host(what: P, t: P) -> P {
    let (what, t) = unsafe { (st(what), st(t)) };
    if what == "answer" {
        *ANSWER.lock().unwrap() = Some(t.into());
        return mk_str("");
    }
    mk_str(&look(what, t))
}
