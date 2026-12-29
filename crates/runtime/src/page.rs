//! Websites from ready parts, without HTML: `web.run(8080, visit)`.
//!
//! Every visitor has a thread of their own that runs `visit`. After something happened in the browser,
//! the function draws the whole page again and the browser changes only what is different.

use crate::web::{self, Request, Response};
use crate::{P, items, mk_list, mk_str, st, str_list};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The function of the program that makes a page, and the code that calls it.
#[derive(Clone, Copy)]
struct Visit {
    code: extern "C" fn(P, P),
    me: usize,
}
impl Visit {
    fn new(f: P, code: i64) -> Self {
        Visit { code: unsafe { std::mem::transmute::<usize, extern "C" fn(P, P)>(code as usize) }, me: unsafe { crate::threads::forever(f) } as usize }
    }
    fn go(self) {
        (self.code)(self.me as P, std::ptr::null_mut());
    }
}

const MOST: usize = 2000;
/// Bytes that a page may send at once: what people type.
const MOST_EVENT: usize = 2 << 20;
/// A visitor who gives no sign for so long has left. Browsers slow down hidden pages to one sign per minute.
const GONE: Duration = Duration::from_secs(180);
const ANSWER: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Event {
    values: HashMap<String, String>,
    click: String,
    path: String,
    reply: Option<Sender<Answer>>,
}

#[derive(Default, Clone)]
struct Answer {
    html: String,
    outline: String,
    side: String,
    main: String,
    title: String,
    path: String,
    say: String,
    every: f64,
    cookies: Vec<(String, String)>,
    links: Vec<String>,
    broken: bool,
}

struct Visitor {
    id: String,
    rx: Receiver<Event>,
    reply: Option<Sender<Answer>>,
    /// What still has to be told to the program.
    values: HashMap<String, String>,
    click: String,
    /// What the present round has.
    now: HashMap<String, String>,
    clicked: String,
    path: String,
    moved: bool,
    fresh: bool,
    over: bool,
    /// Writes a file: pictures go into the page.
    file: bool,
    saved: HashMap<String, String>,
    cookies: Vec<(String, String)>,
    say: String,
    page: Draft,
}

impl Draft {
    fn here(&mut self) -> &mut String {
        if self.in_bar {
            &mut self.bar
        } else if self.in_side {
            &mut self.side
        } else {
            &mut self.html
        }
    }
    fn close(&mut self) {
        match self.open.pop() {
            Some("aside") => self.in_side = false,
            Some("bar") => self.in_bar = false,
            Some("tile") => self.here().push_str("</a>"),
            Some(_) => self.here().push_str("</div>"),
            None => {}
        }
    }
}
/// The page as far as it is drawn in this round.
#[derive(Default)]
struct Draft {
    html: String,
    side: String,
    in_side: bool,
    bar: String,
    in_bar: bool,
    /// The headings, for `web.contents`.
    heads: Vec<String>,
    contents: bool,
    outline: String,
    open: Vec<&'static str>,
    ids: HashMap<String, usize>,
    title: String,
    named: bool,
    theme: String,
    style: String,
    wide: bool,
    every: f64,
    links: Vec<String>,
    /// The rules of `web.style`.
    rules: Vec<(String, String)>,
    motions: usize,
}

thread_local!(static ME: RefCell<Option<Visitor>> = const { RefCell::new(None) });
struct Place {
    to: Sender<Event>,
    since: Instant,
    /// Has done something; a page that was only fetched makes room first.
    used: bool,
}
static VISITORS: Mutex<Option<HashMap<String, Place>>> = Mutex::new(None);
/// Files that some page shows; nothing else is handed out.
static FILES: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn visitors<T>(f: impl FnOnce(&mut HashMap<String, Place>) -> T) -> T {
    f(VISITORS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o += "&amp;",
            '<' => o += "&lt;",
            '>' => o += "&gt;",
            '"' => o += "&quot;",
            '\'' => o += "&#39;",
            _ => o.push(c),
        }
    }
    o
}

/// `code` and **strong** inside a sentence.
fn rich(s: &str) -> String {
    let parts: Vec<&str> = s.split('`').collect();
    let mut o = String::new();
    for (i, p) in parts.iter().enumerate() {
        if i % 2 == 1 && i + 1 < parts.len() {
            let _ = write!(o, "<code>{}</code>", esc(p));
            continue;
        }
        if i % 2 == 1 {
            o.push('`');
        }
        let bold: Vec<&str> = p.split("**").collect();
        for (j, b) in bold.iter().enumerate() {
            match (j % 2 == 1, j + 1 < bold.len()) {
                (true, true) => o += &format!("<b>{}</b>", esc(b)),
                (true, false) => o += &format!("**{}", esc(b)),
                _ => o += &esc(b),
            }
        }
    }
    o.replace('\n', "<br>")
}

