//! Pictures that a program reads: files, through GDI+ of Windows, and the sixel text of a terminal.

use std::collections::HashMap;
use std::rc::Rc;

pub struct Image {
    pub w: usize,
    pub h: usize,
    /// 0xAARRGGBB, colors already multiplied by alpha.
    pub px: Vec<u32>,
}

type Key = (String, Option<std::time::SystemTime>);
thread_local!(static READY: std::cell::RefCell<HashMap<Key, Option<Rc<Image>>>> = Default::default());

/// A file, or `sixel:` and its text. Read once, and again when the file changes.
pub fn get(name: &str) -> Option<Rc<Image>> {
    let time = if name.starts_with("sixel:") { None } else { Some(std::fs::metadata(name).ok()?.modified().ok()?) };
    let key = (name.to_string(), time);
    READY.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 500 {
            m.clear();
        }
        m.entry(key).or_insert_with(|| name.strip_prefix("sixel:").map_or_else(|| file(name), sixel).map(Rc::new)).clone()
    })
}

fn sixel(t: &str) -> Option<Image> {
    let b = t.as_bytes();
    let mut i = 0;
    let nums = |i: &mut usize| {
        let mut v = vec![0usize];
        while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b';') {
            if b[*i] == b';' {
                v.push(0);
            } else {
                let l = v.last_mut().unwrap();
                *l = (*l * 10 + (b[*i] - b'0') as usize).min(1 << 20);
            }
            *i += 1;
        }
        v
    };
    let (mut w, mut h) = (0, 0);
    let mut px = vec![];
    let mut colors = [0xff00_0000u32; 256];
    let (mut x, mut y, mut c, mut times) = (0, 0, 0, 1);
    while i < b.len() {
        let k = b[i];
        i += 1;
        match k {
            b'"' => {
                let v = nums(&mut i);
                (w, h) = (*v.get(2)?, *v.get(3)?);
                if w == 0 || h == 0 || w > 8192 || h > 8192 {
                    return None;
                }
                px = vec![0; w * h];
            }
            b'#' => {
                let v = nums(&mut i);
                c = v[0].min(255);
                if v.len() == 5 && v[1] == 2 {
                    let q = |n: usize| (n.min(100) * 255 / 100) as u32;
                    colors[c] = 0xff00_0000 | q(v[2]) << 16 | q(v[3]) << 8 | q(v[4]);
                }
            }
            b'!' => times = nums(&mut i)[0],
            b'$' => x = 0,
            b'-' => (x, y) = (0, y + 6),
            63..=126 => {
                for _ in 0..times.min(w.saturating_sub(x)) {
                    for j in (0..6).filter(|j| (k - 63) >> j & 1 != 0 && y + j < h) {
                        px[(y + j) * w + x] = colors[c];
                    }
                    x += 1;
                }
                times = 1;
            }
            _ => {}
        }
    }
    (w > 0).then_some(Image { w, h, px })
}

#[cfg(windows)]
fn file(name: &str) -> Option<Image> {
    use std::ffi::c_void;
    type H = *mut c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(n: *const u16) -> H;
        fn GetProcAddress(m: H, n: *const u8) -> H;
    }
    #[repr(C)]
    struct Data {
        w: u32,
        h: u32,
        stride: i32,
        format: i32,
        at: *const u32,
        _more: usize,
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // Loaded only when needed, so that other programs start as fast as before.
    unsafe {
        let lib = LoadLibraryW(wide("gdiplus.dll").as_ptr());
        if lib.is_null() {
            return None;
        }
        let f = |n: &[u8]| GetProcAddress(lib, n.as_ptr());
        let start: extern "system" fn(*mut usize, *const [usize; 3], H) -> i32 = std::mem::transmute(f(b"GdiplusStartup\0"));
        let load: extern "system" fn(*const u16, *mut H) -> i32 = std::mem::transmute(f(b"GdipCreateBitmapFromFile\0"));
        let width: extern "system" fn(H, *mut u32) -> i32 = std::mem::transmute(f(b"GdipGetImageWidth\0"));
        let height: extern "system" fn(H, *mut u32) -> i32 = std::mem::transmute(f(b"GdipGetImageHeight\0"));
        let lock: extern "system" fn(H, *const [i32; 4], u32, i32, *mut Data) -> i32 = std::mem::transmute(f(b"GdipBitmapLockBits\0"));
        let unlock: extern "system" fn(H, *mut Data) -> i32 = std::mem::transmute(f(b"GdipBitmapUnlockBits\0"));
        let drop_: extern "system" fn(H) -> i32 = std::mem::transmute(f(b"GdipDisposeImage\0"));
        static ON: std::sync::Once = std::sync::Once::new();
        ON.call_once(|| {
            let mut token = 0;
            start(&mut token, &[1, 0, 0], std::ptr::null_mut());
        });
        let mut b = std::ptr::null_mut();
        if load(wide(name).as_ptr(), &mut b) != 0 {
            return None;
        }
        let (mut w, mut h) = (0, 0);
        width(b, &mut w);
        height(b, &mut h);
        let mut d = Data { w: 0, h: 0, stride: 0, format: 0, at: std::ptr::null(), _more: 0 };
        // 32 bits, multiplied by alpha.
        let ok = w > 0 && h > 0 && w <= 16384 && h <= 16384 && lock(b, &[0, 0, w as i32, h as i32], 1, 0xe200b, &mut d) == 0;
        let out = ok.then(|| {
            let mut px = Vec::with_capacity((w * h) as usize);
            for y in 0..h as isize {
                px.extend_from_slice(std::slice::from_raw_parts(d.at.byte_offset(y * d.stride as isize), w as usize));
            }
            unlock(b, &mut d);
            Image { w: w as usize, h: h as usize, px }
        });
        drop_(b);
        out
    }
}
#[cfg(not(windows))]
fn file(_: &str) -> Option<Image> {
    None
}
