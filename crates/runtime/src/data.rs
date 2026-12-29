//! JSON, dates, bytes and the reason of the last failure.

use crate::*;
use std::cell::RefCell;

thread_local!(static WHY: RefCell<String> = const { RefCell::new(String::new()) });
/// Remembers why a function gives `none` or `false`; `error()` tells it.
pub fn why(t: impl Into<String>) {
    WHY.set(t.into());
}
pub fn why_io(name: &str, e: &std::io::Error) {
    use std::io::ErrorKind::*;
    let t = match e.kind() {
        NotFound => "there is no such file or folder".into(),
        PermissionDenied => "no permission, or another program uses it".into(),
        AlreadyExists => "it already exists".into(),
        DirectoryNotEmpty => "the folder is not empty".into(),
        _ => e.to_string(),
    };
    why(format!("{name}: {t}"));
}
pub extern "C" fn error() -> P {
    mk_str(&WHY.with_borrow(|w| w.clone()))
}

// ---- JSON ----

#[derive(Debug, Clone)]
pub enum J {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    List(Vec<J>),
    Map(Vec<(String, J)>),
}
struct Reader<'a> {
    b: &'a [u8],
    i: usize,
    deep: usize,
}
impl Reader<'_> {
    fn space(&mut self) {
        while self.b.get(self.i).is_some_and(|c| b" \t\r\n".contains(c)) {
            self.i += 1;
        }
    }
    fn err<T>(&self, t: &str) -> Result<T, String> {
        let line = 1 + self.b[..self.i.min(self.b.len())].iter().filter(|c| **c == b'\n').count();
        Err(format!("JSON line {line}: {t}"))
    }
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        let y = self.b.get(self.i) == Some(&c);
        self.i += y as usize;
        y
    }
    fn text(&mut self) -> Result<String, String> {
        let mut o: Vec<u8> = vec![];
        loop {
            let Some(&c) = self.b.get(self.i) else { return self.err("a text is not closed") };
            self.i += 1;
            match c {
                b'"' => return Ok(String::from_utf8_lossy(&o).into_owned()),
                b'\\' => {
                    let e = self.b.get(self.i).copied().unwrap_or(0);
                    self.i += 1;
                    let hex = |s: &mut Self| {
                        let h = s.b.get(s.i..s.i + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u16::from_str_radix(h, 16).ok());
                        s.i += 4;
                        h
                    };
                    match e {
                        b'n' => o.push(b'\n'),
                        b't' => o.push(b'\t'),
                        b'r' => o.push(b'\r'),
                        b'b' => o.push(8),
                        b'f' => o.push(12),
                        b'"' | b'\\' | b'/' => o.push(e),
                        b'u' => {
                            let Some(a) = hex(self) else { return self.err("bad \\u") };
                            let mut v = vec![a];
                            if (0xd800..0xdc00).contains(&a) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                self.i += 2;
                                v.extend(hex(self));
                            }
                            o.extend(String::from_utf16_lossy(&v).bytes());
                        }
                        _ => return self.err("unknown `\\` in a text"),
                    }
                }
                c => o.push(c),
            }
        }
    }
    fn value(&mut self) -> Result<J, String> {
        self.space();
        self.deep += 1;
        if self.deep > 500 {
            return self.err("nested too deeply");
        }
        let Some(&c) = self.b.get(self.i) else { return self.err("the text ends too early") };
        let r = match c {
            b'"' => {
                self.i += 1;
                J::Str(self.text()?)
            }
            b'[' => {
                self.i += 1;
                let mut v = vec![];
                while !self.eat(b']') {
                    if !v.is_empty() && !self.eat(b',') {
                        return self.err("expected `,` or `]`");
                    }
                    v.push(self.value()?);
                }
                J::List(v)
            }
            b'{' => {
                self.i += 1;
                let mut v = vec![];
                while !self.eat(b'}') {
                    if !v.is_empty() && !self.eat(b',') {
                        return self.err("expected `,` or `}`");
                    }
                    if !self.eat(b'"') {
                        return self.err("expected a name in quotes");
                    }
                    let k = self.text()?;
                    if !self.eat(b':') {
                        return self.err(&format!("expected `:` after \"{k}\""));
                    }
                    v.push((k, self.value()?));
                }
                J::Map(v)
            }
            b'-' | b'0'..=b'9' => {
                let a = self.i;
                while self.b.get(self.i).is_some_and(|c| b"+-.eE0123456789".contains(c)) {
                    self.i += 1;
                }
                let s = std::str::from_utf8(&self.b[a..self.i]).unwrap();
                if s.parse::<f64>().is_err() {
                    return self.err(&format!("`{s}` is not a number"));
                }
                J::Num(s.into())
            }
            _ => {
                let words = [("null", J::Null), ("true", J::Bool(true)), ("false", J::Bool(false))];
                let Some((w, v)) = words.into_iter().find(|w| self.b[self.i..].starts_with(w.0.as_bytes())) else { return self.err("expected a value") };
                self.i += w.len();
                v
            }
        };
        self.deep -= 1;
        Ok(r)
    }
}
pub fn parse(s: &str) -> Result<J, String> {
    let mut r = Reader { b: s.trim_start_matches('\u{feff}').as_bytes(), i: 0, deep: 0 };
    let v = r.value()?;
    r.space();
    if r.i < r.b.len() { r.err("more text after the end") } else { Ok(v) }
}