/// Colors for Kinetica code.
fn paint(src: &str) -> String {
    const WORDS: &[&str] = &[
        "start", "to", "thing", "kind", "match", "const", "use", "if", "else", "while", "each", "repeat", "in", "give", "say", "ask", "break", "continue", "and", "or", "not", "mut", "let", "true", "false", "none", "test", "expect",
    ];
    let c: Vec<char> = src.chars().collect();
    let mut o = String::new();
    let mut i = 0;
    let mut put = |class: &str, a: usize, b: usize| {
        let t = esc(&c[a..b].iter().collect::<String>());
        if class.is_empty() { o += &t } else { o += &format!("<i class={class}>{t}</i>") }
    };
    while i < c.len() {
        let a = i;
        if c[i] == '#' {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            put("o", a, i);
        } else if c[i] == '"' {
            let mut depth = 0;
            i += 1;
            while i < c.len() && c[i] != '\n' && (c[i] != '"' || depth > 0) {
                match c[i] {
                    '\\' => i += 1,
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            i = (i + 1).min(c.len());
            put("s", a, i);
        } else if c[i].is_alphanumeric() || c[i] == '_' {
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            let w: String = c[a..i].iter().collect();
            let class = if WORDS.contains(&w.as_str()) {
                "k"
            } else if c[a].is_uppercase() || c[a].is_ascii_digit() || ["int", "uint", "num", "flag", "text"].contains(&w.as_str()) {
                "t"
            } else if c.get(i) == Some(&'(') {
                "fn"
            } else {
                ""
            };
            put(class, a, i);
        } else {
            i += 1;
            put("", a, i);
        }
    }
    o
}

/// Whether this thread draws a page for a visitor.
pub fn inside() -> bool {
    ME.with(|m| m.try_borrow().map_or(true, |v| v.is_some()))
}
fn draw(f: impl FnOnce(&mut Visitor)) {
    ME.with_borrow_mut(|v| match v {
        Some(v) => f(v),
        None => {
            // Said once: nobody sees this part.
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Relaxed) {
                crate::flush();
                eprintln!("note: a part of a page outside of `web.run` shows nothing; answer a request with `web.send`");
            }
        }
    });
}

impl Visitor {
    fn put(&mut self, html: &str) {
        self.page.here().push_str(html);
    }
    /// A line for programs and AI models, which read no HTML.
    fn tell(&mut self, s: &str) {
        let deep = "  ".repeat(self.page.open.len());
        for l in s.lines() {
            let _ = writeln!(self.page.outline, "{deep}{l}");
        }
    }
    /// The second part with the same label is `label~2`.
    fn id(&mut self, kind: &str, label: &str) -> String {
        let k = format!("{kind}:{label}");
        let n = self.page.ids.entry(k.clone()).or_insert(0);
        *n += 1;
        if *n == 1 { k } else { format!("{k}~{n}") }
    }
    fn value(&mut self, id: &str, old: String) -> String {
        self.now.get(id).cloned().unwrap_or(old)
    }

    /// Ends a round. Returns whether the program has to go on.
    fn round(&mut self) -> bool {
        loop {
            if self.over {
                return false;
            }
            if self.fresh {
                self.fresh = false;
                self.page = Draft::default();
                return true;
            }
            // First what was typed, then the click, then a clean page with the result.
            let more = !self.now.is_empty() || !self.clicked.is_empty() || std::mem::take(&mut self.moved);
            self.now.clear();
            self.clicked.clear();
            if !self.values.is_empty() {
                self.now = std::mem::take(&mut self.values);
                self.fresh = true;
            } else if !self.click.is_empty() {
                self.clicked = std::mem::take(&mut self.click);
                self.fresh = true;
            } else if more {
                self.fresh = true;
            } else {
                self.answer();
                self.wait();
            }
        }
    }

    fn wait(&mut self) {
        let Ok(e) = self.rx.recv_timeout(GONE) else {
            self.over = true;
            visitors(|v| v.remove(&self.id));
            return;
        };
        self.reply = e.reply;
        self.values = e.values;
        self.click = e.click;
        if !e.path.is_empty() {
            self.path = e.path;
        }
        self.moved = false;
        self.fresh = self.values.is_empty() && self.click.is_empty();
    }

    fn answer(&mut self) {
        let mut d = std::mem::take(&mut self.page);
        while !d.open.is_empty() {
            d.close();
        }
        if d.contents && d.heads.len() > 1 {
            let links: String = d.heads.iter().enumerate().map(|(i, h)| format!("<button data-h=\"h:{i}\">{h}</button>")).collect();
            d.html = format!("<div class=text>{}</div><nav class=toc aria-label=\"On this page\"><b>On this page</b>{links}</nav>", d.html);
        }
        let main = if d.wide { " class=wide" } else { "" };
        let theme = if d.theme.is_empty() { String::new() } else { format!(" data-theme={}", d.theme) };
        let style = if d.style.is_empty() { String::new() } else { format!(" style=\"{}\"", d.style) };
        let (class, side) = if d.side.is_empty() { ("", String::new()) } else { (" class=sided", format!("<aside><button class=mb data-m aria-label=Menu>Menu</button>{}</aside>", d.side)) };
        let (barred, bar) = if d.bar.is_empty() { ("", String::new()) } else { (" data-bar", format!("<header>{}</header>", d.bar)) };
        let side = bar + &side;
        let rules: String = d.rules.iter().map(|r| r.1.as_str()).collect();
        let rules = if rules.is_empty() { rules } else { format!("<style>{rules}</style>") };
        let open = format!("<div id=k{class}{barred}{theme}{style}>{rules}");
        let a = Answer {
            html: format!("{open}{side}<main{main}>{}</main></div>", d.html),
            side: format!("{open}{side}"),
            main: d.html,
            outline: d.outline,
            title: d.title,
            path: self.path.clone(),
            say: std::mem::take(&mut self.say),
            every: d.every,
            cookies: std::mem::take(&mut self.cookies),
            links: d.links,
            broken: false,
        };
        if let Some(r) = self.reply.take() {
            let _ = r.send(a);
        }
    }
}

/// A runtime error ends only the page of one visitor. Returns false when this thread has no visitor.
pub fn broke(text: &str) -> bool {
    ME.with(|m| {
        let Ok(mut m) = m.try_borrow_mut() else { return false };
        let Some(v) = m.as_mut() else { return false };
        eprintln!("{text}");
        visitors(|a| a.remove(&v.id));
        if let Some(r) = v.reply.take() {
            let _ = r.send(Answer { html: "Something went wrong on this page.".into(), outline: format!("{text}\n"), broken: true, ..Default::default() });
        }
        true
    })
}

fn start(f: Visit, cookies: &[(String, String)], file: bool) -> Option<(String, Sender<Event>)> {
    let id = web::secret();
    let (tx, rx) = mpsc::channel();
    let there = visitors(|v| {
        if v.len() >= MOST {
            let old = v.iter().filter(|(_, p)| !p.used).min_by_key(|(_, p)| p.since).map(|(k, _)| k.clone());
            if old.is_none_or(|k| v.remove(&k).is_none()) {
                return false;
            }
        }
        v.insert(id.clone(), Place { to: tx.clone(), since: Instant::now(), used: false });
        true
    });
    if !there {
        return None;
    }
    let mut v = Visitor {
        id: id.clone(),
        rx,
        reply: None,
        values: HashMap::new(),
        click: String::new(),
        now: HashMap::new(),
        clicked: String::new(),
        path: "/".into(),
        moved: false,
        fresh: true,
        over: false,
        file,
        saved: cookies.iter().filter_map(|(k, v)| Some((web::pct(k.strip_prefix("kin_")?, false), web::pct(v, false)))).collect(),
        cookies: vec![],
        say: String::new(),
        page: Draft::default(),
    };
    let go = std::thread::Builder::new().stack_size(crate::STACK).name("kin-page".into()).spawn(move || {
        crate::prepare_thread();
        v.wait();
        ME.set(Some(v));
        loop {
            f.go();
            crate::flush();
            // A function without a loop draws one page; it starts again for the next event.
            let more = ME.with_borrow_mut(|v| {
                let v = v.as_mut().unwrap();
                if !v.over && !v.page.html.is_empty() || !v.page.side.is_empty() {
                    v.fresh = false;
                    // Values given to a function that has ended are lost, so it gets no second round for them.
                    if v.round() {
                        v.fresh = true;
                    }
                } else if !v.over {
                    v.answer();
                    v.wait();
                }
                !v.over
            });
            if !more {
                break;
            }
        }
        ME.set(None);
    });
    if go.is_err() {
        visitors(|v| v.remove(&id));
        return None;
    }
    Some((id, tx))
}

fn ask(to: &Sender<Event>, mut e: Event) -> Option<Answer> {
    let (tx, rx) = mpsc::channel();
    e.reply = Some(tx);
    to.send(e).ok()?;
    rx.recv_timeout(ANSWER).ok()
}

fn reply(status: u16, kind: &str, body: impl Into<Vec<u8>>) -> Response {
    Response { status, content_type: kind.into(), extra: vec![], body: body.into() }
}

const CSS: &str = include_str!("page.css");
const JS: &str = include_str!("page.js");

fn whole(body: &str, title: &str, script: &str) -> String {
    format!(
        "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{CSS}</style><body><div id=all>{body}</div><div id=toast role=status></div><script>{script}</script></body></html>",
        esc(title)
    )
}
/// Text inside a script.
fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || " .,!?:-_/".contains(c) { o.push(c) } else { c.encode_utf16(&mut [0; 2]).iter().for_each(|u| o += &format!("\\u{u:04x}")) }
    }
    o + "\""
}

