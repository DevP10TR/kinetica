//! Databases (the SQLite that is a part of Windows), checksums, codes, and plain network connections.

use crate::data::{why, why_io};
use crate::{P, items, mk_list, mk_str, some, st};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::{Read, Write};
use std::sync::Mutex;

type H = *mut c_void;
#[cfg(windows)]
unsafe extern "system" {
    fn LoadLibraryW(n: *const u16) -> H;
    fn GetProcAddress(m: H, n: *const u8) -> H;
}
/// The address of a function of a Windows library.
#[cfg(windows)]
fn find(lib: &str, name: &CStr) -> Option<H> {
    let n: Vec<u16> = lib.encode_utf16().chain([0]).collect();
    let p = unsafe { GetProcAddress(LoadLibraryW(n.as_ptr()), name.as_ptr() as _) };
    (!p.is_null()).then_some(p)
}
#[cfg(not(windows))]
fn find(_: &str, _: &CStr) -> Option<H> {
    None
}

macro_rules! lib { ($lib:literal: $($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => { $(
    #[allow(non_snake_case)]
    unsafe fn $n() -> unsafe extern "system" fn($($t),*) $(-> $r)? {
        static AT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let p = *AT.get_or_init(|| find($lib, unsafe { CStr::from_bytes_with_nul_unchecked(concat!(stringify!($n), "\0").as_bytes()) }).expect(concat!($lib, " has no ", stringify!($n))) as usize);
        unsafe { std::mem::transmute(p) }
    }
)* } }
lib! { "winsqlite3.dll":
    sqlite3_open(*const c_char, *mut H) -> c_int;
    sqlite3_close_v2(H) -> c_int;
    sqlite3_errmsg(H) -> *const c_char;
    sqlite3_prepare_v2(H, *const c_char, c_int, *mut H, *mut *const c_char) -> c_int;
    sqlite3_bind_text(H, c_int, *const u8, c_int, isize) -> c_int;
    sqlite3_bind_parameter_count(H) -> c_int;
    sqlite3_step(H) -> c_int;
    sqlite3_finalize(H) -> c_int;
    sqlite3_column_count(H) -> c_int;
    sqlite3_column_name(H, c_int) -> *const c_char;
    sqlite3_column_decltype(H, c_int) -> *const c_char;
    sqlite3_column_type(H, c_int) -> c_int;
    sqlite3_column_text(H, c_int) -> *const u8;
    sqlite3_column_bytes(H, c_int) -> c_int;
    sqlite3_column_double(H, c_int) -> f64;
    sqlite3_last_insert_rowid(H) -> i64;
    sqlite3_total_changes(H) -> c_int;
    sqlite3_busy_timeout(H, c_int) -> c_int;
}

/// Open databases; the number of one is its place.
static BASES: Mutex<Vec<usize>> = Mutex::new(vec![]);
fn base(id: i64) -> Option<H> {
    let h = BASES.lock().unwrap().get(usize::try_from(id).ok()?).copied().filter(|h| *h != 0);
    if h.is_none() {
        why("this database is not open");
    }
    h.map(|h| h as H)
}
fn text<'a>(p: *const c_char) -> &'a str {
    if p.is_null() { "" } else { unsafe { CStr::from_ptr(p) }.to_str().unwrap_or("") }
}
fn blame(h: H) {
    let t = text(unsafe { sqlite3_errmsg()(h) });
    why(t);
}

pub extern "C" fn db_open(path: P) -> P {
    let no = std::ptr::null_mut();
    if !crate::may_change(path) {
        return no;
    }
    let path = unsafe { st(path) };
    if find("winsqlite3.dll", c"sqlite3_open").is_none() {
        why("this Windows has no winsqlite3.dll");
        return no;
    }
    let Ok(c) = CString::new(path) else { return no };
    let mut h = no as H;
    unsafe {
        if sqlite3_open()(c.as_ptr(), &mut h) != 0 {
            blame(h);
            sqlite3_close_v2()(h);
            return no;
        }
        // Another program that writes is waited for, not an error at once.
        sqlite3_busy_timeout()(h, 5000);
    }
    let mut g = BASES.lock().unwrap();
    g.push(h as usize);
    some(g.len() as i64 - 1)
}
pub extern "C" fn db_close(id: i64) {
    if let Some(h) = base(id) {
        BASES.lock().unwrap()[id as usize] = 0;
        unsafe { sqlite3_close_v2()(h) };
    }
}

/// Runs all statements of `sql`; the values go into the `?` in order. `row` sees every row.
fn run(id: i64, sql: P, values: P, row: &mut dyn FnMut(H)) -> bool {
    let Some(h) = base(id) else { return false };
    let Ok(sql) = CString::new(unsafe { st(sql) }) else { return false };
    let values: Vec<&str> = unsafe { items(values) }.iter().map(|v| unsafe { st(*v as P) }).collect();
    let (mut at, mut used) = (sql.as_ptr(), 0);
    unsafe {
        while *at != 0 {
            let mut s = std::ptr::null_mut();
            if sqlite3_prepare_v2()(h, at, -1, &mut s, &mut at) != 0 {
                blame(h);
                return false;
            }
            // A comment or a space.
            if s.is_null() {
                continue;
            }
            let n = sqlite3_bind_parameter_count()(s) as usize;
            let last = CStr::from_ptr(at).to_bytes().iter().all(|b| b.is_ascii_whitespace() || *b == b';');
            if values.len() < used + n || last && values.len() > used + n {
                let few = values.len() < used + n;
                why(if few { format!("the command has more `?` than the {} values", values.len()) } else { format!("{} values for {} `?`", values.len(), used + n) });
                sqlite3_finalize()(s);
                return false;
            }
            for (i, v) in values[used..used + n].iter().enumerate() {
                // -1: SQLite makes a copy.
                sqlite3_bind_text()(s, i as c_int + 1, v.as_ptr(), v.len() as c_int, -1);
            }
            used += n;
            let end = loop {
                match sqlite3_step()(s) {
                    100 => row(s),
                    r => break r,
                }
            };
            if end != 101 {
                blame(h);
            }
            sqlite3_finalize()(s);
            if end != 101 {
                return false;
            }
        }
    }
    if used < values.len() {
        why(format!("{} values for {used} `?`", values.len()));
        return false;
    }
    true
}
fn cell(s: H, i: c_int) -> String {
    unsafe {
        let p = sqlite3_column_text()(s, i);
        if p.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(std::slice::from_raw_parts(p, sqlite3_column_bytes()(s, i) as usize)).into_owned()
    }
}
pub extern "C" fn db_run(id: i64, sql: P, values: P) -> i64 {
    run(id, sql, values, &mut |_| {}) as i64
}
pub extern "C" fn db_rows(id: i64, sql: P, values: P) -> P {
    let mut v = vec![];
    let ok = run(id, sql, values, &mut |s| {
        let n = unsafe { sqlite3_column_count()(s) };
        v.push((0..n).map(|i| cell(s, i)).collect::<Vec<_>>());
    });
    if !ok {
        return std::ptr::null_mut();
    }
    let rows: Vec<i64> = v.iter().map(|r| mk_list(&r.iter().map(|c| mk_str(c) as i64).collect::<Vec<_>>()) as i64).collect();
    mk_list(&rows)
}
pub extern "C" fn db_value(id: i64, sql: P, values: P) -> P {
    let mut v = None;
    run(id, sql, values, &mut |s| {
        v.get_or_insert_with(|| cell(s, 0));
    });
    v.map_or(std::ptr::null_mut(), |v| mk_str(&v))
}
/// Rows as JSON, for `json.read` into things. A column of the type `flag` or `boolean` gives true and false.
pub extern "C" fn db_json(id: i64, sql: P, values: P) -> P {
    let mut o = String::from("[");
    let ok = run(id, sql, values, &mut |s| unsafe {
        o += if o.len() > 1 { ",{" } else { "{" };
        for i in 0..sqlite3_column_count()(s) {
            if i > 0 {
                o.push(',');
            }
            quote(text(sqlite3_column_name()(s, i)), &mut o);
            o.push(':');
            let of = text(sqlite3_column_decltype()(s, i)).to_lowercase();
            match sqlite3_column_type()(s, i) {
                1 if of.contains("flag") || of.contains("bool") => o += if cell(s, i) == "0" { "false" } else { "true" },
                1 => o += &cell(s, i),
                2 => o += &format!("{:?}", sqlite3_column_double()(s, i)),
                5 => o += "null",
                _ => quote(&cell(s, i), &mut o),
            }
        }
        o.push('}');
    });
    if ok { mk_str(&(o + "]")) } else { mk_str("") }
}
fn quote(s: &str, o: &mut String) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => *o += "\\\"",
            '\\' => *o += "\\\\",
            c if (c as u32) < 32 => *o += &format!("\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o.push('"');
}
pub extern "C" fn db_columns(id: i64, sql: P) -> P {
    let mut v = vec![];
    if let (Some(h), Ok(sql)) = (base(id), CString::new(unsafe { st(sql) })) {
        let (mut s, mut rest) = (std::ptr::null_mut(), std::ptr::null());
        unsafe {
            if sqlite3_prepare_v2()(h, sql.as_ptr(), -1, &mut s, &mut rest) != 0 {
                blame(h);
            } else if !s.is_null() {
                v = (0..sqlite3_column_count()(s)).map(|i| mk_str(text(sqlite3_column_name()(s, i))) as i64).collect();
                sqlite3_finalize()(s);
            }
        }
    }
    mk_list(&v)
}
pub extern "C" fn db_last_id(id: i64) -> i64 {
    base(id).map_or(0, |h| unsafe { sqlite3_last_insert_rowid()(h) })
}
pub extern "C" fn db_changes(id: i64) -> i64 {
    base(id).map_or(0, |h| unsafe { sqlite3_total_changes()(h) } as i64)
}

// ---- checksums, from the part of Windows that is made for it ----

lib! { "bcrypt.dll":
    BCryptHash(usize, *const u8, u32, *const u8, u32, *mut u8, u32) -> i32;
    BCryptGenRandom(usize, *mut u8, u32, u32) -> i32;
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
/// `sha256`, `sha1`, `sha512` or `md5`; with a key also `hmac`.
fn sum(kind: &str, key: &[u8], data: &[u8]) -> Option<String> {
    let (id, n) = match kind {
        "md5" => (0x21, 16),
        "sha1" => (0x31, 20),
        "sha256" => (0x41, 32),
        "sha512" => (0x61, 64),
        "hmac" => (0xB1, 32),
        "crc32" => {
            let mut c = !0u32;
            for b in data {
                c ^= *b as u32;
                for _ in 0..8 {
                    c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
                }
            }
            return Some(hex(&(!c).to_be_bytes()));
        }
        _ => return None,
    };
    let mut out = [0u8; 64];
    // Windows refuses a key, even an empty one, where none belongs.
    let k = if id == 0xB1 { key.as_ptr() } else { std::ptr::null() };
    let r = unsafe { BCryptHash()(id, k, key.len() as u32, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), n) };
    (r == 0).then(|| hex(&out[..n as usize]))
}
const KINDS: &str = "the kinds are sha256, sha512, sha1, md5 and crc32";
pub extern "C" fn hash_text(s: P, kind: P, pos: i64) -> P {
    match sum(unsafe { st(kind) }, &[], unsafe { st(s) }.as_bytes()) {
        Some(h) => mk_str(&h),
        None => crate::fail("R09", pos, KINDS),
    }
}
pub extern "C" fn hash_file(path: P, kind: P, pos: i64) -> P {
    let path = unsafe { st(path) };
    match std::fs::read(path) {
        Ok(b) => match sum(unsafe { st(kind) }, &[], &b) {
            Some(h) => mk_str(&h),
            None => crate::fail("R09", pos, KINDS),
        },
        Err(e) => {
            why_io(path, &e);
            std::ptr::null_mut()
        }
    }
}
pub extern "C" fn hash_sign(s: P, key: P) -> P {
    mk_str(&sum("hmac", unsafe { st(key) }.as_bytes(), unsafe { st(s) }.as_bytes()).unwrap_or_default())
}
pub extern "C" fn hash_secret(n: i64) -> P {
    let mut b = vec![0u8; n.clamp(1, 1 << 16) as usize];
    // 2: the generator that Windows itself prefers.
    let r = unsafe { BCryptGenRandom()(0, b.as_mut_ptr(), b.len() as u32, 2) };
    assert!(r == 0, "Windows gives no random numbers");
    mk_str(&hex(&b))
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn bytes_of(l: P) -> Vec<u8> {
    unsafe { items(l) }.iter().map(|x| *x as u8).collect()
}
pub extern "C" fn to_base64(l: P) -> P {
    let mut o = String::new();
    for c in bytes_of(l).chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            o.push(if i <= c.len() { LETTERS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    mk_str(&o)
}
pub extern "C" fn from_base64(s: P) -> P {
    let (mut o, mut n, mut bits) = (vec![], 0u32, 0);
    for b in unsafe { st(s) }.trim().trim_end_matches('=').bytes().filter(|b| !b.is_ascii_whitespace()) {
        let b = match b {
            b'-' => b'+',
            b'_' => b'/',
            b => b,
        };
        let Some(v) = LETTERS.iter().position(|l| *l == b) else {
            why(format!("`{}` is not a letter of base64", b as char));
            return std::ptr::null_mut();
        };
        n = n << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            o.push((n >> bits) as u8 as i64);
            n &= (1 << bits) - 1;
        }
    }
    mk_list(&o)
}
pub extern "C" fn from_url(s: P) -> P {
    let s = unsafe { st(s) }.replace('+', " ");
    let (b, mut o, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let two = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], two) {
            (b'%', Some(v)) => {
                o.push(v);
                i += 2;
            }
            (c, _) => o.push(c),
        }
        i += 1;
    }
    mk_str(&String::from_utf8_lossy(&o))
}

// ---- network ----

enum Link {
    Talk(std::net::TcpStream),
    Wait(std::net::TcpListener),
    Gone,
}
static LINKS: Mutex<Vec<Link>> = Mutex::new(vec![]);
fn keep(l: Link) -> P {
    let mut g = LINKS.lock().unwrap();
    g.push(l);
    some(g.len() as i64 - 1)
}
/// A second handle, so that nobody waits with the list locked.
fn talk(id: i64) -> Option<std::net::TcpStream> {
    let r = match LINKS.lock().unwrap().get(usize::try_from(id).ok()?) {
        Some(Link::Talk(s)) => s.try_clone().ok(),
        _ => None,
    };
    if r.is_none() {
        why("this connection is closed");
    }
    r
}
pub extern "C" fn net_open(host: P, port: i64) -> P {
    let host = unsafe { st(host) };
    let r = (|| {
        use std::net::ToSocketAddrs;
        let mut last = std::io::Error::other("this address is not known");
        for a in (host, port as u16).to_socket_addrs()? {
            match std::net::TcpStream::connect_timeout(&a, std::time::Duration::from_secs(10)) {
                Ok(s) => return Ok(s),
                Err(e) => last = e,
            }
        }
        Err(last)
    })();
    match r {
        Ok(s) => keep(Link::Talk(s)),
        Err(e) => {
            why_io(&format!("{host}:{port}"), &e);
            std::ptr::null_mut()
        }
    }
}
/// Only this computer can connect.
pub extern "C" fn net_listen(port: i64) -> P {
    match std::net::TcpListener::bind(("127.0.0.1", port as u16)) {
        Ok(l) => keep(Link::Wait(l)),
        Err(e) => {
            why_io(&format!("port {port}"), &e);
            std::ptr::null_mut()
        }
    }
}
pub extern "C" fn net_accept(id: i64) -> P {
    let l = match LINKS.lock().unwrap().get(id as usize) {
        Some(Link::Wait(l)) => l.try_clone().ok(),
        _ => None,
    };
    match l.and_then(|l| l.accept().ok()) {
        Some((s, _)) => keep(Link::Talk(s)),
        None => std::ptr::null_mut(),
    }
}
pub extern "C" fn net_send(id: i64, s: P) -> i64 {
    let Some(mut c) = talk(id) else { return 0 };
    match c.write_all(unsafe { st(s) }.as_bytes()) {
        Ok(()) => 1,
        Err(e) => {
            why_io("the connection", &e);
            0
        }
    }
}
/// One line, or `none` when the other side has closed.
pub extern "C" fn net_line(id: i64) -> P {
    let Some(mut c) = talk(id) else { return std::ptr::null_mut() };
    let (mut v, mut b) = (vec![], [0u8; 1]);
    loop {
        match c.read(&mut b) {
            Ok(1) if b[0] == b'\n' => break,
            Ok(1) => v.push(b[0]),
            _ if v.is_empty() => return std::ptr::null_mut(),
            _ => break,
        }
    }
    mk_str(String::from_utf8_lossy(&v).trim_end_matches('\r'))
}
pub extern "C" fn net_close(id: i64) {
    if let Some(l) = LINKS.lock().unwrap().get_mut(id as usize) {
        if let Link::Talk(s) = l {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
        *l = Link::Gone;
    }
}

// ---- more for text ----

pub extern "C" fn str_is_letters(s: P) -> i64 {
    let s = unsafe { st(s) };
    (!s.is_empty() && s.chars().all(|c| c.is_alphabetic())) as i64
}
pub extern "C" fn str_is_digits(s: P) -> i64 {
    let s = unsafe { st(s) };
    (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())) as i64
}
pub extern "C" fn str_count(s: P, p: P) -> i64 {
    let (s, p) = unsafe { (st(s), st(p)) };
    if p.is_empty() { 0 } else { s.matches(p).count() as i64 }
}
pub extern "C" fn str_find_last(s: P, p: P) -> P {
    let (s, p) = unsafe { (st(s), st(p)) };
    s.rfind(p).map_or(std::ptr::null_mut(), |i| some(s[..i].chars().count() as i64))
}
pub extern "C" fn str_trim_start(s: P) -> P {
    mk_str(unsafe { st(s) }.trim_start())
}
pub extern "C" fn str_trim_end(s: P) -> P {
    mk_str(unsafe { st(s) }.trim_end())
}