fn quote(s: &str, o: &mut String) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
}
fn show(j: &J, o: &mut String) {
    match j {
        J::Null => o.push_str("null"),
        J::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
        J::Num(n) => o.push_str(n),
        J::Str(s) => quote(s, o),
        J::List(v) => {
            o.push('[');
            for (i, x) in v.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                show(x, o);
            }
            o.push(']');
        }
        J::Map(v) => {
            o.push('{');
            for (i, (k, x)) in v.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                quote(k, o);
                o.push(':');
                show(x, o);
            }
            o.push('}');
        }
    }
}

unsafe fn to_json(v: i64, t: usize) -> J {
    let p = v as P;
    let float = |f: f64| if f.is_finite() { J::Num(format!("{f:?}")) } else { J::Null };
    unsafe {
        match desc(t as i64) {
            Desc::I64 => J::Num(v.to_string()),
            Desc::U64 => J::Num((v as u64).to_string()),
            Desc::F64 => float(f64::from_bits(v as u64)),
            Desc::Bool => J::Bool(v != 0),
            Desc::Str => J::Str(st(p).into()),
            Desc::List(e) => J::List((0..*p.add(1) as usize).map(|i| to_json(read(p, i), *e)).collect()),
            Desc::Struct(_, fs) => J::Map(fs.iter().enumerate().map(|(i, f)| (f.0.clone(), to_json(*p.add(1 + i), f.1))).collect()),
            // A plain case is its name, others are {"Sent": {"day": "Monday"}}.
            Desc::Enum(_, vs) => {
                let c = case(p, vs).0;
                if c.1.is_empty() {
                    return J::Str(c.0.clone());
                }
                let f = c.1.iter().enumerate().map(|(i, f)| (f.0.clone(), to_json(*p.add(2 + i), f.1))).collect();
                J::Map(vec![(c.0.clone(), J::Map(f))])
            }
            Desc::Map(k, x) => J::Map(
                map::pairs(p)
                    .into_iter()
                    .map(|(a, b)| {
                        let mut s = String::new();
                        fmt(a, *k as i64, false, &mut s);
                        (s, to_json(b, *x))
                    })
                    .collect(),
            ),
            Desc::Fn | Desc::Task | Desc::Env(_) => J::Null,
            Desc::Opt(_) if v == 0 => J::Null,
            Desc::Opt(e) => to_json(if boxed(*e) { *p.add(1) } else { v }, *e),
        }
    }
}
/// What stands for a field that the text does not have.
fn missing(t: usize) -> J {
    match desc(t as i64) {
        Desc::I64 | Desc::U64 | Desc::F64 => J::Num("0".into()),
        Desc::Bool => J::Bool(false),
        Desc::Str => J::Str(String::new()),
        Desc::List(_) => J::List(vec![]),
        Desc::Map(..) | Desc::Struct(..) => J::Map(vec![]),
        _ => J::Null,
    }
}
/// Whether `j` can become a value of the type; nothing is made before all of it fits.
fn check(j: &J, t: usize, at: &str) -> Result<(), String> {
    let no = |want: &str| {
        let mut s = String::new();
        show(j, &mut s);
        let short: String = s.chars().take(30).collect();
        Err(format!("JSON{}{at}: expected {want}, got {short}", if at.is_empty() { "" } else { " " }))
    };
    match (desc(t as i64), j) {
        (Desc::Opt(_), J::Null) => Ok(()),
        (Desc::Opt(e), _) => check(j, *e, at),
        (Desc::I64, J::Num(n)) if whole(n).is_some_and(|n| i64::try_from(n).is_ok()) => Ok(()),
        (Desc::U64, J::Num(n)) if whole(n).is_some_and(|n| u64::try_from(n).is_ok()) => Ok(()),
        (Desc::F64, J::Num(_)) | (Desc::Bool, J::Bool(_)) | (Desc::Str, J::Str(_)) => Ok(()),
        (Desc::I64 | Desc::U64, _) => no("a whole number"),
        (Desc::F64, _) => no("a number"),
        (Desc::Bool, _) => no("true or false"),
        (Desc::Str, _) => no("a text"),
        (Desc::List(e), J::List(v)) => v.iter().enumerate().try_for_each(|(i, x)| check(x, *e, &format!("{at}[{i}]"))),
        (Desc::List(_), _) => no("a list"),
        (Desc::Struct(_, fs), J::Map(v)) => fs.iter().try_for_each(|f| {
            let at = if at.is_empty() { f.0.clone() } else { format!("{at}.{}", f.0) };
            check(&field(v, f), f.1, &at)
        }),
        (Desc::Map(k, x), J::Map(v)) => v.iter().try_for_each(|(n, j)| {
            let at = if at.is_empty() { n.clone() } else { format!("{at}.{n}") };
            if key(n, *k).is_none() {
                return Err(format!("JSON {at}: this name does not fit the keys of the map"));
            }
            check(j, *x, &at)
        }),
        (Desc::Struct(..) | Desc::Map(..), _) => no("{...}"),
        (Desc::Enum(n, vs), _) => {
            let (name, inner) = match j {
                J::Str(s) => (s, vec![]),
                J::Map(v) if v.len() == 1 => (&v[0].0, if let J::Map(m) = &v[0].1 { m.clone() } else { return no(n) }),
                _ => return no(n),
            };
            let Some(c) = vs.iter().find(|c| c.0 == *name) else { return no(&format!("a case of {n}")) };
            c.1.iter().try_for_each(|f| check(&field(&inner, f), f.1, &format!("{at}.{}", f.0)))
        }
        (Desc::Fn | Desc::Task | Desc::Env(_), _) => no("a value that a file can hold"),
    }
}
fn whole(n: &str) -> Option<i128> {
    n.parse().ok().or_else(|| n.parse::<f64>().ok().filter(|f| f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i128))
}
fn field(v: &[(String, J)], f: &(String, usize)) -> J {
    v.iter().rev().find(|x| x.0 == f.0).map_or_else(|| missing(f.1), |x| x.1.clone())
}
fn key(n: &str, t: usize) -> Option<i64> {
    match desc(t as i64) {
        Desc::Str => Some(0),
        Desc::I64 => n.parse::<i64>().ok(),
        Desc::U64 => n.parse::<u64>().ok().map(|n| n as i64),
        Desc::Bool => n.parse::<bool>().ok().map(|b| b as i64),
        _ => None,
    }
}
unsafe fn make(j: &J, t: usize) -> i64 {
    unsafe {
        match (desc(t as i64), j) {
            (Desc::Opt(_), J::Null) => 0,
            (Desc::Opt(e), _) => {
                let v = make(j, *e);
                if boxed(*e) { some(v) as i64 } else { v }
            }
            (Desc::I64 | Desc::U64, J::Num(n)) => whole(n).unwrap_or(0) as i64,
            (Desc::F64, J::Num(n)) => n.parse::<f64>().unwrap_or(0.0).to_bits() as i64,
            (Desc::Bool, J::Bool(b)) => *b as i64,
            (Desc::Str, J::Str(s)) => mk_str(s) as i64,
            (Desc::List(e), J::List(v)) => {
                let bits: Vec<i64> = v.iter().map(|x| make(x, *e)).collect();
                if matches!(desc(*e as i64), Desc::Bool) {
                    let b: Vec<u8> = bits.iter().map(|x| *x as u8).collect();
                    return mk_list_raw(b.as_ptr(), b.len(), 1) as i64;
                }
                mk_list(&bits) as i64
            }
            (Desc::Struct(_, fs), J::Map(v)) => {
                let vals: Vec<i64> = fs.iter().map(|f| make(&field(v, f), f.1)).collect();
                let p = new_obj(1 + fs.len());
                vals.iter().enumerate().for_each(|(i, x)| *p.add(1 + i) = *x);
                p as i64
            }
            (Desc::Map(k, x), J::Map(v)) => {
                let p = map_new();
                for (n, j) in v {
                    let text = is_heap(*k);
                    let kv = if text { mk_str(n) as i64 } else { key(n, *k).unwrap_or(0) };
                    let val = make(j, *x);
                    let slot = map_slot(p, kv, t as i64);
                    if *slot != 0 && is_heap(*x) {
                        release(*slot as P, *x as i64);
                    }
                    *slot = val;
                    if text {
                        release_str(kv as P);
                    }
                }
                p as i64
            }
            (Desc::Enum(_, vs), _) => {
                let none = vec![];
                let (name, inner) = match j {
                    J::Str(s) => (s, &none),
                    J::Map(v) => (&v[0].0, if let J::Map(m) = &v[0].1 { m } else { &none }),
                    _ => return 0,
                };
                let n = vs.iter().position(|c| c.0 == *name).unwrap_or(0);
                let vals: Vec<i64> = vs[n].1.iter().map(|f| make(&field(inner, f), f.1)).collect();
                let size = 2 + vs.iter().map(|v| v.1.len()).max().unwrap_or(0);
                let p = new_obj(size);
                (1..size).for_each(|i| *p.add(i) = 0);
                *p.add(1) = n as i64;
                vals.iter().enumerate().for_each(|(i, x)| *p.add(2 + i) = *x);
                p as i64
            }
            _ => 0,
        }
    }
}

