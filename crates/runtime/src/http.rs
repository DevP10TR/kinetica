//! Asking other servers, with `https`: WinHTTP is a part of Windows.

use crate::memory::why;
use crate::*;

const MOST: usize = 256 << 20;

pub struct Answer {
    pub status: u32,
    pub body: Vec<u8>,
}

#[cfg(windows)]
mod win {
    type H = *mut std::ffi::c_void;
    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> H;
        fn WinHttpConnect(s: H, host: *const u16, port: u16, z: u32) -> H;
        fn WinHttpOpenRequest(c: H, verb: *const u16, path: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> H;
        fn WinHttpSetOption(h: H, option: u32, v: *const u32, n: u32) -> i32;
        fn WinHttpSetTimeouts(h: H, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
        fn WinHttpSendRequest(r: H, headers: *const u16, n: u32, body: *const u8, len: u32, total: u32, context: usize) -> i32;
        fn WinHttpReceiveResponse(r: H, z: usize) -> i32;
        fn WinHttpQueryHeaders(r: H, info: u32, name: *const u16, buf: *mut u32, n: *mut u32, index: *mut u32) -> i32;
        fn WinHttpQueryDataAvailable(r: H, n: *mut u32) -> i32;
        fn WinHttpReadData(r: H, buf: *mut u8, n: u32, read: *mut u32) -> i32;
        fn WinHttpCloseHandle(h: H) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLastError() -> u32;
    }
    struct Handle(H);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    fn handle(h: H) -> Result<Handle, String> {
        if h.is_null() { Err(reason()) } else { Ok(Handle(h)) }
    }
    fn reason() -> String {
        match unsafe { GetLastError() } {
            12002 => "the server does not answer in time".into(),
            12007 => "there is no such server".into(),
            12029 => "cannot connect to the server".into(),
            12030 | 12152 => "the server ended the connection".into(),
            12175 | 12157 | 12045 | 12037 | 12038 => "the server has no valid certificate".into(),
            e => format!("the request failed (Windows error {e})"),
        }
    }
    pub fn ask(method: &str, url: &str, headers: &[&str], body: &[u8], part: &mut dyn FnMut(u32, &[u8]) -> bool) -> Result<u32, String> {
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let low = url.to_ascii_lowercase();
        let safe = low.starts_with("https://");
        let rest = if safe { &url[8..] } else if low.starts_with("http://") { &url[7..] } else { return Err("an address starts with https:// or http://".into()) };
        let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (host, path) = (&rest[..cut], rest[cut..].split('#').next().unwrap_or(""));
        let (host, port) = match host.rsplit_once(':') {
            Some((h, p)) if !p.contains(']') => (h, p.parse().map_err(|_| "bad port in the address")?),
            _ => (host, if safe { 443 } else { 80 }),
        };
        if host.is_empty() || host.contains(['@', ' ']) {
            return Err("bad address".into());
        }
        // Letters outside ASCII and spaces are written as %XX.
        let path: String = path.bytes().map(|b| if b <= b' ' || b >= 127 || b == b'"' { format!("%{b:02X}") } else { (b as char).to_string() }).collect();
        let path = if path.starts_with('/') { path } else { format!("/{path}") };
        if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err("the method is GET, POST, PUT, PATCH or DELETE".into());
        }
        if headers.iter().any(|h| h.contains(['\r', '\n']) || !h.contains(':')) {
            return Err("a header is written `Name: value`".into());
        }
        let null = std::ptr::null;
        unsafe {
            let s = handle(WinHttpOpen(w("kin").as_ptr(), 4, null(), null(), 0))?;
            WinHttpSetTimeouts(s.0, 10_000, 10_000, 30_000, 120_000);
            let c = handle(WinHttpConnect(s.0, w(host).as_ptr(), port, 0))?;
            let r = handle(WinHttpOpenRequest(c.0, w(method).as_ptr(), w(&path).as_ptr(), null(), null(), std::ptr::null(), if safe { 0x80_0000 } else { 0 }))?;
            // Smaller answers: gzip and deflate.
            WinHttpSetOption(r.0, 118, &3, 4);
            // Cookies are the business of the program.
            WinHttpSetOption(r.0, 63, &1, 4);
            let h = w(&headers.join("\r\n"));
            let n = if headers.is_empty() { 0 } else { h.len() as u32 - 1 };
            if WinHttpSendRequest(r.0, if n == 0 { null() } else { h.as_ptr() }, n, body.as_ptr(), body.len() as u32, body.len() as u32, 0) == 0 || WinHttpReceiveResponse(r.0, 0) == 0 {
                return Err(reason());
            }
            let (mut status, mut size) = (0u32, 4u32);
            WinHttpQueryHeaders(r.0, 19 | 0x2000_0000, null(), &mut status, &mut size, std::ptr::null_mut());
            part(status, &[]);
            let mut buf = vec![0u8; 64 << 10];
            loop {
                // Only what is there already, so that a slow answer comes in parts.
                let (mut there, mut got) = (0, 0);
                if WinHttpQueryDataAvailable(r.0, &mut there) == 0 {
                    return Err(reason());
                }
                if there == 0 {
                    return Ok(status);
                }
                if WinHttpReadData(r.0, buf.as_mut_ptr(), there.min(buf.len() as u32), &mut got) == 0 {
                    return Err(reason());
                }
                if got == 0 || !part(status, &buf[..got as usize]) {
                    return Ok(status);
                }
            }
        }
    }
}
#[cfg(not(windows))]
mod win {
    use super::*;
    pub fn ask(method: &str, url: &str, _: &[&str], _: &[u8], part: &mut dyn FnMut(u32, &[u8]) -> bool) -> Result<u32, String> {
        if method != "GET" {
            return Err("only GET works on this system".into());
        }
        crate::web::fetch(url).map(|t| {
            part(200, t.as_bytes());
            200
        }).ok_or("cannot get it".into())
    }
}

