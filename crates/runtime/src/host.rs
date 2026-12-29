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
/// An error in the thread of the compiler.
pub fn broke(text: &str) -> bool {
    MINE.with_borrow(|m| m.as_ref().is_some_and(|tx| tx.send(text.into()).is_ok()))
}

/// The checks of texts that the runtime reads itself. "" means that all is well.
fn look(what: &str, t: &str) -> String {
    match what {
        "request" => std::mem::take(&mut *REQUEST.lock().unwrap()),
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