static VISITED: AtomicBool = AtomicBool::new(false);
/// Whether anybody asked for a page since the last call.
pub fn visited() -> bool {
    VISITED.swap(false, Relaxed)
}

fn serve(f: Visit, req: &Request) -> Response {
    VISITED.store(true, Relaxed);
    const HTML: &str = "text/html; charset=utf-8";
    const TEXT: &str = "text/plain; charset=utf-8";
    let get = |v: &[(String, String)], n: &str| v.iter().find(|x| x.0 == n).map(|x| x.1.clone()).unwrap_or_default();
    let cookies = |a: &Answer| a.cookies.iter().map(|(k, v)| ("Set-Cookie".to_string(), format!("kin_{}={}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Lax", web::url_encode(k), web::url_encode(v)))).collect::<Vec<_>>();
    if req.path == "/_kin" {
        if req.method != "POST" {
            return reply(405, TEXT, "");
        }
        let id = get(&req.form, "s");
        if !get(&req.form, "x").is_empty() {
            visitors(|v| v.remove(&id));
            return reply(204, "", "");
        }
        let Some(to) = visitors(|v| {
            v.get_mut(&id).map(|p| {
                p.used = true;
                p.to.clone()
            })
        }) else { return reply(410, TEXT, "gone") };
        let values = req.form.iter().filter_map(|(k, v)| Some((k.strip_prefix("v.")?.to_string(), v.clone()))).collect();
        let Some(a) = ask(&to, Event { values, click: get(&req.form, "c"), path: get(&req.form, "p"), reply: None }) else { return reply(410, TEXT, "gone") };
        let mut r = reply(if a.broken { 500 } else { 200 }, HTML, a.html.clone());
        r.extra = cookies(&a);
        for (n, v) in [("X-Path", &a.path), ("X-Title", &a.title), ("X-Say", &a.say), ("X-Every", &a.every.to_string())] {
            r.extra.push((n.into(), web::url_encode(v)));
        }
        return r;
    }
    if req.path == "/_kin/file" {
        let p = get(&req.query, "p");
        let known = FILES.lock().unwrap().as_ref().is_some_and(|f| f.contains(&p));
        return match web::safe_path(&p).filter(|_| known).and_then(|p| std::fs::read(p).ok()) {
            Some(b) => reply(200, web::mime(&p), b),
            None => reply(404, TEXT, "not found"),
        };
    }
    if req.method != "GET" && req.method != "HEAD" {
        return reply(405, TEXT, "");
    }
    // Browsers ask for these on their own; they are no visitors.
    if req.path == "/favicon.ico" || req.path == "/robots.txt" || req.path.starts_with("/.well-known/") {
        return reply(404, TEXT, "not found");
    }
    let Some((id, to)) = start(f, &req.cookies, false) else { return reply(503, TEXT, "too many visitors") };
    let a = ask(&to, Event { path: req.path.clone(), ..Default::default() });
    if req.method == "HEAD" || a.is_none() {
        visitors(|v| v.remove(&id));
    }
    let Some(a) = a else { return reply(504, TEXT, "the page takes too long") };
    if a.broken {
        return reply(500, TEXT, a.html);
    }
    let script = format!("const SID={},EVERY={},SAY={};{JS}{}", js(&id), a.every, js(&a.say), include_str!("page_live.js"));
    let mut r = reply(200, HTML, whole(&a.html, &a.title, &script));
    r.extra = cookies(&a);
    // Another website may not show this one inside of it and catch the clicks.
    for (k, v) in [("Cache-Control", "no-store"), ("X-Frame-Options", "SAMEORIGIN"), ("Referrer-Policy", "same-origin")] {
        r.extra.push((k.into(), v.into()));
    }
    r
}

