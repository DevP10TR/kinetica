//! Websites and small servers with no packages: HTTP/1.1 and HTML helpers.

use crate::{P, flush, mk_str, st};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
#[cfg(not(windows))]
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_HEADER: usize = 32 * 1024;
const MAX_BODY: usize = 10 * 1024 * 1024;
const MAX_FILE: u64 = 64 * 1024 * 1024;
#[cfg(not(windows))]
const MAX_GET: usize = 8 * 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(5);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
/// From the first letter of a request to the end of its head, and of its body.
const HEAD_TIME: Duration = Duration::from_secs(10);
const BODY_TIME: Duration = Duration::from_secs(60);
/// Connections at the same time; each has a thread.
const MAX_TALKS: usize = 1000;
const REPLY_TIMEOUT: Duration = Duration::from_secs(60);
const LIVE_PATH: &str = "/__kin_live";

#[derive(Clone)]
pub struct Request {
    pub method: String,
    target: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub form: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    pub cookies: Vec<(String, String)>,
    body: Vec<u8>,
    keep: bool,
}

pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub extra: Vec<(String, String)>,
    pub body: Vec<u8>,
}

struct Incoming {
    req: Request,
    tx: Sender<Response>,
}

enum Reply {
    Live(Sender<Response>),
    Scripted,
}

struct Current {
    req: Request,
    reply: Reply,
    answered: bool,
}

enum Source {
    Live { rx: Receiver<Incoming>, stop: Arc<AtomicBool> },
    Script(VecDeque<String>),
}

struct Web {
    source: Source,
    current: Option<Current>,
    status: u16,
    cookies: Vec<(String, String)>,
    parts: Vec<(String, String)>,
}

struct Shared {
    tx: Mutex<Sender<Incoming>>,
    stop: Arc<AtomicBool>,
    id: String,
    local: bool,
}

static WEB: Mutex<Option<Web>> = Mutex::new(None);
static LIVE_ID: Mutex<String> = Mutex::new(String::new());
/// Requests that a client still waits for.
static BUSY: AtomicUsize = AtomicUsize::new(0);
struct Busy;
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.fetch_sub(1, Ordering::SeqCst);
    }
}
static SEQ: Mutex<u64> = Mutex::new(0);

enum ReadErr {
    Closed,
    Bad(u16, &'static str),
}

fn new_id() -> String {
    let mut n = SEQ.lock().unwrap();
    *n += 1;
    format!("{:x}{:x}{:x}", crate::now_ms().max(0.0) as u64, std::process::id(), *n)
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| *c != '\r' && *c != '\n' && *c != '\0').collect()
}

