//! `kin debug`: the compiler puts a call before every line, which may stop the program here.
//! A person or an AI model then looks at the variables and says how to go on.

use crate::{P, flush, st};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::net::TcpStream;
use std::sync::Mutex;

/// One call of a function: its name, the place it has reached, and what was shown of it last.
struct Call {
    name: String,
    at: i64,
    /// A line is one stop, also when it has several parts; every round of a loop counts anew.
    seen: i64,
    vars: Vec<(String, String)>,
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    /// To the next stop that was asked for.
    Go,
    /// The next line in this call or in one around it.
    Next(usize),
    /// The next line anywhere.
    Into,
}

struct State {
    files: Vec<(String, String)>,
    stops: Vec<(usize, i64)>,
    how: How,
    /// The thread that is looked at.
    of: Option<std::thread::ThreadId>,
    told: bool,
    /// An editor on the other side, instead of the terminal.
    editor: Option<BufReader<TcpStream>>,
}
static STATE: Mutex<Option<State>> = Mutex::new(None);
thread_local! {
    static CALLS: RefCell<Vec<Call>> = const { RefCell::new(vec![]) };
    static NOW: RefCell<Vec<(String, String)>> = const { RefCell::new(vec![]) };
}

fn file_of(at: i64) -> usize {
    (at >> 52) as usize
}
fn line_of(at: i64) -> i64 {
    at >> 32 & 0xf_ffff
}

/// Files with their text, and lines of the first one where the program stops. Without lines it
/// stops at the first line that runs.
pub fn begin(files: Vec<(String, String)>, stops: Vec<(usize, i64)>) {
    let how = if stops.is_empty() { How::Into } else { How::Go };
    let editor = std::env::var("KIN_DEBUG_EDITOR").ok().and_then(|p| TcpStream::connect(("127.0.0.1", p.parse().ok()?)).ok()).map(BufReader::new);
    *STATE.lock().unwrap() = Some(State { files, stops, how, of: None, told: false, editor });
}

pub extern "C" fn debug_enter(name: P) {
    let name = unsafe { st(name) }.to_string();
    CALLS.with_borrow_mut(|c| c.push(Call { name, at: 0, seen: 0, vars: vec![] }));
}
pub extern "C" fn debug_leave() {
    CALLS.with_borrow_mut(|c| c.pop());
}
/// A loop begins its next round.
pub extern "C" fn debug_round() {
    CALLS.with_borrow_mut(|c| {
        if let Some(c) = c.last_mut() {
            c.seen = 0;
        }
    });
}
/// Whether the program stops before this line.
pub extern "C" fn debug_line(at: i64) -> i64 {
    let line = at >> 32;
    let deep = CALLS.with_borrow_mut(|c| {
        let n = c.len();
        let l = c.last_mut()?;
        let same = l.seen == line;
        (l.at, l.seen) = (at, line);
        (!same).then_some(n)
    });
    let Some(deep) = deep else { return 0 };
    let me = std::thread::current().id();
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return 0 };
    let mine = s.of.is_none_or(|t| t == me);
    let stop = s.stops.contains(&(file_of(at), line_of(at)))
        || mine
            && match s.how {
                How::Go => false,
                How::Next(d) => deep <= d,
                How::Into => true,
            };
    if stop {
        s.of = Some(me);
        NOW.with_borrow_mut(|v| v.clear());
    }
    stop as i64
}
pub extern "C" fn debug_var(name: P, value: P) {
    let v = unsafe { (st(name).to_string(), st(value).to_string()) };
    NOW.with_borrow_mut(|n| {
        // A name that is used again further inside hides the one before.
        n.retain(|o| o.0 != v.0);
        n.push(v);
    });
}

fn short(s: &str, most: usize) -> String {
    let s = s.replace('\n', "\\n");
    if s.chars().count() <= most { s } else { s.chars().take(most).collect::<String>() + "..." }
}
fn place(files: &[(String, String)], at: i64) -> String {
    format!("{}:{}", files.get(file_of(at)).map_or("?", |f| &f.0), line_of(at))
}

/// The same for an editor: `stop`, `call` and `var` lines with tabs, then `ready`. It answers with
/// the words that a person writes.
fn tell(s: &mut State, now: &[(String, String)]) {
    let one = |t: &str| t.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t");
    let mut o = String::from("stop\n");
    CALLS.with_borrow(|c| {
        for c in c.iter().rev() {
            o += &format!("call\t{}\t{}\t{}\n", one(s.files.get(file_of(c.at)).map_or("", |f| &f.0)), line_of(c.at), one(&c.name));
        }
    });
    for (n, v) in now {
        o += &format!("var\t{}\t{}\n", one(n), one(&short(v, 20_000)));
    }
    o += "ready\n";
    let e = s.editor.as_mut().unwrap();
    let _ = e.get_mut().write_all(o.as_bytes());
}