pub extern "C" fn json_write(v: i64, t: i64) -> P {
    let mut s = String::new();
    show(&unsafe { to_json(v, t as usize) }, &mut s);
    mk_str(&s)
}
/// `T?`, where `t` is `T`.
pub extern "C" fn json_read(s: P, t: i64) -> P {
    let t = t as usize;
    let j = match parse(unsafe { st(s) }).and_then(|j| check(&j, t, "").map(|_| j)) {
        Ok(j) => j,
        Err(e) => {
            why(e);
            return std::ptr::null_mut();
        }
    };
    let v = unsafe { make(&j, t) };
    if boxed(t) { some(v) } else { v as P }
}
/// The value at a path like `user.names.0`.
fn walk(s: P, path: P) -> Option<J> {
    let mut j = parse(unsafe { st(s) }).map_err(why).ok()?;
    let path = unsafe { st(path) };
    for w in path.split('.').filter(|w| !w.is_empty()) {
        let next = match j {
            J::Map(v) => v.into_iter().rev().find(|x| x.0 == w).map(|x| x.1),
            J::List(mut v) => w.parse::<usize>().ok().filter(|i| *i < v.len()).map(|i| v.swap_remove(i)),
            _ => None,
        };
        let Some(n) = next else {
            why(format!("JSON: there is no `{w}` in `{path}`"));
            return None;
        };
        j = n;
    }
    Some(j)
}
fn plain(j: &J) -> String {
    let mut o = String::new();
    if let J::Str(s) = j { o += s } else { show(j, &mut o) }
    o
}
pub extern "C" fn json_get(s: P, path: P) -> P {
    match walk(s, path) {
        None | Some(J::Null) => std::ptr::null_mut(),
        Some(j) => mk_str(&plain(&j)),
    }
}
pub extern "C" fn json_items(s: P, path: P) -> P {
    let v: Vec<String> = match walk(s, path) {
        Some(J::List(v)) => v.iter().map(plain).collect(),
        _ => vec![],
    };
    str_list(v.iter().map(|s| s.as_str()))
}

