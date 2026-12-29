//! What editors ask for: all errors of a text that is being written, and `kin debug` in the
//! protocol that VS Code and many others speak (DAP: JSON with a length before it).

use crate::project::Sources;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// `kin check FILE --editor`: the text comes from input. Every error is a line with tabs: code,
/// file, line, column, message, hint, name of the fix, and for each change its two places and text.
pub fn check(file: &str) {
    let mut t = String::new();
    if std::io::stdin().read_to_string(&mut t).is_err() {
        crate::die("the input is not UTF-8 text");
    }
    let src = Sources::load(file, t);
    let names = src.names();
    let one = |t: &str| t.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t");
    let spot = |p: crate::diag::Pos| (names.get((p.line >> 20) as usize).map_or(String::new(), |n| n.to_string()), p.line & 0xf_ffff, p.col);
    for d in crate::problems(file, &crate::front::check("check", &src)) {
        let (f, line, col) = spot(d.pos);
        let mut v = vec![d.code.to_string(), one(&f), line.to_string(), col.to_string(), one(&d.msg), one(d.hint.as_deref().or(d.cause.as_deref()).unwrap_or(""))];
        if let Some((name, edits)) = &d.fix {
            v.push(one(name));
            for e in edits {
                let (a, b) = (spot(e.start), spot(e.end));
                v.extend([a.1, a.2, b.1, b.2].map(|n| n.to_string()));
                v.push(one(&e.text));
            }
        }
        println!("{}", v.join("\t"));
    }
}

// ---- JSON, as much as the protocol needs ----

#[derive(Clone, Debug, PartialEq)]
enum J {
    Null,
    Flag(bool),
    Num(f64),
    Text(String),
    List(Vec<J>),
    Map(Vec<(String, J)>),
}
impl J {
    fn at(&self, k: &str) -> &J {
        if let J::Map(m) = self { m.iter().find(|x| x.0 == k).map_or(&J::Null, |x| &x.1) } else { &J::Null }
    }
    fn text(&self) -> &str {
        if let J::Text(t) = self { t } else { "" }
    }
    fn num(&self) -> i64 {
        if let J::Num(n) = self { *n as i64 } else { 0 }
    }
    fn list(&self) -> &[J] {
        if let J::List(v) = self { v } else { &[] }
    }
    fn write(&self, o: &mut String) {
        match self {
            J::Null => *o += "null",
            J::Flag(b) => *o += if *b { "true" } else { "false" },
            J::Num(n) => *o += &n.to_string(),
            J::Text(t) => {
                o.push('"');
                for c in t.chars() {
                    match c {
                        '"' => *o += "\\\"",
                        '\\' => *o += "\\\\",
                        c if c < ' ' => *o += &format!("\\u{:04x}", c as u32),
                        c => o.push(c),
                    }
                }
                o.push('"');
            }
            J::List(v) => {
                o.push('[');
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    x.write(o);
                }
                o.push(']');
            }
            J::Map(v) => {
                o.push('{');
                for (i, (k, x)) in v.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    J::Text(k.clone()).write(o);
                    o.push(':');
                    x.write(o);
                }
                o.push('}');
            }
        }
    }
}
fn read(b: &[u8], i: &mut usize, deep: usize) -> Option<J> {
    let skip = |i: &mut usize| while b.get(*i).is_some_and(|c| c.is_ascii_whitespace()) { *i += 1 };
    skip(i);
    if deep > 60 {
        return None;
    }
    Some(match *b.get(*i)? {
        b'{' | b'[' => {
            let map = b[*i] == b'{';
            let end = if map { b'}' } else { b']' };
            *i += 1;
            let (mut m, mut l) = (vec![], vec![]);
            loop {
                skip(i);
                if *b.get(*i)? == end {
                    *i += 1;
                    break if map { J::Map(m) } else { J::List(l) };
                }
                if !m.is_empty() || !l.is_empty() {
                    if b[*i] != b',' {
                        return None;
                    }
                    *i += 1;
                }
                let v = read(b, i, deep + 1)?;
                if !map {
                    l.push(v);
                    continue;
                }
                skip(i);
                if *b.get(*i)? != b':' {
                    return None;
                }
                *i += 1;
                m.push((v.text().to_string(), read(b, i, deep + 1)?));
            }
        }
        b'"' => {
            *i += 1;
            let mut o = vec![];
            loop {
                let c = *b.get(*i)?;
                *i += 1;
                match c {
                    b'"' => break,
                    b'\\' => {
                        let e = *b.get(*i)?;
                        *i += 1;
                        match e {
                            b'n' => o.push(b'\n'),
                            b't' => o.push(b'\t'),
                            b'r' => o.push(b'\r'),
                            b'b' => o.push(8),
                            b'f' => o.push(12),
                            b'u' => {
                                let hex = |i: &mut usize| {
                                    let n = u16::from_str_radix(std::str::from_utf8(b.get(*i..*i + 4)?).ok()?, 16).ok()?;
                                    *i += 4;
                                    Some(n)
                                };
                                let mut u = vec![hex(i)?];
                                if (0xd800..0xdc00).contains(&u[0]) && b.get(*i..*i + 2) == Some(b"\\u") {
                                    *i += 2;
                                    u.push(hex(i)?);
                                }
                                o.extend(String::from_utf16_lossy(&u).bytes());
                            }
                            c => o.push(c),
                        }
                    }
                    c => o.push(c),
                }
            }
            J::Text(String::from_utf8(o).ok()?)
        }
        b't' | b'f' | b'n' => {
            let (w, v) = match b[*i] {
                b't' => ("true", J::Flag(true)),
                b'f' => ("false", J::Flag(false)),
                _ => ("null", J::Null),
            };
            if !b[*i..].starts_with(w.as_bytes()) {
                return None;
            }
            *i += w.len();
            v
        }
        _ => {
            let a = *i;
            while b.get(*i).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
                *i += 1;
            }
            J::Num(std::str::from_utf8(&b[a..*i]).ok()?.parse().ok()?)
        }
    })
}
fn t(s: impl Into<String>) -> J {
    J::Text(s.into())
}
fn n(x: i64) -> J {
    J::Num(x as f64)
}
fn map<const N: usize>(v: [(&str, J); N]) -> J {
    J::Map(v.into_iter().map(|(k, x)| (k.to_string(), x)).collect())
}

