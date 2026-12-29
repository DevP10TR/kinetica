//! What the compiler written in Kinetica asks the program around it: `kin.host(what, text)`.

use crate::{P, mk_str, st};
use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};

static REQUEST: Mutex<String> = Mutex::new(String::new());
static ANSWER: Mutex<Option<String>> = Mutex::new(None);

static BUSY: Mutex<()> = Mutex::new(());
thread_local!(static MINE: RefCell<Option<Sender<String>>> = const { RefCell::new(None) });

/// Runs the compiler, whose code starts at `code`, with a request. An error is a bug in the compiler.
pub fn ask(request: String, code: usize) -> Result<String, String> {
    let _one = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    *REQUEST.lock().unwrap() = request;
    *ANSWER.lock().unwrap() = None;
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

/// Grows with every ctrl+c.
pub static STOPS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// What one command leaves for the next one.
static KEPT: Mutex<String> = Mutex::new(String::new());

/// Brings what an address has into a file: the number that the server answers, or an error.
fn fetch(t: &str) -> Result<u32, String> {
    use std::io::Write;
    const MOST: usize = 2_000_000_000;
    let (url, to) = t.split_once('\n').ok_or("no place")?;
    let mut f = std::io::BufWriter::new(std::fs::File::create(to).map_err(|e| format!("cannot write {to}: {e}"))?);
    let (mut bad, mut n) = (None, 0);
    let code = crate::http::ask("GET", url, &["Accept: */*"], &[], &mut |_, b| {
        n += b.len();
        bad = f.write_all(b).err();
        bad.is_none() && n <= MOST
    })?;
    match bad.or(f.flush().err()) {
        Some(e) => Err(format!("cannot write {to}: {e}")),
        None if n > MOST => Err(format!("{url}: too large")),
        None => Ok(code as u32),
    }
}

/// The checks of texts that the runtime reads itself. "" means that all is well.
fn look(what: &str, t: &str) -> String {
    match what {
        "request" => std::mem::take(&mut *REQUEST.lock().unwrap()),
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
        "fetch" => fetch(t).map_or_else(|e| e, |c| c.to_string()),
        "style" => crate::style::parse(t).err().unwrap_or_default(),
        "motion" => crate::motion::parse(t).err().unwrap_or_default(),
        "solid" => crate::scene::solid::parse(t).err().unwrap_or_default(),
        "part" => crate::style::bad_part(t).unwrap_or_default(),
        "color" => crate::draw::bad_word(t).unwrap_or("").into(),
        "colors" => crate::draw::COLORS.iter().map(|c| c.0).collect::<Vec<_>>().join(" "),
        "path" => crate::draw::svg_path(t).1.map_or(String::new(), |(i, e)| format!("{i} {e}")),
        "pattern" => crate::pattern::Pattern::new(t).err().map_or(String::new(), |(i, e)| format!("{i} {e}")),
        _ => String::new(),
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