pub use win::ask;
fn all(method: &str, url: &str, headers: &[&str], body: &[u8]) -> Result<Answer, String> {
    let mut out = vec![];
    let status = ask(method, url, headers, body, &mut |_, b| {
        out.extend_from_slice(b);
        out.len() <= MOST
    })?;
    if out.len() > MOST { Err("the answer is larger than 256 MB".into()) } else { Ok(Answer { status, body: out }) }
}

fn get(url: P) -> Option<Vec<u8>> {
    let url = unsafe { st(url) };
    let r = all("GET", url, &[], &[]).and_then(|a| if (200..300).contains(&a.status) { Ok(a.body) } else { Err(format!("the server answers {}", a.status)) });
    r.map_err(|e| why(format!("{url}: {e}"))).ok()
}
pub extern "C" fn web_get(url: P) -> P {
    get(url).map_or(std::ptr::null_mut(), |b| mk_str(&String::from_utf8_lossy(&b)))
}
pub extern "C" fn web_save(url: P, to: P) -> i64 {
    if !may_change(to) {
        return 0;
    }
    get(url).map_or(0, |b| lib!(write_all(to => P, b.as_ptr() => *const u8, b.len() => usize) -> i64))
}
/// `WebReply?`: also answers like 404 are an answer.
pub extern "C" fn web_ask(method: P, url: P, headers: P, body: P) -> P {
    let (m, u, b) = unsafe { (st(method), st(url), st(body)) };
    let h: Vec<&str> = unsafe { items(headers) }.iter().map(|h| unsafe { st(*h as P) }).collect();
    match all(m, u, &h, b.as_bytes()) {
        Ok(a) => unsafe {
            let o = new_obj(3);
            *o.add(1) = a.status as i64;
            *o.add(2) = mk_str(&String::from_utf8_lossy(&a.body)) as i64;
            o
        },
        Err(e) => {
            why(format!("{u}: {e}"));
            std::ptr::null_mut()
        }
    }
}