// ---- the debugger for editors ----

/// What goes to the editor; the threads write in turns.
#[derive(Clone)]
struct Out(Arc<Mutex<i64>>);
impl Out {
    fn send(&self, mut v: Vec<(&str, J)>) {
        let mut seq = self.0.lock().unwrap();
        *seq += 1;
        v.insert(0, ("seq", n(*seq)));
        let mut o = String::new();
        J::Map(v.into_iter().map(|(k, x)| (k.into(), x)).collect()).write(&mut o);
        let mut s = std::io::stdout().lock();
        let _ = write!(s, "Content-Length: {}\r\n\r\n{o}", o.len());
        let _ = s.flush();
    }
    fn event(&self, name: &str, body: J) {
        self.send(vec![("type", t("event")), ("event", t(name)), ("body", body)]);
    }
}

/// The last stop: calls (file, line, name) and variables.
#[derive(Default)]
struct Stop {
    calls: Vec<(String, i64, String)>,
    vars: Vec<(String, String)>,
}

fn message(r: &mut impl BufRead) -> Option<J> {
    let mut len = 0;
    loop {
        let mut l = String::new();
        if r.read_line(&mut l).ok()? == 0 {
            return None;
        }
        let l = l.trim();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            len = v.trim().parse().ok()?;
        }
    }
    if len == 0 || len > 64 << 20 {
        return None;
    }
    let mut b = vec![0; len];
    r.read_exact(&mut b).ok()?;
    read(&b, &mut 0, 0)
}