/// `KIN_WEB="/ ; input Name=Ann ; click Add"`: a visit without a browser, printed as an outline.
fn script(f: Visit, steps: &str) {
    crate::flush();
    let Some((id, to)) = start(f, &[], false) else { return };
    let mut seen = (String::new(), String::new());
    for s in steps.split([';', '\n']).map(str::trim).filter(|s| !s.is_empty()) {
        let (word, rest) = s.split_once(' ').unwrap_or((s, ""));
        let mut e = Event::default();
        match word {
            "click" => e.click = format!("b:{rest}"),
            "input" => {
                let (k, v) = rest.split_once('=').unwrap_or((rest, ""));
                e.values.insert(format!("i:{}", k.trim()), v.trim().into());
            }
            "wait" => std::thread::sleep(Duration::from_secs_f64(rest.parse().unwrap_or(0.0))),
            p if p.starts_with('/') => e.path = s.into(),
            _ => println!("steps are: /path, click LABEL, input LABEL=VALUE, wait SECONDS"),
        }
        let Some(a) = ask(&to, e) else { break };
        crate::flush();
        println!("> {s}");
        if seen.0 != a.path && !a.broken {
            println!("{} {}", a.path, a.title);
        }
        if !a.say.is_empty() {
            println!("message {}", a.say);
        }
        // After the first look only what is different, to save reading.
        let old: Vec<&str> = seen.1.lines().collect();
        let new: Vec<&str> = a.outline.lines().collect();
        if seen.0 != a.path || a.broken {
            print!("{}", a.outline);
        } else {
            old.iter().filter(|l| !new.contains(l)).for_each(|l| println!("- {}", l.trim_start()));
            new.iter().filter(|l| !old.contains(l)).for_each(|l| println!("+ {}", l.trim_start()));
        }
        if a.broken {
            std::process::exit(1);
        }
        seen = (a.path, a.outline);
    }
    visitors(|v| v.remove(&id));
}