const HELP: &str = "\
Enter or next   the next line          in    also into a function
out             back to the caller     go    to the next stop
stop 12         stop at line 12        stop shapes.kin:12   in another file
stop            all stops              clear 12, clear      take one or all away
all             every variable         NAME  one variable, whole
calls           how it came here       quit  end the program
";

/// Shows where the program is and asks how to go on.
pub extern "C" fn debug_wait() {
    flush();
    let now = NOW.with_borrow_mut(std::mem::take);
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return };
    if s.editor.is_some() {
        tell(s, &now);
    }
    let quiet = s.editor.is_some();
    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let paint = |c: &str, t: &str| if color { format!("\x1b[{c}m{t}\x1b[0m") } else { t.to_string() };
    let (calls, deep) = CALLS.with_borrow_mut(|c| {
        let l = c.last_mut().unwrap();
        // Only what is new since the last look at this call.
        let new: Vec<_> = now.iter().filter(|v| !l.vars.contains(v)).cloned().collect();
        l.vars = now.clone();
        if quiet {
            return (vec![], c.len());
        }
        let text = s.files.get(file_of(l.at)).and_then(|f| f.1.lines().nth((line_of(l.at) - 1).max(0) as usize)).unwrap_or("").trim();
        println!("{} {}", paint("94", &format!("{} {}", place(&s.files, l.at), l.name)), paint("1", text));
        for (n, v) in &new {
            println!("  {n} = {}", short(v, 160));
        }
        (c.iter().rev().map(|c| format!("{} {}", place(&s.files, c.at), c.name)).collect::<Vec<_>>(), c.len())
    });
    if !quiet && !s.told && std::io::stdin().is_terminal() {
        println!("{}", paint("90", "Enter: next line, in, out, go, stop 12, all, calls, quit, help"));
    }
    s.told = true;
    loop {
        if !quiet && std::io::stdin().is_terminal() {
            print!("{}", paint("94", "debug> "));
        }
        let _ = std::io::stdout().flush();
        let mut l = String::new();
        // Without more words the program goes on by itself.
        let n = match s.editor.as_mut() {
            Some(e) => e.read_line(&mut l),
            None => std::io::stdin().lock().read_line(&mut l),
        };
        if n.unwrap_or(0) == 0 {
            s.how = How::Go;
            s.stops.clear();
            return;
        }
        let l = l.trim();
        let (word, rest) = l.split_once(' ').map_or((l, ""), |(a, b)| (a, b.trim()));
        // `stop 12` is in the file that is shown.
        let spot = |s: &State, t: &str| -> Option<(usize, i64)> {
            let here = CALLS.with_borrow(|c| file_of(c.last().map_or(0, |c| c.at)));
            match t.rsplit_once(':') {
                Some((f, n)) => Some((s.files.iter().position(|x| x.0.replace('\\', "/").ends_with(f))?, n.parse().ok()?)),
                None => Some((here, t.parse().ok()?)),
            }
        };
        match word {
            // A variable may have the name of a command: `= go` shows it.
            "" | "next" => {
                s.how = How::Next(deep);
                return;
            }
            "in" => {
                s.how = How::Into;
                return;
            }
            "out" => {
                s.how = How::Next(deep.saturating_sub(1));
                return;
            }
            "go" => {
                s.how = How::Go;
                return;
            }
            "quit" => {
                crate::screen::restore();
                std::process::exit(0)
            }
            "all" => now.iter().for_each(|(n, v)| println!("  {n} = {}", short(v, 160))),
            "calls" => calls.iter().for_each(|c| println!("  {c}")),
            "help" => print!("{HELP}"),
            "stop" if rest.is_empty() => s.stops.iter().for_each(|(f, n)| println!("  {}:{n}", s.files[*f].0)),
            "clear" if rest.is_empty() => s.stops.clear(),
            "stop" | "clear" => match spot(s, rest) {
                Some(p) => {
                    s.stops.retain(|x| *x != p);
                    let lines = s.files[p.0].1.lines().count() as i64;
                    if word == "stop" && (p.1 < 1 || p.1 > lines) {
                        println!("  {} has {lines} lines", s.files[p.0].0);
                    } else if word == "stop" {
                        s.stops.push(p);
                    }
                }
                None => println!("  write `{word} 12` or `{word} shapes.kin:12`"),
            },
            _ => {
                let name = l.trim_start_matches('=').trim();
                match now.iter().find(|v| v.0 == name) {
                    Some(v) => println!("  {} = {}", v.0, v.1),
                    None => println!("  no variable `{name}` here; `help` shows the commands"),
                }
            }
        }
    }
}

/// How the program came to an error; empty when it is not looked at.
pub fn way() -> String {
    let Ok(g) = STATE.try_lock() else { return String::new() };
    let Some(s) = g.as_ref() else { return String::new() };
    CALLS.with(|c| c.try_borrow().map_or(String::new(), |c| c.iter().rev().take(20).map(|c| format!("\n  {} {}", place(&s.files, c.at), c.name)).collect()))
}