/// `kin debug-server`: started by the editor. The program itself is a process of its own.
pub fn serve() {
    let out = Out(Arc::new(Mutex::new(0)));
    let stop = Arc::new(Mutex::new(Stop::default()));
    let line: Arc<Mutex<Option<std::net::TcpStream>>> = Default::default();
    let child: Arc<Mutex<Option<Child>>> = Default::default();
    let mut wanted: HashMap<String, Vec<i64>> = HashMap::new();
    let mut launch = J::Null;
    let mut input = BufReader::new(std::io::stdin());
    let say = |w: &str| {
        if let Some(c) = line.lock().unwrap().as_mut() {
            let _ = c.write_all(format!("{w}\n").as_bytes());
        }
    };
    while let Some(m) = message(&mut input) {
        let what = m.at("command").text().to_string();
        let a = m.at("arguments");
        let mut wrong = None;
        let mut body = J::Null;
        match what.as_str() {
            "initialize" => body = map([("supportsConfigurationDoneRequest", J::Flag(true)), ("supportsTerminateRequest", J::Flag(true)), ("supportsEvaluateForHovers", J::Flag(true))]),
            "launch" => launch = a.clone(),
            "setBreakpoints" => {
                let f = full(a.at("source").at("path").text());
                let lines: Vec<i64> = a.at("breakpoints").list().iter().map(|b| b.at("line").num()).collect();
                body = map([("breakpoints", J::List(lines.iter().map(|l| map([("verified", J::Flag(true)), ("line", n(*l))])).collect()))]);
                // While the program stands it can be told at once; one that runs learns it at its next stop.
                let old = wanted.insert(f.clone(), lines.clone()).unwrap_or_default();
                let short = f.replace('\\', "/");
                old.iter().for_each(|l| say(&format!("clear {short}:{l}")));
                lines.iter().for_each(|l| say(&format!("stop {short}:{l}")));
            }
            "configurationDone" => {
                if let Err(e) = begin(&launch, &wanted, &out, &stop, &line, &child) {
                    wrong = Some(e);
                }
            }
            "threads" => body = map([("threads", J::List(vec![map([("id", n(1)), ("name", t("program"))])]))]),
            "stackTrace" => {
                let s = stop.lock().unwrap();
                let v: Vec<J> = s
                    .calls
                    .iter()
                    .enumerate()
                    .map(|(i, (f, l, name))| {
                        let short = f.rsplit(['/', '\\']).next().unwrap_or(f);
                        map([("id", n(i as i64 + 1)), ("name", t(name)), ("line", n(*l)), ("column", n(1)), ("source", map([("name", t(short)), ("path", t(f))]))])
                    })
                    .collect();
                body = map([("totalFrames", n(v.len() as i64)), ("stackFrames", J::List(v))]);
            }
            // Only the innermost call has its variables.
            "scopes" => {
                let v = if a.at("frameId").num() == 1 { vec![map([("name", t("Variables")), ("variablesReference", n(1)), ("expensive", J::Flag(false))])] } else { vec![] };
                body = map([("scopes", J::List(v))]);
            }
            "variables" => {
                let s = stop.lock().unwrap();
                body = map([("variables", J::List(s.vars.iter().map(|(k, v)| map([("name", t(k)), ("value", t(v)), ("variablesReference", n(0))])).collect()))]);
            }
            "evaluate" => match stop.lock().unwrap().vars.iter().find(|v| v.0 == a.at("expression").text().trim()) {
                Some(v) => body = map([("result", t(&v.1)), ("variablesReference", n(0))]),
                None => wrong = Some("only the name of a variable can be shown".into()),
            },
            "continue" => {
                body = map([("allThreadsContinued", J::Flag(true))]);
                say("go");
            }
            "next" => say("next"),
            "stepIn" => say("in"),
            "stepOut" => say("out"),
            "terminate" | "disconnect" => {
                if let Some(c) = child.lock().unwrap().as_mut() {
                    let _ = c.kill();
                }
            }
            _ => wrong = Some(format!("{what} is not known here")),
        }
        let mut r = vec![("type", t("response")), ("request_seq", m.at("seq").clone()), ("command", t(&what)), ("success", J::Flag(wrong.is_none()))];
        match wrong {
            Some(e) => r.push(("message", t(e))),
            None => r.push(("body", body)),
        }
        out.send(r);
        match what.as_str() {
            "launch" => out.event("initialized", J::Null),
            "disconnect" => break,
            _ => {}
        }
    }
    if let Some(c) = child.lock().unwrap().as_mut() {
        let _ = c.kill();
    }
}

fn full(p: &str) -> String {
    std::path::absolute(p).map_or(p.into(), |p| p.to_string_lossy().into_owned())
}