// ---- dates ----

/// Days since 1970 of a date, and back.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
fn date(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}
fn month_days(y: i64, m: i64) -> i64 {
    days(y + m / 12, m % 12 + 1, 1) - days(y, m, 1)
}

#[cfg(windows)]
mod zone {
    type S = [u16; 8];
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SystemTimeToTzSpecificLocalTime(zone: *const u8, a: *const S, b: *mut S) -> i32;
        fn TzSpecificLocalTimeToSystemTime(zone: *const u8, a: *const S, b: *mut S) -> i32;
    }
    fn change(t: i64, f: unsafe extern "system" fn(*const u8, *const S, *mut S) -> i32) -> i64 {
        let (d, s) = (t.div_euclid(86400), t.rem_euclid(86400));
        let (y, m, day) = super::date(d);
        if !(1602..30000).contains(&y) {
            return t;
        }
        let a: S = [y as u16, m as u16, 0, day as u16, (s / 3600) as u16, (s / 60 % 60) as u16, (s % 60) as u16, 0];
        let mut b: S = [0; 8];
        if unsafe { f(std::ptr::null(), &a, &mut b) } == 0 {
            return t;
        }
        super::days(b[0] as i64, b[1] as i64, b[3] as i64) * 86400 + b[4] as i64 * 3600 + b[5] as i64 * 60 + b[6] as i64
    }
    /// Seconds as the clock on the wall shows them, and back.
    pub fn local(t: i64) -> i64 {
        change(t, SystemTimeToTzSpecificLocalTime)
    }
    pub fn world(t: i64) -> i64 {
        change(t, TzSpecificLocalTimeToSystemTime)
    }
}
#[cfg(not(windows))]
mod zone {
    pub fn local(t: i64) -> i64 {
        t
    }
    pub fn world(t: i64) -> i64 {
        t
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MARKS: [&str; 8] = ["YYYY", "Month", "MM", "Day", "DD", "hh", "mm", "ss"];
/// Times far away from us have no date.
const FAR: i64 = 900_000_000_000;

pub extern "C" fn time_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
pub extern "C" fn time_text(t: i64, format: P) -> P {
    let l = zone::local(t.clamp(-FAR / 10, FAR));
    let (d, s) = (l.div_euclid(86400), l.rem_euclid(86400));
    let (y, m, day) = date(d);
    let mut f = unsafe { st(format) };
    let mut o = String::new();
    while let Some(c) = f.chars().next() {
        let Some(k) = MARKS.iter().find(|k| f.starts_with(**k)) else {
            o.push(c);
            f = &f[c.len_utf8()..];
            continue;
        };
        f = &f[k.len()..];
        o += &match *k {
            "YYYY" => format!("{y:04}"),
            "Month" => MONTHS[m as usize - 1].into(),
            "MM" => format!("{m:02}"),
            "Day" => DAYS[(d + 3).rem_euclid(7) as usize].into(),
            "DD" => format!("{day:02}"),
            "hh" => format!("{:02}", s / 3600),
            "mm" => format!("{:02}", s / 60 % 60),
            _ => format!("{:02}", s % 60),
        };
    }
    mk_str(&o)
}
pub extern "C" fn time_read(t: P, format: P) -> P {
    let (mut t, mut f) = unsafe { (st(t).trim(), st(format).trim()) };
    let whole = format!("`{t}` is not a date like {f}");
    let no = || {
        why(whole.clone());
        std::ptr::null_mut()
    };
    let mut v = [1970i64, 1, 1, 0, 0, 0];
    while let Some(c) = f.chars().next() {
        let Some(k) = MARKS.iter().find(|k| f.starts_with(**k)) else {
            let Some(r) = t.strip_prefix(c) else { return no() };
            (t, f) = (r, &f[c.len_utf8()..]);
            continue;
        };
        f = &f[k.len()..];
        if *k == "Month" || *k == "Day" {
            let names: &[&str] = if *k == "Month" { &MONTHS } else { &DAYS };
            let Some(i) = names.iter().position(|n| t.get(..n.len()).is_some_and(|x| x.eq_ignore_ascii_case(n))) else { return no() };
            t = &t[names[i].len()..];
            if *k == "Month" {
                v[1] = i as i64 + 1;
            }
            continue;
        }
        let most = if *k == "YYYY" { 4 } else { 2 };
        let n = t.bytes().take(most).take_while(|b| b.is_ascii_digit()).count();
        let Ok(x) = t[..n].parse() else { return no() };
        t = &t[n..];
        v[["YYYY", "MM", "DD", "hh", "mm", "ss"].iter().position(|m| m == k).unwrap()] = x;
    }
    let ok = t.is_empty() && (1..=12).contains(&v[1]) && v[2] >= 1 && v[2] <= month_days(v[0], v[1]) && v[3] < 24 && v[4] < 60 && v[5] < 60;
    if !ok {
        return no();
    }
    some(zone::world(days(v[0], v[1], v[2]) * 86400 + v[3] * 3600 + v[4] * 60 + v[5]))
}
/// Months and days follow the calendar, so the hour stays when the clocks change.
pub extern "C" fn time_add(t: i64, n: i64, unit: P, pos: i64) -> i64 {
    let unit = unsafe { st(unit) };
    let n = n.clamp(-FAR, FAR);
    let l = zone::local(t);
    let (d, s) = (l.div_euclid(86400), l.rem_euclid(86400));
    let day = |k: i64| zone::world((d + n.saturating_mul(k)).clamp(-FAR / 86400, FAR / 86400) * 86400 + s);
    match unit.trim_end_matches('s') {
        "second" => t.saturating_add(n),
        "minute" => t.saturating_add(n * 60),
        "hour" => t.saturating_add(n * 3600),
        "day" => day(1),
        "week" => day(7),
        "month" | "year" => {
            let (y, m, dd) = date(d);
            let m = (y * 12 + m - 1 + n * if unit.starts_with('y') { 12 } else { 1 }).clamp(0, 12 * 29000);
            let (y, m) = (m.div_euclid(12), m.rem_euclid(12) + 1);
            zone::world(days(y, m, dd.min(month_days(y, m))) * 86400 + s)
        }
        _ => fail("R09", pos, &format!("unknown unit `{unit}`; known: seconds minutes hours days weeks months years")),
    }
}
pub extern "C" fn time_part(t: i64, what: P, pos: i64) -> i64 {
    let l = zone::local(t.clamp(-FAR / 10, FAR));
    let (d, s) = (l.div_euclid(86400), l.rem_euclid(86400));
    let (y, m, day) = date(d);
    match unsafe { st(what) } {
        "year" => y,
        "month" => m,
        "day" => day,
        "hour" => s / 3600,
        "minute" => s / 60 % 60,
        "second" => s % 60,
        "weekday" => (d + 3).rem_euclid(7) + 1,
        "yearday" => d - days(y, 1, 1) + 1,
        w => fail("R09", pos, &format!("unknown part `{w}`; known: year month day hour minute second weekday yearday")),
    }
}

// ---- bytes and files ----

pub extern "C" fn read_bytes(p: P) -> P {
    match std::fs::read(path(p)) {
        Ok(b) => mk_list(&b.iter().map(|b| *b as i64).collect::<Vec<_>>()),
        Err(e) => {
            why_io(path(p), &e);
            std::ptr::null_mut()
        }
    }
}
pub extern "C" fn write_bytes(p: P, b: P) -> i64 {
    let v = unsafe { items(b) };
    if let Some(x) = v.iter().find(|x| !(0..256).contains(*x)) {
        why(format!("{x} is not a byte; bytes are 0 to 255"));
        return 0;
    }
    if !may_change(p) {
        return 0;
    }
    done(path(p), std::fs::write(path(p), v.iter().map(|x| *x as u8).collect::<Vec<_>>()))
}
pub fn done<T>(name: &str, r: std::io::Result<T>) -> i64 {
    if let Err(e) = &r {
        why_io(name, e);
    }
    r.is_ok() as i64
}
pub extern "C" fn copy_file(a: P, b: P) -> i64 {
    if !may_change(b) {
        return 0;
    }
    if std::path::Path::new(path(b)).exists() {
        why(format!("{}: it already exists", path(b)));
        return 0;
    }
    done(path(a), std::fs::copy(path(a), path(b)))
}
pub extern "C" fn file_size(p: P) -> P {
    match std::fs::metadata(path(p)) {
        Ok(m) => some(m.len() as i64),
        Err(e) => {
            why_io(path(p), &e);
            std::ptr::null_mut()
        }
    }
}
pub extern "C" fn file_time(p: P) -> P {
    match std::fs::metadata(path(p)).and_then(|m| m.modified()) {
        Ok(t) => some(t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)),
        Err(e) => {
            why_io(path(p), &e);
            std::ptr::null_mut()
        }
    }
}
/// `expect a == b` in a test that is not so.
pub extern "C" fn expect_failed(t: P, pos: i64) {
    fail("T01", pos, unsafe { st(t) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_go_there_and_back() {
        assert_eq!((days(1970, 1, 1), days(2024, 2, 29), date(19782)), (0, 19782, (2024, 2, 29)));
        assert_eq!((month_days(2023, 2), month_days(2024, 2), month_days(2025, 12)), (28, 29, 31));
        for z in (-200_000..200_000).step_by(97) {
            let (y, m, d) = date(z);
            assert_eq!(days(y, m, d), z);
        }
    }
    #[test]
    fn json_is_read_strictly() {
        let there = |s: &str| {
            let mut o = String::new();
            show(&parse(s).unwrap(), &mut o);
            o
        };
        assert_eq!(there(r#" {"a": [1, -2.5e3, true, null], "b": "\u017c\ud83d\ude00\n"} "#), "{\"a\":[1,-2.5e3,true,null],\"b\":\"ż😀\\n\"}");
        for bad in ["", "{", "[1,]", "{\"a\" 1}", "[1] 2", "\"x", "tru", "{a:1}", "-"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}

/// Lines of both texts, with `  `, `- ` or `+ ` in front.
pub extern "C" fn diff(a: P, b: P) -> P {
    let out = unsafe { diff_lines(st(a), st(b)) };
    str_list(out.iter().map(|s| s.as_str()))
}
pub fn diff_lines(a: &str, b: &str) -> Vec<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[same..].iter().rev().zip(b[same..].iter().rev()).take_while(|(x, y)| x == y).count();
    let mut out: Vec<String> = a[..same].iter().map(|l| format!("  {l}")).collect();
    changes(&a[same..a.len() - end], &b[same..b.len() - end], &mut out);
    out.extend(a[a.len() - end..].iter().map(|l| format!("  {l}")));
    out
}
/// The shortest way from `a` to `b` (Myers).
fn changes(a: &[&str], b: &[&str], out: &mut Vec<String>) {
    let (n, m) = (a.len() as i64, b.len() as i64);
    let most = n + m;
    let at = |k: i64| (k + most + 1) as usize;
    let mut v = vec![0i64; 2 * most as usize + 3];
    let mut steps: Vec<Vec<i64>> = vec![];
    // Texts with nothing in common would take very long, and nobody reads such a list line by line.
    let limit = most.min(3000);
    let mut found = false;
    'all: for d in 0..=limit {
        steps.push(v[at(-d - 1)..=at(d + 1)].to_vec());
        for k in (-d..=d).step_by(2) {
            let mut x = if k == -d || k != d && v[at(k - 1)] < v[at(k + 1)] { v[at(k + 1)] } else { v[at(k - 1)] + 1 };
            while x < n && x - k < m && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            v[at(k)] = x;
            if x >= n && x - k >= m {
                found = true;
                break 'all;
            }
        }
    }
    if !found {
        out.extend(a.iter().map(|l| format!("- {l}")));
        out.extend(b.iter().map(|l| format!("+ {l}")));
        return;
    }
    let (mut x, mut y, mut back) = (n, m, vec![]);
    for (d, v) in steps.iter().enumerate().rev() {
        let d = d as i64;
        let get = |k: i64| v[(k + d + 1) as usize];
        let k = x - y;
        let from = if k == -d || k != d && get(k - 1) < get(k + 1) { k + 1 } else { k - 1 };
        let (px, py) = if d == 0 { (0, 0) } else { (get(from), get(from) - from) };
        while x > px && y > py {
            x -= 1;
            y -= 1;
            back.push(format!("  {}", a[x as usize]));
        }
        if d > 0 {
            back.push(if x == px { format!("+ {}", b[py as usize]) } else { format!("- {}", a[px as usize]) });
        }
        (x, y) = (px, py);
    }
    out.extend(back.into_iter().rev());
}

/// Into the recycle bin, so that a mistake can be undone.
pub extern "C" fn delete_folder(p: P) -> i64 {
    if !may_change(p) {
        return 0;
    }
    let d = std::path::Path::new(path(p));
    let Ok(full) = std::path::absolute(d) else { return 0 };
    if !full.is_dir() {
        why(format!("{}: there is no such folder", path(p)));
        return 0;
    }
    if full.parent().is_none() || std::env::current_dir().is_ok_and(|c| c.starts_with(&full)) {
        why(format!("{}: the program works in this folder", path(p)));
        return 0;
    }
    to_bin(&full) as i64
}
#[cfg(windows)]
fn to_bin(p: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[repr(C)]
    struct Op {
        window: usize,
        what: u32,
        from: *const u16,
        to: *const u16,
        flags: u16,
        stopped: i32,
        names: usize,
        title: *const u16,
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHFileOperationW(o: *mut Op) -> i32;
    }
    let from: Vec<u16> = p.as_os_str().encode_wide().chain([0, 0]).collect();
    // Delete, with undo and without questions; it asks when the bin cannot take it.
    let mut o = Op { window: 0, what: 3, from: from.as_ptr(), to: std::ptr::null(), flags: 0x40 | 0x10 | 0x4 | 0x400 | 0x4000, stopped: 0, names: 0, title: std::ptr::null() };
    unsafe { SHFileOperationW(&mut o) == 0 && o.stopped == 0 }
}
#[cfg(not(windows))]
fn to_bin(p: &std::path::Path) -> bool {
    std::fs::remove_dir_all(p).is_ok()
}