fn run(port: i64, f: Visit, all: bool) -> i64 {
    if let Ok(s) = std::env::var("KIN_WEB") {
        script(f, &s);
        return 1;
    }
    let ip = if all { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
    let Ok(port) = u16::try_from(port) else { return 0 };
    let mut l = TcpListener::bind((ip, port));
    // Our own server from a moment ago may still hold the port.
    for _ in 0..30 {
        if l.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        l = TcpListener::bind((ip, port));
    }
    let Ok(l) = l else { return 0 };
    if port == 0 || l.set_nonblocking(true).is_err() {
        return 0;
    }
    println!("http://127.0.0.1:{port}");
    crate::flush();
    let stop = Arc::new(AtomicBool::new(false));
    let end = stop.clone();
    let listen = std::thread::spawn(move || {
        while !end.load(Relaxed) {
            let Ok((mut s, _)) = l.accept() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            let end = end.clone();
            let _ = std::thread::Builder::new().spawn(move || {
                web::talk(&mut s, &end, !all, MOST_EVENT, |r| Some(serve(f, r)));
            });
        }
    });
    while !crate::stopping() {
        std::thread::sleep(Duration::from_millis(30));
    }
    stop.store(true, Relaxed);
    let _ = listen.join();
    visitors(|v| v.clear());
    crate::check_stop();
    1
}
pub extern "C" fn page_run(port: i64, f: P, code: i64) -> i64 {
    run(port, Visit::new(f, code), false)
}
pub extern "C" fn page_run_all(port: i64, f: P, code: i64) -> i64 {
    run(port, Visit::new(f, code), true)
}

/// Visits every page that can be reached by links and writes all of them into one file.
pub extern "C" fn page_write(file: P, f: P, code: i64) -> i64 {
    let f = Visit::new(f, code);
    let (mut todo, mut seen) = (vec!["/".to_string()], HashSet::from(["/".to_string()]));
    let (mut side, mut body, mut first) = (None, String::new(), String::new());
    while let Some(p) = todo.pop() {
        let Some((id, to)) = start(f, &[], true) else { return 0 };
        let a = ask(&to, Event { path: p.clone(), ..Default::default() });
        visitors(|v| v.remove(&id));
        let Some(a) = a.filter(|a| !a.broken) else { return 0 };
        for l in a.links.iter().rev().filter(|l| l.starts_with('/')) {
            if seen.insert(l.clone()) {
                todo.push(l.clone());
            }
        }
        let class = if a.html.contains("<main class=wide>") { " class=wide" } else { "" };
        let hidden = if side.is_some() { " hidden" } else { "" };
        if side.is_none() {
            (side, first) = (Some(a.side), a.title.clone());
        }
        let _ = write!(body, "<main{class} data-p=\"{}\" data-t=\"{}\"{hidden}>{}</main>", esc(&p), esc(&a.title), a.main);
    }
    let script = format!("{}{}", JS.replace("async function send()", "var send=async function()"), include_str!("page_file.js"));
    std::fs::write(unsafe { st(file) }, whole(&format!("{}{body}</div>", side.unwrap_or_default()), &first, &script)).is_ok() as i64
}

pub extern "C" fn page_show() -> i64 {
    ME.with_borrow_mut(|v| v.as_mut().is_some_and(|v| v.round())) as i64
}
pub extern "C" fn page_path() -> P {
    // Outside of a page it is the path of the request that `web.next` gave.
    match ME.with_borrow(|v| v.as_ref().map(|v| v.path.clone())) {
        Some(s) => mk_str(&s),
        None => crate::web::web_path(),
    }
}
pub extern "C" fn page_go(p: P) {
    let p = unsafe { st(p) };
    draw(|v| {
        if v.path != p && p.starts_with('/') {
            v.path = p.into();
            v.moved = true;
        }
    });
}
pub extern "C" fn page_refresh(s: f64) {
    draw(|v| v.page.every = if s > 0.0 { s.max(0.2) } else { 0.0 });
}
pub extern "C" fn page_message(t: P) {
    let t = unsafe { st(t) };
    draw(|v| v.say = t.into());
}
pub extern "C" fn page_name(t: P) {
    let t = unsafe { st(t) };
    draw(|v| (v.page.title, v.page.named) = (t.into(), true));
}
pub extern "C" fn page_save(n: P, t: P) {
    let (n, t) = unsafe { (st(n).to_string(), st(t).to_string()) };
    draw(|v| {
        v.cookies.retain(|c| c.0 != n);
        v.cookies.push((n.clone(), t.clone()));
        v.saved.insert(n, t);
    });
}
pub extern "C" fn page_saved(n: P) -> P {
    let n = unsafe { st(n) };
    let s = ME.with_borrow(|v| v.as_ref().and_then(|v| v.saved.get(n).cloned()).unwrap_or_default());
    mk_str(&s)
}

// ---- look ----

pub extern "C" fn page_theme(t: P) {
    let t = unsafe { st(t) };
    draw(|v| v.page.theme = if t == "dark" || t == "light" { t.into() } else { String::new() });
}
fn css(c: &str) -> Option<([f32; 4], String)> {
    if let Some((a, b)) = c.split_once('|') {
        let (a, b) = (css(a)?, css(b)?);
        return Some((a.0, format!("light-dark({},{})", a.1, b.1)));
    }
    let c = crate::draw::color(c)?;
    let b = |x: f32| (x * 255.0).round() as u8;
    Some((c, format!("#{:02x}{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]), b(c[3]))))
}
/// Dark or light text, whichever reads better on a color.
fn on(c: [f32; 4]) -> &'static str {
    if 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] > 0.58 { "#111114" } else { "#ffffff" }
}
pub extern "C" fn page_accent(c: P) {
    let c = unsafe { st(c) };
    if let Some((_, s)) = css(c) {
        let (a, b) = c.split_once('|').unwrap_or((c, c));
        let on = |c| css(c).map_or("#ffffff", |c| on(c.0));
        draw(|v| v.page.style += &format!("--main:{s};--on:light-dark({},{});", on(a), on(b)));
    }
}
pub extern "C" fn page_back(c: P) {
    if let Some((c, s)) = css(unsafe { st(c) }) {
        let scheme = if on(c) == "#ffffff" { "dark" } else { "light" };
        draw(|v| v.page.style += &format!("--bg:{s};color-scheme:{scheme};"));
    }
}
pub extern "C" fn page_wide() {
    draw(|v| v.page.wide = true);
}

// ---- parts ----

pub extern "C" fn page_title(t: P) {
    let t = unsafe { st(t) };
    draw(|v| {
        if v.page.title.is_empty() {
            v.page.title = t.into();
        }
        v.tell(&format!("# {t}"));
        v.put(&format!("<h1>{}</h1>", rich(t)));
    });
}
fn text(t: P, open: &str, close: &str, mark: &str) {
    let t = unsafe { st(t) };
    draw(|v| {
        v.tell(&format!("{mark}{t}"));
        v.put(&format!("{open}{}{close}", rich(t)));
    });
}
pub extern "C" fn page_heading(t: P) {
    let t = unsafe { st(t) };
    draw(|v| {
        v.tell(&format!("## {t}"));
        let id = if v.page.in_side || v.page.in_bar || v.page.open.iter().any(|o| matches!(*o, "card" | "tile" | "columns")) {
            String::new()
        } else {
            v.page.heads.push(esc(&t.replace(['`', '*'], "")));
            format!(" id=\"h:{}\"", v.page.heads.len() - 1)
        };
        v.put(&format!("<h2{id}>{}</h2>", rich(t)));
    });
}
pub extern "C" fn page_text(t: P) {
    text(t, "<p>", "</p>", "");
}
pub extern "C" fn page_note(t: P) {
    text(t, "<p class=note>", "</p>", "");
}
pub extern "C" fn page_code(t: P, kind: P) {
    let (t, kind) = unsafe { (st(t).trim_end(), st(kind)) };
    draw(|v| {
        v.tell(&format!("```\n{t}\n```"));
        v.put(&format!("<div class=src><pre>{}</pre><button class=cp data-c>Copy</button></div>", if kind == "kin" { paint(t) } else { esc(t) }));
    });
}
pub extern "C" fn page_line() {
    draw(|v| v.put("<hr>"));
}
pub extern "C" fn page_space(h: f64) {
    draw(|v| v.put(&format!("<div style=\"height:{}px\"></div>", h.clamp(0.0, 4000.0))));
}
pub extern "C" fn page_list(xs: P) {
    let xs = unsafe { items(xs) };
    draw(|v| {
        let mut s = String::from("<ul>");
        for x in xs {
            let x = unsafe { st(*x as P) };
            v.tell(&format!("- {x}"));
            let _ = write!(s, "<li>{}</li>", rich(x));
        }
        v.put(&(s + "</ul>"));
    });
}
pub extern "C" fn page_table(head: P, rows: P) {
    let cells = |r: P| unsafe { items(r) }.iter().map(|x| unsafe { st(*x as P) }).collect::<Vec<_>>();
    let (head, rows) = (cells(head), unsafe { items(rows) });
    draw(|v| {
        let row = |r: &[&str], t: &str| format!("<tr>{}</tr>", r.iter().map(|c| format!("<{t}>{}</{t}>", rich(c))).collect::<String>());
        let mut s = format!("<table>{}", if head.is_empty() { String::new() } else { row(&head, "th") });
        v.tell(&head.join(" | "));
        for r in rows {
            let r = cells(*r as P);
            v.tell(&r.join(" | "));
            s += &row(&r, "td");
        }
        v.put(&(s + "</table>"));
    });
}
pub extern "C" fn page_progress(x: f64) {
    let x = (if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 } * 100.0).round();
    draw(|v| {
        v.tell(&format!("progress {x}%"));
        v.put(&format!("<div class=bar role=progressbar aria-valuenow={x}><i style=\"width:{x}%\"></i></div>"));
    });
}
fn good(to: &str) -> bool {
    ["/", "#", "https://", "http://", "mailto:"].iter().any(|p| to.starts_with(p)) && !to.starts_with("//")
}
pub extern "C" fn page_link(t: P, to: P) {
    let (t, to) = unsafe { (st(t), st(to)) };
    let to = if good(to) { to } else { "#" };
    draw(|v| {
        v.page.links.push(to.into());
        v.tell(&format!("link {t} -> {to}"));
        let now = if to == v.path && !v.file { " class=on aria-current=page" } else { "" };
        let out = if to.starts_with("http") { " rel=noopener" } else { "" };
        v.put(&format!("<a href=\"{}\"{now}{out}>{}</a> ", esc(to), rich(t)));
    });
}
fn address(v: &Visitor, p: &str) -> String {
    if v.file {
        let b = web::safe_path(p).and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
        return format!("data:{};base64,{}", web::mime(p), web::base64(&b));
    }
    FILES.lock().unwrap().get_or_insert_default().insert(p.into());
    format!("/_kin/file?p={}", web::url_encode(p))
}
pub extern "C" fn page_image(p: P, w: f64) {
    let p = unsafe { st(p) };
    draw(|v| {
        v.tell(&format!("image {p}"));
        let w = if w > 0.0 { format!(" width={w}") } else { String::new() };
        let s = format!("<img src=\"{}\"{w} alt=\"\">", address(v, p));
        v.put(&s);
    });
}
pub extern "C" fn page_file(t: P, p: P) {
    let (t, p) = unsafe { (st(t), st(p)) };
    draw(|v| {
        v.tell(&format!("file {t} -> {p}"));
        let name = p.rsplit(['/', '\\']).next().unwrap_or(p);
        let s = format!("<a href=\"{}\" download=\"{}\">{}</a> ", address(v, p), esc(name), rich(t));
        v.put(&s);
    });
}
/// The same as `draw.icon`: 24 x 24, drawn with lines.
pub extern "C" fn page_icon(size: f64, color: P, paths: P) {
    let c = css(unsafe { st(color) }).map_or("currentColor".into(), |c| c.1);
    let paths = unsafe { items(paths) };
    let s: String = paths.iter().map(|p| {
        let (own, p) = crate::draw::own_color(unsafe { st(*p as P) }, "");
        let own = css(own).map_or(String::new(), |c| format!(" stroke=\"{}\"", c.1));
        format!("<path{own} pathLength=1 d=\"{}\"/>", esc(p))
    }).collect();
    draw(|v| v.put(&format!("<svg class=i width={size} height={size} viewBox=\"0 0 24 24\" fill=none stroke=\"{c}\" stroke-width=2 stroke-linecap=round stroke-linejoin=round aria-hidden=true>{s}</svg>")));
}
pub extern "C" fn page_html(t: P) {
    let t = unsafe { st(t) };
    draw(|v| v.put(t));
}

// ---- parts that people use ----

pub extern "C" fn page_button(t: P) -> i64 {
    let t = unsafe { st(t) };
    let mut hit = false;
    draw(|v| {
        let id = v.id("b", t);
        hit = v.clicked == id;
        v.tell(&format!("button {}", &id[2..]));
        v.put(&format!("<button class=b id=\"{}\">{}</button>", esc(&id), rich(t)));
    });
    hit as i64
}
/// `make` gets the escaped id and value.
fn field(label: &str, old: &str, make: impl FnOnce(&str, &str, &str) -> String) -> String {
    let mut out = old.to_string();
    draw(|v| {
        let id = v.id("i", label);
        out = v.value(&id, out.clone());
        v.tell(&format!("input {} = {out}", &id[2..]));
        let s = make(&esc(&id), &esc(&out), &out);
        v.put(&s);
    });
    out
}
fn label(t: &str) -> String {
    if t.is_empty() { String::new() } else { format!("<span>{}</span>", rich(t)) }
}
pub extern "C" fn page_input(l: P, old: P) -> P {
    let (l, old) = unsafe { (st(l), st(old)) };
    mk_str(&field(l, old, |id, v, _| format!("<label class=f>{}<input id=\"{id}\" value=\"{v}\" data-v=\"{v}\" autocomplete=off></label>", label(l))))
}
pub extern "C" fn page_password(l: P, old: P) -> P {
    let (l, old) = unsafe { (st(l), st(old)) };
    mk_str(&field(l, old, |id, v, _| format!("<label class=f>{}<input type=password id=\"{id}\" data-v=\"{v}\"></label>", label(l))))
}
pub extern "C" fn page_area(l: P, old: P, lines: i64) -> P {
    let (l, old) = unsafe { (st(l), st(old)) };
    mk_str(&field(l, old, |id, v, _| format!("<label class=f>{}<textarea id=\"{id}\" rows={} data-v=\"{v}\">\n{v}</textarea></label>", label(l), lines.clamp(1, 60))))
}
fn check(l: P, on: i64, class: &str) -> i64 {
    let l = unsafe { st(l) };
    let old = if on != 0 { "true" } else { "false" };
    (field(l, old, |id, v, _| format!("<label class=c><input type=checkbox{class} id=\"{id}\" data-v={v}{}>{}</label>", if v == "true" { " checked" } else { "" }, rich(l))) == "true") as i64
}
pub extern "C" fn page_check(l: P, on: i64) -> i64 {
    check(l, on, "")
}
pub extern "C" fn page_toggle(l: P, on: i64) -> i64 {
    check(l, on, " class=sw role=switch")
}
pub extern "C" fn page_slider(l: P, x: f64, from: f64, to: f64) -> f64 {
    let l = unsafe { st(l) };
    let step = if from.fract() == 0.0 && to.fract() == 0.0 && to - from >= 10.0 { 1.0 } else { (to - from).abs() / 100.0 };
    let v = field(l, &x.to_string(), |id, v, _| format!("<label class=f>{}<input type=range id=\"{id}\" min={from} max={to} step={step} value={v} data-v={v}></label>", label(l)));
    // The browser may send anything.
    v.parse::<f64>().ok().filter(|v| v.is_finite()).map_or(x, |v| v.max(from.min(to)).min(to.max(from)))
}
pub extern "C" fn page_choose(l: P, xs: P, at: i64) -> i64 {
    let (l, xs) = unsafe { (st(l), items(xs)) };
    let v = field(l, &at.to_string(), |id, v, _| {
        let o: String = xs.iter().enumerate().map(|(i, x)| format!("<option value={i}{}>{}</option>", if i.to_string() == v { " selected" } else { "" }, esc(unsafe { st(*x as P) }))).collect();
        format!("<label class=f>{}<select id=\"{id}\" data-v=\"{v}\">{o}</select></label>", label(l))
    });
    v.parse().ok().filter(|i| (0..xs.len() as i64).contains(i)).unwrap_or(at)
}
pub extern "C" fn page_tabs(xs: P, at: i64) -> i64 {
    let xs = unsafe { items(xs) };
    let v = field("tabs", &at.to_string(), |id, v, _| {
        let o: String = xs.iter().enumerate().map(|(i, x)| format!("<button role=tab data-t={i} aria-selected={}>{}</button>", i.to_string() == v, esc(unsafe { st(*x as P) }))).collect();
        format!("<div class=tabs role=tablist id=\"{id}\">{o}</div>")
    });
    v.parse().ok().filter(|i| (0..xs.len() as i64).contains(i)).unwrap_or(at)
}
/// Finds among the links below it, in the browser.
pub extern "C" fn page_search(l: P) {
    let l = esc(unsafe { st(l) });
    draw(|v| v.put(&format!("<input type=search data-s id=\"s:{l}\" placeholder=\"{l}\" aria-label=\"{l}\">")));
}

// ---- layout ----

fn open(html: &str, name: &'static str) {
    draw(|v| {
        v.tell(name);
        v.put(html);
        v.page.open.push(name);
    });
}
pub extern "C" fn page_row() {
    open("<div class=row>", "row");
}
pub extern "C" fn page_card() {
    open("<div class=card>", "card");
}
pub extern "C" fn page_columns(n: i64) {
    open(&format!("<div class=cols style=\"--n:{}\">", n.clamp(1, 12)), "columns");
}
/// Until `web.end()`: how the parts in it appear and move.
pub extern "C" fn page_motion(t: P, pos: i64) {
    let t = unsafe { st(t) };
    match crate::motion::parse(t) {
        Ok((class, vars)) => {
            draw(|v| {
                v.page.motions += 1;
                // On another page it is another group, which appears again.
                let id = format!("m:{}:{}", v.path, v.page.motions);
                v.tell("motion");
                v.put(&format!("<div class=\"{class}\" id=\"{}\" style=\"{vars}\">", esc(&id)));
                v.page.open.push("motion");
            });
        }
        Err(e) => crate::fail("R09", pos, &e),
    }
}
/// A box with a look of its own, in the words of `kui.box`.
pub extern "C" fn page_box(t: P, pos: i64) {
    match crate::motion::both(unsafe { st(t) }, |s| crate::motion::css(s, "")) {
        Ok(s) => open(&format!("<div class=box style=\"{s}\">"), "box"),
        Err(e) => crate::fail("R09", pos, &e),
    }
}
pub extern "C" fn page_style(name: P, t: P, pos: i64) {
    let name = unsafe { st(name) };
    let s = crate::style::bad_part(name).map_or_else(|| crate::motion::both(unsafe { st(t) }, |s| crate::motion::rule(name, s)), Err);
    match s {
        Ok(r) => draw(|v| {
            v.page.rules.push((name.into(), r));
        }),
        Err(e) => crate::fail("R09", pos, &e),
    }
}
/// The picture that `draw` made, as a part of the page.
pub extern "C" fn page_drawing(w: f64) {
    if !inside() {
        return;
    }
    let s = crate::draw::with(|d| {
        let (dw, dh) = d.size();
        let w = if w > 0.0 { w } else { dw };
        d.svg(&format!(" class=\"i dw\" width=\"{w}\" height=\"{}\" aria-hidden=\"true\"", w * dh / dw.max(1e-9)))
    });
    if let Some(s) = s {
        // Names inside of a picture hold for the whole page.
        let n = ME.with_borrow_mut(|v| v.as_mut().map_or(0, |v| {
            let n = v.page.ids.entry("drawing".into()).or_insert(0);
            *n += 1;
            *n
        }));
        let s = s.replace("id=\"g", &format!("id=\"p{n}g")).replace("url(#g", &format!("url(#p{n}g")).replace("<path ", "<path pathLength=\"1\" ");
        draw(|v| v.put(&s));
    }
}
pub extern "C" fn page_side() {
    draw(|v| {
        v.tell("side");
        v.page.open.push("aside");
        v.page.in_side = true;
    });
}
pub extern "C" fn page_end() {
    draw(|v| v.page.close());
}
/// The line at the top, which stays while the page moves.
pub extern "C" fn page_bar() {
    draw(|v| {
        v.tell("bar");
        v.page.open.push("bar");
        v.page.in_bar = true;
    });
}
/// "On this page": the headings, at the right on a wide screen.
pub extern "C" fn page_contents() {
    draw(|v| v.page.contents = true);
}
/// A card that is a link as a whole.
pub extern "C" fn page_tile(to: P) {
    let to = unsafe { st(to) };
    let to = if good(to) { to } else { "#" };
    draw(|v| {
        v.page.links.push(to.into());
        v.tell(&format!("tile -> {to}"));
        v.put(&format!("<a class=tile href=\"{}\">", esc(to)));
        v.page.open.push("tile");
    });
}

// ---- what all visitors share ----

#[derive(Default)]
struct Shared {
    texts: BTreeMap<String, String>,
    lists: BTreeMap<String, Vec<String>>,
    file: Option<String>,
}
static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
fn shared<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    f(SHARED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}
impl Shared {
    fn keep(&self) {
        let Some(file) = &self.file else { return };
        let line = |s: &str| s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t");
        let mut o = String::from("kinetica shared 1\n");
        self.texts.iter().for_each(|(k, v)| o += &format!("t\t{}\t{}\n", line(k), line(v)));
        self.lists.iter().for_each(|(k, v)| v.iter().for_each(|v| o += &format!("l\t{}\t{}\n", line(k), line(v))));
        // The old file stays whole until the new one is written.
        let new = format!("{file}.new");
        if std::fs::write(&new, o).and_then(|_| std::fs::rename(&new, file)).is_err() {
            eprintln!("cannot write {file}");
        }
    }
}
/// Keeps the shared values in a file. False when it holds something else or cannot be written.
pub extern "C" fn shared_file(p: P) -> i64 {
    let p = unsafe { st(p) }.to_string();
    let line = |s: &str| {
        let (mut o, mut it) = (String::new(), s.chars());
        while let Some(c) = it.next() {
            o.push(if c != '\\' { c } else { match it.next() { Some('n') => '\n', Some('r') => '\r', Some('t') => '\t', x => x.unwrap_or('\\') } });
        }
        o
    };
    shared(|s| {
        match std::fs::read_to_string(&p) {
            Ok(t) if t.starts_with("kinetica shared 1\n") => {
                (s.texts, s.lists) = Default::default();
                for l in t.lines().skip(1) {
                    let mut x = l.splitn(3, '\t');
                    if let (Some(k), Some(n), Some(v)) = (x.next(), x.next(), x.next()) {
                        if k == "t" { drop(s.texts.insert(line(n), line(v))) } else { s.lists.entry(line(n)).or_default().push(line(v)) }
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return 0,
        }
        s.file = Some(p.clone());
        s.keep();
        std::path::Path::new(&p).is_file() as i64
    })
}
pub extern "C" fn shared_get(n: P) -> P {
    let n = unsafe { st(n) };
    mk_str(&shared(|s| s.texts.get(n).cloned().unwrap_or_default()))
}
pub extern "C" fn shared_set(n: P, t: P) {
    let (n, t) = unsafe { (st(n), st(t)) };
    shared(|s| {
        s.texts.insert(n.into(), t.into());
        s.keep();
    });
}
pub extern "C" fn shared_add(n: P, by: i64) -> i64 {
    let n = unsafe { st(n) };
    shared(|s| {
        let v = s.texts.get(n).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0).saturating_add(by);
        s.texts.insert(n.into(), v.to_string());
        s.keep();
        v
    })
}
pub extern "C" fn shared_push(n: P, t: P) {
    let (n, t) = unsafe { (st(n), st(t)) };
    shared(|s| {
        s.lists.entry(n.into()).or_default().push(t.into());
        s.keep();
    });
}
pub extern "C" fn shared_list(n: P) -> P {
    let n = unsafe { st(n) };
    let v = shared(|s| s.lists.get(n).cloned().unwrap_or_default());
    if v.is_empty() { mk_list(&[]) } else { str_list(v.iter().map(|s| s.as_str())) }
}
/// By text and not by number: another visitor may have changed the list.
pub extern "C" fn shared_remove(n: P, t: P) -> i64 {
    let (n, t) = unsafe { (st(n), st(t)) };
    shared(|s| {
        let Some(l) = s.lists.get_mut(n) else { return 0 };
        let Some(i) = l.iter().position(|x| x == t) else { return 0 };
        l.remove(i);
        s.keep();
        1
    })
}