fn find_sub(h: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || h.len() < needle.len() {
        return None;
    }
    h.windows(needle.len()).position(|w| w == needle)
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn pct(s: &str, plus: bool) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        if plus && c == b'+' {
            out.push(b' ');
        } else {
            out.push(c);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for &c in s.as_bytes() {
        if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b'~') {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

fn parse_pairs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in s.split('&') {
        if part.is_empty() {
            continue;
        }
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        out.push((pct(k, true), pct(v, true)));
    }
    out
}

fn parse_cookies(headers: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (k, v) in headers {
        if k == "cookie" {
            for piece in v.split(';') {
                if let Some((name, value)) = piece.trim().split_once('=') {
                    let name = name.trim();
                    if !name.is_empty() {
                        out.push((name.to_string(), value.trim().to_string()));
                    }
                }
            }
        }
    }
    out
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn build_request(method: String, target: &str, headers: Vec<(String, String)>, body: Vec<u8>, version: String) -> Request {
    let target = target.split('#').next().unwrap_or("").to_string();
    let (raw_path, raw_query) = target.split_once('?').unwrap_or((&target, ""));
    let path = pct(raw_path, false);
    let query = parse_pairs(raw_query);
    let form = parse_pairs(&String::from_utf8_lossy(&body));
    let cookies = parse_cookies(&headers);
    let conn = header_value(&headers, "connection").unwrap_or("").to_ascii_lowercase();
    let keep = if version == "HTTP/1.0" { conn.contains("keep-alive") } else { !conn.contains("close") };
    Request { method, target, path, query, form, headers, cookies, body, keep }
}

fn parse_script(line: &str) -> Option<Request> {
    let line = line.trim();
    let (method, rest) = line.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    if rest.is_empty() {
        return None;
    }
    let mut it = rest.splitn(2, char::is_whitespace);
    let target = it.next().unwrap_or("");
    let body = it.next().unwrap_or("").trim().to_string();
    if method.is_empty() || target.is_empty() || !target.starts_with('/') {
        return None;
    }
    let headers = vec![];
    Some(build_request(method.to_string(), target, headers, body.into_bytes(), "HTTP/1.1".into()))
}

fn split_script(text: &str) -> VecDeque<String> {
    let mut out = VecDeque::new();
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    for line in text.split('\n') {
        for part in line.split(" ; ") {
            let p = part.trim();
            if !p.is_empty() {
                out.push_back(p.to_string());
            }
        }
    }
    out
}

fn print_scripted(req: &Request, resp: &Response) {
    flush();
    let mut o = String::new();
    o.push_str(&format!("{} {} -> {} {}\n", req.method, req.target, resp.status, resp.content_type));
    if req.method != "HEAD" {
        o.push_str(&String::from_utf8_lossy(&resp.body));
        if !resp.body.is_empty() && !o.ends_with('\n') {
            o.push('\n');
        }
    }
    print!("{o}");
    let _ = std::io::stdout().flush();
}

fn respond(w: &mut Web, status: u16, ct: &str, extra: Vec<(String, String)>, body: Vec<u8>) -> bool {
    if w.current.as_ref().map_or(true, |c| c.answered) {
        return false;
    }
    let mut all = extra;
    let cookies = std::mem::take(&mut w.cookies);
    for (name, value) in cookies {
        if let Some(line) = cookie_line(&name, &value) {
            all.push(("Set-Cookie".into(), line));
        }
    }
    let resp = Response { status, content_type: ct.to_string(), extra: all, body };
    let cur = w.current.as_mut().unwrap();
    cur.answered = true;
    match &cur.reply {
        Reply::Live(tx) => {
            let _ = tx.send(resp);
        }
        Reply::Scripted => print_scripted(&cur.req, &resp),
    }
    w.status = 200;
    true
}

fn auto404(w: &mut Web) {
    if w.current.as_ref().is_some_and(|c| !c.answered) {
        respond(w, 404, "text/plain; charset=utf-8", vec![], b"not found\n".to_vec());
    }
    w.current = None;
    w.status = 200;
    w.cookies.clear();
}

fn cookie_line(name: &str, value: &str) -> Option<String> {
    let n: String = name.chars().filter(|c| !c.is_control() && !matches!(c, ';' | '=' | ',' | ' ' | '\t')).collect();
    if n.is_empty() {
        return None;
    }
    let v: String = value.chars().filter(|c| !c.is_control() && !matches!(c, ';' | ',')).collect();
    Some(format!("{n}={v}; Path=/; HttpOnly; SameSite=Lax"))
}

fn close_state() {
    let old = WEB.lock().unwrap().take();
    if let Some(mut w) = old {
        auto404(&mut w);
        if let Source::Live { stop, .. } = &w.source {
            stop.store(true, Ordering::Relaxed);
        }
        // The program may end right after this: let the last answers go out first.
        drop(w);
        for _ in 0..200 {
            if BUSY.load(Ordering::SeqCst) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

pub extern "C" fn web_open(port: i64) -> i64 {
    open(port, false)
}

pub extern "C" fn web_open_all(port: i64) -> i64 {
    open(port, true)
}

fn open(port: i64, all: bool) -> i64 {
    if !(1..=65535).contains(&port) {
        return 0;
    }
    let again = WEB.lock().unwrap().is_some();
    close_state();
    let id = new_id();
    *LIVE_ID.lock().unwrap() = id.clone();
    if let Some(v) = std::env::var_os("KIN_WEB") {
        let script = split_script(&v.to_string_lossy());
        let mut g = WEB.lock().unwrap();
        *g = Some(Web {
            source: Source::Script(script),
            current: None,
            status: 200,
            cookies: vec![],
            parts: vec![],
        });
        return 1;
    }
    let v4 = if all { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
    let addr = SocketAddr::new(IpAddr::V4(v4), port as u16);
    let mut listener = TcpListener::bind(addr);
    // Our own old server needs a moment to let go of the port.
    for _ in 0..50 {
        if listener.is_ok() || !again {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        listener = TcpListener::bind(addr);
    }
    let Ok(listener) = listener else { return 0 };
    if listener.set_nonblocking(true).is_err() {
        return 0;
    }
    let (tx, rx) = mpsc::channel::<Incoming>();
    let stop = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(Shared { tx: Mutex::new(tx), stop: stop.clone(), id: id.clone(), local: !all });
    let s2 = shared.clone();
    let spawned = std::thread::Builder::new().name("kin-web".into()).spawn(move || accept_loop(listener, s2));
    if spawned.is_err() {
        return 0;
    }
    let mut g = WEB.lock().unwrap();
    *g = Some(Web {
        source: Source::Live { rx, stop },
        current: None,
        status: 200,
        cookies: vec![],
        parts: vec![],
    });
    1
}

pub extern "C" fn web_close() {
    close_state();
}

pub extern "C" fn web_next() -> i64 {
    loop {
        if let Some(r) = next_request() {
            return r;
        }
        // Between the waits the server can be stopped or opened again.
        crate::check_stop();
        std::thread::yield_now();
    }
}
fn next_request() -> Option<i64> {
    let mut g = WEB.lock().unwrap();
    let Some(w) = g.as_mut() else {
        return Some(0);
    };
    auto404(w);
    match &mut w.source {
        Source::Script(q) => {
            let mut line = q.pop_front();
            while let Some(l) = &line {
                if l.trim().is_empty() {
                    line = q.pop_front();
                } else {
                    break;
                }
            }
            let Some(line) = line else {
                return Some(0);
            };
            let Some(req) = parse_script(&line) else {
                return Some(0);
            };
            w.current = Some(Current { req, reply: Reply::Scripted, answered: false });
            Some(1)
        }
        Source::Live { rx, .. } => {
            let inc = match rx.recv() {
                Ok(i) => i,
                Err(_) => return Some(0),
            };
            w.current = Some(Current { req: inc.req, reply: Reply::Live(inc.tx), answered: false });
            Some(1)
        }
    }
}

fn req_string(f: impl FnOnce(&Request) -> String) -> P {
    let s = {
        let g = WEB.lock().unwrap();
        g.as_ref()
            .and_then(|w| w.current.as_ref())
            .map(|c| f(&c.req))
            .unwrap_or_default()
    };
    mk_str(&s)
}

fn lookup(pairs: &[(String, String)], name: &str) -> String {
    pairs.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or_default()
}

pub extern "C" fn web_method() -> P {
    req_string(|r| r.method.clone())
}

pub extern "C" fn web_path() -> P {
    req_string(|r| r.path.clone())
}

pub extern "C" fn web_query(name: P) -> P {
    let name = unsafe { st(name) };
    req_string(|r| lookup(&r.query, name))
}

pub extern "C" fn web_form(name: P) -> P {
    let name = unsafe { st(name) };
    req_string(|r| lookup(&r.form, name))
}

pub extern "C" fn web_body() -> P {
    req_string(|r| String::from_utf8_lossy(&r.body).into_owned())
}

pub extern "C" fn web_header(name: P) -> P {
    let name = unsafe { st(name) }.to_ascii_lowercase();
    req_string(|r| lookup(&r.headers, &name))
}

pub extern "C" fn web_cookie(name: P) -> P {
    let name = unsafe { st(name) };
    req_string(|r| lookup(&r.cookies, name))
}

pub extern "C" fn web_part(name: P) -> P {
    let name = unsafe { st(name) };
    let s = {
        let g = WEB.lock().unwrap();
        g.as_ref()
            .map(|w| lookup(&w.parts, name))
            .unwrap_or_default()
    };
    mk_str(&s)
}

pub extern "C" fn web_match(pattern: P) -> i64 {
    let pattern = unsafe { st(pattern) };
    let mut g = WEB.lock().unwrap();
    let Some(w) = g.as_mut() else {
        return 0;
    };
    let mut found = None;
    if let Some(c) = &w.current {
        found = path_match(pattern, &c.req.path);
    }
    w.parts = found.clone().unwrap_or_default();
    found.is_some() as i64
}

fn path_match(pattern: &str, path: &str) -> Option<Vec<(String, String)>> {
    if !pattern.starts_with('/') || !path.starts_with('/') {
        return None;
    }
    let ps: Vec<&str> = pattern.split('/').collect();
    let xs: Vec<&str> = path.split('/').collect();
    if ps.len() != xs.len() {
        return None;
    }
    let mut parts = Vec::new();
    for (p, x) in ps.iter().zip(xs.iter()) {
        if let Some(name) = p.strip_prefix(':') {
            if name.is_empty() || x.is_empty() {
                return None;
            }
            parts.push((name.to_string(), (*x).to_string()));
        } else if p != x {
            return None;
        }
    }
    Some(parts)
}

fn answer_text(ct: &str, p: P) {
    let text = unsafe { st(p) }.as_bytes().to_vec();
    let mut g = WEB.lock().unwrap();
    if let Some(w) = g.as_mut() {
        let status = w.status;
        respond(w, status, ct, vec![], text);
    }
}

pub extern "C" fn web_html(text: P) {
    answer_text("text/html; charset=utf-8", text);
}

pub extern "C" fn web_text(text: P) {
    answer_text("text/plain; charset=utf-8", text);
}

pub extern "C" fn web_json(text: P) {
    answer_text("application/json; charset=utf-8", text);
}

pub extern "C" fn web_redirect(path: P) {
    let path = clean(unsafe { st(path) });
    let mut g = WEB.lock().unwrap();
    if let Some(w) = g.as_mut() {
        let status = if (300..400).contains(&w.status) { w.status } else { 302 };
        respond(w, status, "text/plain; charset=utf-8", vec![("Location".into(), path)], vec![]);
    }
}

pub extern "C" fn web_status(code: i64) {
    if !(100..=599).contains(&code) {
        return;
    }
    let mut g = WEB.lock().unwrap();
    if let Some(w) = g.as_mut() {
        if w.current.as_ref().is_some_and(|c| !c.answered) {
            w.status = code as u16;
        }
    }
}

pub extern "C" fn web_set_cookie(name: P, value: P) {
    let name = unsafe { st(name) }.to_string();
    let value = unsafe { st(value) }.to_string();
    let mut g = WEB.lock().unwrap();
    if let Some(w) = g.as_mut() {
        if w.current.as_ref().is_some_and(|c| !c.answered) {
            w.cookies.push((name, value));
        }
    }
}

pub fn safe_path(p: &str) -> Option<PathBuf> {
    if p.is_empty() || p.len() > 4096 || p.contains('\0') || p.contains(':') {
        return None;
    }
    let norm = p.replace('\\', "/");
    if norm.starts_with('/') {
        return None;
    }
    let mut rel = PathBuf::new();
    for part in norm.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        // Also hidden files such as `.env` and `.git`.
        if part.starts_with('.') {
            return None;
        }
        rel.push(part);
    }
    if rel.as_os_str().is_empty() {
        return None;
    }
    let base = std::env::current_dir().ok()?;
    let full = base.join(rel);
    let canon = full.canonicalize().ok()?;
    let cbase = base.canonicalize().ok()?;
    // Windows also knows `.git` as `GIT~1`, so the real names are looked at once more.
    let inside = canon.strip_prefix(&cbase).ok()?;
    if inside.iter().any(|p| p.to_string_lossy().starts_with('.')) {
        return None;
    }
    Some(canon)
}

pub fn mime(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

pub extern "C" fn web_file(path: P) -> i64 {
    let raw = unsafe { st(path) };
    let Some(full) = safe_path(raw) else {
        return 0;
    };
    let Ok(meta) = std::fs::metadata(&full) else {
        return 0;
    };
    if !meta.is_file() || meta.len() > MAX_FILE {
        return 0;
    }
    let Ok(bytes) = std::fs::read(&full) else {
        return 0;
    };
    let ct = mime(raw);
    let mut g = WEB.lock().unwrap();
    let Some(w) = g.as_mut() else {
        return 0;
    };
    let status = w.status;
    respond(w, status, ct, vec![], bytes) as i64
}

pub extern "C" fn web_escape(text: P) -> P {
    let text = unsafe { st(text) };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    mk_str(&out)
}

pub extern "C" fn web_url(text: P) -> P {
    let text = unsafe { st(text) };
    mk_str(&url_encode(text))
}

const PAGE_STYLE: &str = "\
:root{color-scheme:light dark;--bg:#f6f7f9;--fg:#1b1d21;--muted:#5f6672;--card:#fff;--line:#dfe3e8;--accent:#2563eb;--code:#f0f2f5}\
@media(prefers-color-scheme:dark){:root{--bg:#14171c;--fg:#e6e9ee;--muted:#9aa3b0;--card:#1c2027;--line:#2d3440;--accent:#7aa7ff;--code:#222833}}\
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.6 system-ui,-apple-system,Segoe UI,Roboto,sans-serif}\
main{max-width:46rem;margin:0 auto;padding:1.5rem 1.2rem 3rem}h1,h2,h3{line-height:1.25;margin:1.4em 0 .5em}h1{font-size:1.9rem;margin-top:.6em}a{color:var(--accent)}\
p{margin:.7em 0}.muted{color:var(--muted)}hr{border:0;border-top:1px solid var(--line);margin:1.5rem 0}\
.card{background:var(--card);border:1px solid var(--line);border-radius:.75rem;padding:1.1rem 1.2rem;margin:1rem 0}\
form{margin:1rem 0}label{display:block;font-weight:600;margin:.6rem 0 .25rem}\
input,textarea,select{width:100%;font:inherit;color:inherit;background:var(--card);border:1px solid var(--line);border-radius:.5rem;padding:.55rem .7rem;margin:.15rem 0}\
input:focus,textarea:focus,select:focus{outline:2px solid var(--accent);outline-offset:1px;border-color:transparent}textarea{min-height:6rem;resize:vertical}\
button,.button{display:inline-block;font:inherit;font-weight:600;color:#fff;background:var(--accent);border:0;border-radius:.5rem;padding:.55rem 1rem;margin:.4rem .4rem .4rem 0;cursor:pointer;text-decoration:none}\
button:hover,.button:hover{filter:brightness(1.08)}button:active{transform:translateY(1px)}\
table{width:100%;border-collapse:collapse;margin:1rem 0;background:var(--card);border:1px solid var(--line);border-radius:.6rem;overflow:hidden}\
th,td{padding:.55rem .75rem;text-align:left;border-top:1px solid var(--line)}th{border-top:0;background:var(--code);font-size:.9rem}tr:hover td{background:var(--code)}\
code,pre{font-family:ui-monospace,SFMono-Regular,Consolas,monospace;font-size:.92em}code{background:var(--code);padding:.1rem .3rem;border-radius:.3rem}\
pre{background:var(--card);border:1px solid var(--line);border-radius:.6rem;padding:1rem;overflow:auto}pre code{background:none;padding:0}\
blockquote{margin:1rem 0;padding:.2rem 1rem;border-left:3px solid var(--accent);color:var(--muted)}\
img{max-width:100%;height:auto;border-radius:.5rem}ul,ol{padding-left:1.4rem}";

pub extern "C" fn web_page(title: P, body: P) -> P {
    let title = unsafe { st(title) };
    let body = unsafe { st(body) };
    let mut t = String::new();
    for c in title.chars() {
        match c {
            '&' => t.push_str("&amp;"),
            '<' => t.push_str("&lt;"),
            '>' => t.push_str("&gt;"),
            '"' => t.push_str("&quot;"),
            '\'' => t.push_str("&#39;"),
            _ => t.push(c),
        }
    }
    let s = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{t}</title>\n<style>{PAGE_STYLE}</style>\n</head>\n<body>\n<main>\n{body}\n</main>\n</body>\n</html>\n"
    );
    mk_str(&s)
}

pub extern "C" fn web_live() -> P {
    let id = LIVE_ID.lock().unwrap().clone();
    let s = format!(
        "<script>(function(){{var v=\"{id}\";function check(){{fetch(\"{LIVE_PATH}\",{{cache:\"no-store\"}}).then(function(r){{return r.text()}}).then(function(t){{if(t&&t!==v)location.reload()}}).catch(function(){{}})}}setInterval(check,1000)}})();</script>"
    );
    mk_str(&s)
}

// ---- the HTTP server ----

fn fill(stream: &mut TcpStream, buf: &mut Vec<u8>, end: Option<Instant>) -> std::io::Result<usize> {
    let mut tmp = [0u8; 8192];
    let left = end.map_or(READ_TIMEOUT, |e| e.saturating_duration_since(Instant::now()).min(READ_TIMEOUT));
    if left.is_zero() {
        return Err(std::io::ErrorKind::TimedOut.into());
    }
    let _ = stream.set_read_timeout(Some(left));
    loop {
        match stream.read(&mut tmp) {
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                return Ok(n);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
}

fn find_head(buf: &[u8]) -> Option<usize> {
    find_sub(buf, b"\r\n\r\n").map(|i| i + 4)
}

fn parse_request(stream: &mut TcpStream, buf: &mut Vec<u8>, most: usize) -> Result<(Request, bool), ReadErr> {
    while buf.starts_with(b"\r\n") {
        buf.drain(..2);
    }
    // A client that sends one letter now and then may not hold its place for long.
    let mut end = None;
    if !buf.is_empty() {
        end = Some(Instant::now() + HEAD_TIME);
    }
    let mut head_end = find_head(buf);
    while head_end.is_none() {
        if buf.len() > MAX_HEADER {
            return Err(ReadErr::Bad(431, "header too large"));
        }
        match fill(stream, buf, end) {
            Ok(0) => {
                if buf.is_empty() {
                    return Err(ReadErr::Closed);
                }
                return Err(ReadErr::Bad(400, "bad request"));
            }
            Ok(_) => {
                end.get_or_insert_with(|| Instant::now() + HEAD_TIME);
                head_end = find_head(buf);
            }
            Err(_) => return Err(ReadErr::Closed),
        }
    }
    let head_end = head_end.unwrap();
    if head_end > MAX_HEADER {
        return Err(ReadErr::Bad(431, "header too large"));
    }
    let head = String::from_utf8_lossy(&buf[..head_end - 4]).into_owned();
    let mut lines = head.split("\r\n");
    let line = lines.next().unwrap_or("");
    let Some((method, rest)) = line.split_once(' ') else {
        return Err(ReadErr::Bad(400, "bad request line"));
    };
    let Some((target, version)) = rest.split_once(' ') else {
        return Err(ReadErr::Bad(400, "bad request line"));
    };
    if method.is_empty() || method.len() > 16 || !method.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(ReadErr::Bad(400, "bad method"));
    }
    if target.is_empty() || target.len() > 8192 || !target.starts_with('/') || target.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return Err(ReadErr::Bad(400, "bad target"));
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(ReadErr::Bad(400, "bad version"));
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    for h in lines {
        if h.is_empty() {
            continue;
        }
        let Some((name, value)) = h.split_once(':') else {
            return Err(ReadErr::Bad(400, "bad header"));
        };
        // A space before `:` or a line that goes on is read in another way by some servers.
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return Err(ReadErr::Bad(400, "bad header"));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
        if headers.len() > 100 {
            return Err(ReadErr::Bad(431, "too many headers"));
        }
    }
    let mut length: Option<usize> = None;
    for (k, v) in &headers {
        if k == "content-length" {
            let Some(n) = v.parse::<usize>().ok().filter(|_| v.bytes().all(|b| b.is_ascii_digit())) else {
                return Err(ReadErr::Bad(400, "bad content-length"));
            };
            if n > most {
                return Err(ReadErr::Bad(413, "body too large"));
            }
            if let Some(old) = length
                && old != n
            {
                return Err(ReadErr::Bad(400, "bad content-length"));
            }
            length = Some(n);
        }
    }
    let mut coding = headers.iter().filter(|(k, _)| k == "transfer-encoding").map(|(_, v)| v.to_ascii_lowercase());
    let chunked = match (coding.next(), coding.next()) {
        (None, _) => false,
        (Some(v), None) if v == "chunked" && length.is_none() && version == "HTTP/1.1" => true,
        // Two servers in a row could disagree about where such a request ends.
        (Some(_), _) => return Err(ReadErr::Bad(400, "bad transfer-encoding")),
    };
    let want_continue = headers
        .iter()
        .any(|(k, v)| k == "expect" && v.to_ascii_lowercase().contains("100-continue"));
    if want_continue && version == "HTTP/1.1" {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }
    end = Some(Instant::now() + BODY_TIME);
    let mut body: Vec<u8> = Vec::new();
    let consumed;
    if chunked {
        let mut pos = head_end;
        loop {
            let nl = loop {
                if let Some(i) = find_sub(&buf[pos..], b"\r\n") {
                    break pos + i;
                }
                if buf.len().saturating_sub(pos) > 64 {
                    return Err(ReadErr::Bad(400, "bad chunk"));
                }
                match fill(stream, buf, end) {
                    Ok(0) => return Err(ReadErr::Bad(400, "bad chunk")),
                    Ok(_) => {}
                    Err(_) => return Err(ReadErr::Closed),
                }
            };
            let text = String::from_utf8_lossy(&buf[pos..nl]).into_owned();
            let size_txt = text.split(';').next().unwrap_or("").trim().to_string();
            let Some(size) = usize::from_str_radix(&size_txt, 16).ok().filter(|_| size_txt.bytes().all(|b| b.is_ascii_hexdigit())) else {
                return Err(ReadErr::Bad(400, "bad chunk"));
            };
            pos = nl + 2;
            if size > most || body.len() + size > most {
                return Err(ReadErr::Bad(413, "body too large"));
            }
            if size == 0 {
                loop {
                    let nl2 = loop {
                        if let Some(i) = find_sub(&buf[pos..], b"\r\n") {
                            break pos + i;
                        }
                        if buf.len().saturating_sub(pos) > MAX_HEADER {
                            return Err(ReadErr::Bad(400, "bad chunk"));
                        }
                        match fill(stream, buf, end) {
                            Ok(0) => return Err(ReadErr::Bad(400, "bad chunk")),
                            Ok(_) => {}
                            Err(_) => return Err(ReadErr::Closed),
                        }
                    };
                    let empty = nl2 == pos;
                    pos = nl2 + 2;
                    if empty {
                        break;
                    }
                }
                break;
            }
            let need = pos + size + 2;
            while buf.len() < need {
                match fill(stream, buf, end) {
                    Ok(0) => return Err(ReadErr::Bad(400, "bad chunk")),
                    Ok(_) => {}
                    Err(_) => return Err(ReadErr::Closed),
                }
            }
            if &buf[pos + size..pos + size + 2] != b"\r\n" {
                return Err(ReadErr::Bad(400, "bad chunk"));
            }
            body.extend_from_slice(&buf[pos..pos + size]);
            pos = need;
        }
        consumed = pos;
    } else {
        let n = length.unwrap_or(0);
        while buf.len() < head_end + n {
            match fill(stream, buf, end) {
                Ok(0) => return Err(ReadErr::Bad(400, "incomplete body")),
                Ok(_) => {}
                Err(_) => return Err(ReadErr::Closed),
            }
            if buf.len() > head_end + n {
                break;
            }
        }
        body.extend_from_slice(&buf[head_end..head_end + n]);
        consumed = head_end + n;
    }
    buf.drain(..consumed);
    let req = build_request(method.to_string(), target, headers, body, version.to_string());
    let keep = req.keep;
    Ok((req, keep))
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "",
    }
}

fn wire(resp: &Response, head_only: bool, keep: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let r = reason(resp.status);
    if r.is_empty() {
        let _ = write!(out, "HTTP/1.1 {}\r\n", resp.status);
    } else {
        let _ = write!(out, "HTTP/1.1 {} {}\r\n", resp.status, r);
    }
    if !resp.content_type.is_empty() {
        let _ = write!(out, "Content-Type: {}\r\n", clean(&resp.content_type));
    }
    // A browser may not guess another kind of file than the one that is written here.
    out.extend_from_slice(b"X-Content-Type-Options: nosniff\r\n");
    let _ = write!(out, "Content-Length: {}\r\n", resp.body.len());
    let _ = write!(out, "Connection: {}\r\n", if keep { "keep-alive" } else { "close" });
    for (k, v) in &resp.extra {
        let _ = write!(out, "{}: {}\r\n", clean(k), clean(v));
    }
    out.extend_from_slice(b"\r\n");
    if !head_only {
        out.extend_from_slice(&resp.body);
    }
    out
}

/// Cannot be guessed: the numbers come from the random source of the system.
pub fn secret() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        unsafe extern "system" {
            fn BCryptGenRandom(from: usize, out: *mut u8, n: u32, flags: u32) -> i32;
        }
        let mut b = [0u8; 16];
        // 2: the generator that Windows prefers.
        if unsafe { BCryptGenRandom(0, b.as_mut_ptr(), 16, 2) } == 0 {
            return b.iter().map(|b| format!("{b:02x}")).collect();
        }
    }
    (0..2).map(|_| format!("{:016x}", RandomState::new().build_hasher().finish())).collect()
}

pub fn base64(b: &[u8]) -> String {
    const L: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            o.push(if i <= c.len() { L[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    o
}

/// Names of this computer, addresses, and the names in KIN_HOST (a server behind another one).
fn own_name(host: &str) -> bool {
    let name = if host.starts_with('[') { host.split(']').next().unwrap_or("").trim_start_matches('[') } else { host.split(':').next().unwrap_or("") }.to_ascii_lowercase();
    name.is_empty()
        || name == "localhost"
        || name.ends_with(".localhost")
        || name.parse::<IpAddr>().is_ok()
        || std::env::var("KIN_HOST").is_ok_and(|v| v.split([',', ' ']).any(|h| h.eq_ignore_ascii_case(&name)))
}

/// Answers requests on one connection until it ends; `None` ends it.
/// `local`: the server listens only on this computer, and answers only to names of this computer.
/// Otherwise a strange website could give its own name the address 127.0.0.1 and read the pages.
pub fn talk(stream: &mut TcpStream, stop: &AtomicBool, local: bool, most: usize, mut answer: impl FnMut(&Request) -> Option<Response>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    let _ = stream.set_nodelay(true);
    static TALKS: AtomicUsize = AtomicUsize::new(0);
    struct Talk;
    impl Drop for Talk {
        fn drop(&mut self) {
            TALKS.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let many = TALKS.fetch_add(1, Ordering::SeqCst) >= MAX_TALKS;
    let _talk = Talk;
    let plain = |status: u16, msg: &str| Response { status, content_type: "text/plain; charset=utf-8".into(), extra: vec![], body: format!("{msg}\n").into_bytes() };
    if many {
        let _ = stream.write_all(&wire(&plain(503, "too many connections"), false, false));
        return;
    }
    let mut buf: Vec<u8> = Vec::new();
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let (req, keep) = match parse_request(stream, &mut buf, most) {
            Ok(v) => v,
            Err(ReadErr::Closed) => break,
            Err(ReadErr::Bad(code, msg)) => {
                let _ = stream.write_all(&wire(&plain(code, msg), false, false));
                let _ = stream.flush();
                break;
            }
        };
        if local && !own_name(header_value(&req.headers, "host").unwrap_or("")) {
            let _ = stream.write_all(&wire(&plain(403, "this server answers only to localhost; for another name set KIN_HOST=example.com"), false, false));
            break;
        }
        let Some(resp) = answer(&req) else { break };
        if stream.write_all(&wire(&resp, req.method == "HEAD", keep)).is_err() {
            break;
        }
        let _ = stream.flush();
        if !keep {
            break;
        }
    }
}

fn handle_conn(mut stream: TcpStream, shared: Arc<Shared>) {
    talk(&mut stream, &shared.stop, shared.local, MAX_BODY, |req| {
        if req.path == LIVE_PATH && (req.method == "GET" || req.method == "HEAD") {
            return Some(Response { status: 200, content_type: "text/plain; charset=utf-8".into(), extra: vec![], body: shared.id.clone().into_bytes() });
        }
        let (tx, rx) = mpsc::channel::<Response>();
        BUSY.fetch_add(1, Ordering::SeqCst);
        let _busy = Busy;
        shared.tx.lock().unwrap().send(Incoming { req: req.clone(), tx }).ok()?;
        rx.recv_timeout(REPLY_TIMEOUT).ok()
    });
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>) {
    loop {
        if shared.stop.load(Ordering::Relaxed) {
            break;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let s = shared.clone();
                let _ = std::thread::Builder::new().name("kin-web-conn".into()).spawn(move || handle_conn(stream, s));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                if shared.stop.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

// ---- the small HTTP client ----

#[cfg(not(windows))]
fn dechunk(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        let nl = find_sub(&b[i..], b"\r\n")? + i;
        let line = std::str::from_utf8(&b[i..nl]).ok()?;
        let size_txt = line.split(';').next()?.trim();
        let size = usize::from_str_radix(size_txt, 16).ok()?;
        i = nl + 2;
        if size == 0 {
            break;
        }
        if size > MAX_GET || out.len() + size > MAX_GET || i + size > b.len() {
            return None;
        }
        out.extend_from_slice(&b[i..i + size]);
        i += size;
        if !b[i..].starts_with(b"\r\n") {
            return None;
        }
        i += 2;
    }
    Some(out)
}

#[cfg(not(windows))]
pub fn fetch(url: &str) -> Option<String> {
    if url.len() > 4096 || !url.to_ascii_lowercase().starts_with("http://") {
        return None;
    }
    if url.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return None;
    }
    let rest = &url[7..];
    if rest.is_empty() {
        return None;
    }
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if hostport.is_empty() {
        return None;
    }
    let (host, port): (String, u16) = if let Some(r) = hostport.strip_prefix('[') {
        let (h, after) = r.split_once(']')?;
        let p = match after {
            "" => 80,
            _ => after.strip_prefix(':')?.parse::<u16>().ok()?,
        };
        (h.to_string(), p)
    } else if hostport.matches(':').count() == 1 {
        let (h, p) = hostport.split_once(':')?;
        if h.is_empty() {
            return None;
        }
        (h.to_string(), p.parse::<u16>().ok()?)
    } else if hostport.contains(':') {
        return None;
    } else {
        (hostport.to_string(), 80)
    };
    if port == 0 || host.is_empty() {
        return None;
    }
    let host_header = if port == 80 { host.clone() } else { format!("{host}:{port}") };
    let addr = format!("{}:{port}", if host.contains(':') { format!("[{host}]") } else { host.clone() });
    let addrs: Vec<SocketAddr> = addr.to_socket_addrs().ok()?.collect();
    let mut stream = None;
    for a in addrs {
        if let Ok(s) = TcpStream::connect_timeout(&a, Duration::from_secs(5)) {
            stream = Some(s);
            break;
        }
    }
    let mut stream = stream?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: kin\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;
    let _ = stream.flush();
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() > MAX_GET + MAX_HEADER {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    let head_end = find_head(&buf)?;
    let head = String::from_utf8_lossy(&buf[..head_end - 4]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next()?;
    if !status.starts_with("HTTP/") {
        return None;
    }
    let mut length: Option<usize> = None;
    let mut chunked = false;
    for h in lines {
        if let Some((k, v)) = h.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim();
            if k == "content-length" {
                length = v.parse::<usize>().ok();
            } else if k == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }
    let raw = &buf[head_end..];
    let body = if chunked {
        dechunk(raw).unwrap_or_default()
    } else if let Some(n) = length {
        raw[..n.min(raw.len())].to_vec()
    } else {
        raw.to_vec()
    };
    let body = &body[..body.len().min(MAX_GET)];
    Some(String::from_utf8_lossy(body).into_owned())
}