type Shared<T> = Arc<Mutex<T>>;
fn begin(launch: &J, wanted: &HashMap<String, Vec<i64>>, out: &Out, stop: &Shared<Stop>, line: &Shared<Option<std::net::TcpStream>>, child: &Shared<Option<Child>>) -> Result<(), String> {
    let file = full(launch.at("program").text());
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let mut c = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    // It stops at the first line, where it is told all stops, of all its files.
    c.arg("debug").arg(&file).arg("--").args(launch.at("args").list().iter().map(|a| a.text()));
    if let d @ [_, ..] = launch.at("cwd").text().as_bytes() {
        c.current_dir(String::from_utf8_lossy(d).as_ref());
    }
    c.env("KIN_DEBUG_EDITOR", port.to_string()).env("NO_COLOR", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut p = c.spawn().map_err(|e| format!("cannot start the program: {e}"))?;
    let mut pipes = vec![];
    for (kind, r) in [("stdout", p.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>)), ("stderr", p.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>))] {
        let (Some(r), out) = (r, out.clone()) else { continue };
        pipes.push(std::thread::spawn(move || {
            let mut r = BufReader::new(r);
            let mut b = vec![];
            while r.read_until(b'\n', &mut b).is_ok_and(|n| n > 0) {
                out.event("output", map([("category", t(kind)), ("output", t(String::from_utf8_lossy(&b)))]));
                b.clear();
            }
        }));
    }
    *child.lock().unwrap() = Some(p);
    // The program comes to us; one with errors ends before that.
    let _ = listener.set_nonblocking(true);
    let (out, stop, line, child) = (out.clone(), stop.clone(), line.clone(), child.clone());
    let mut stops: Vec<String> = wanted.iter().flat_map(|(f, v)| v.iter().map(move |l| format!("stop {}:{l}", f.replace('\\', "/")))).collect();
    stops.push(if launch.at("stopOnEntry") == &J::Flag(true) { "again".into() } else { "go".into() });
    let here = |stops: &[String], file: &str, l: i64| stops.iter().any(|s| s == &format!("stop {}:{l}", file.replace('\\', "/")));
    std::thread::spawn(move || {
        let ended = |child: &Shared<Option<Child>>| child.lock().unwrap().as_mut().and_then(|c| c.try_wait().ok().flatten());
        let conn = loop {
            if let Ok((c, _)) = listener.accept() {
                break Some(c);
            }
            if ended(&child).is_some() {
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        if let Some(c) = conn {
            let _ = c.set_nonblocking(false);
            let _ = c.set_nodelay(true);
            let mut r = BufReader::new(c.try_clone().unwrap());
            *line.lock().unwrap() = Some(c);
            let mut s = Stop::default();
            let mut first = true;
            let mut l = String::new();
            while r.read_line(&mut l).is_ok_and(|n| n > 0) {
                let f: Vec<String> = l.trim_end_matches('\n').split('\t').map(plain).collect();
                match (f[0].as_str(), f.len()) {
                    ("stop", _) => s = Stop::default(),
                    ("call", 4) => s.calls.push((full(&f[1]), f[2].parse().unwrap_or(0), f[3].clone())),
                    ("var", 3) => s.vars.push((f[1].clone(), f[2].clone())),
                    ("ready", _) => {
                        let at = s.calls.first().map_or((String::new(), 0), |c| (c.0.clone(), c.1));
                        *stop.lock().unwrap() = std::mem::take(&mut s);
                        let mut wait = true;
                        if first {
                            first = false;
                            let mut g = line.lock().unwrap();
                            for w in &stops {
                                if w == "again" || w == "go" && here(&stops, &at.0, at.1) {
                                    continue;
                                }
                                wait = w != "go";
                                let _ = g.as_mut().unwrap().write_all(format!("{w}\n").as_bytes());
                            }
                            wait = wait || stops.last().is_some_and(|s| s == "again");
                        }
                        if wait {
                            out.event("stopped", map([("reason", t("step")), ("threadId", n(1)), ("allThreadsStopped", J::Flag(true))]));
                        }
                    }
                    _ => {}
                }
                l.clear();
            }
        }
        pipes.into_iter().for_each(|p| drop(p.join()));
        let code = loop {
            if let Some(s) = ended(&child) {
                break s.code().unwrap_or(1);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        out.event("exited", map([("exitCode", n(code as i64))]));
        out.event("terminated", J::Null);
    });
    Ok(())
}
/// Undoes the escapes of `one`.
fn plain(s: &str) -> String {
    let mut o = String::new();
    let mut c = s.chars();
    while let Some(x) = c.next() {
        match (x, x == '\\') {
            (_, true) => match c.next() {
                Some('n') => o.push('\n'),
                Some('t') => o.push('\t'),
                Some(x) => o.push(x),
                None => {}
            },
            _ => o.push(x),
        }
    }
    o
}
