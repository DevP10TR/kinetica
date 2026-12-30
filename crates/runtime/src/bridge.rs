//! Pictures and windows for the library in Kinetica, as long as drawing is written in Rust.

use crate::draw::{DRAW, Draw};
use crate::window::{LEAVE, STAY};
use crate::{P, st};
use std::sync::atomic::Ordering::Relaxed;

fn at<'a>(d: i64) -> &'a mut Draw {
    unsafe { &mut *(d as *mut Draw) }
}
fn s<'a>(p: P) -> &'a str {
    unsafe { st(p) }
}
/// An empty picture; `mem.canvas_drop` frees it.
pub extern "C" fn mem_canvas(w: i64, h: i64, scale: f64) -> i64 {
    Box::into_raw(Box::new(Draw::new(w.max(1) as usize, h.max(1) as usize, scale))) as i64
}
pub extern "C" fn mem_canvas_drop(d: i64) {
    drop(unsafe { Box::from_raw(d as *mut Draw) });
}
/// The picture of `draw`, which is also that of the window; it stays where it is.
pub extern "C" fn mem_canvas_main() -> i64 {
    crate::draw::with(|d| d as *mut Draw as i64)
}
pub extern "C" fn mem_canvas_dots(d: i64) -> i64 {
    at(d).px.as_mut_ptr() as i64
}
pub extern "C" fn mem_canvas_wide(d: i64) -> i64 {
    at(d).w as i64
}
pub extern "C" fn mem_canvas_high(d: i64) -> i64 {
    at(d).h as i64
}
pub extern "C" fn mem_canvas_scale(d: i64) -> f64 {
    at(d).scale()
}
pub extern "C" fn mem_canvas_icon(d: i64, x: f64, y: f64, size: f64, c: P, paths: P) {
    at(d).icon(x, y, size, s(c), &s(paths).split('|').collect::<Vec<_>>());
}
pub extern "C" fn mem_canvas_rect(d: i64, x: f64, y: f64, w: f64, h: f64, c: P) {
    at(d).ui_rect(x, y, w, h, 0.0, s(c));
}
pub extern "C" fn mem_canvas_text(d: i64, x: f64, y: f64, t: P, size: f64, style: P) {
    at(d).ui_text(x, y, s(t), size, s(style));
}
/// The width of `M` and the height of a line in the letters of code.
pub extern "C" fn mem_canvas_letter(d: i64) -> f64 {
    at(d).ui_char_width('M', 1.0, "mono")
}
pub extern "C" fn mem_canvas_line(d: i64, size: f64) -> f64 {
    at(d).ui_height(size, "mono")
}
/// Draws `iw` x `ih` pixels at a place.
pub extern "C" fn mem_canvas_image(d: i64, x: f64, y: f64, w: f64, h: f64, px: i64, iw: i64, ih: i64) {
    let px = unsafe { std::slice::from_raw_parts(px as *const u32, (iw * ih) as usize) }.to_vec();
    at(d).image(x, y, w, h, &crate::image::Image { w: iw as usize, h: ih as usize, px });
}
pub extern "C" fn mem_canvas_save(d: i64, file: P) -> i64 {
    at(d).save(s(file)) as i64
}
/// A picture from a file: its address, its width and its height go to `to`. It stays until the next one.
pub extern "C" fn mem_picture(file: P, to: i64) -> i64 {
    thread_local!(static LAST: std::cell::RefCell<Option<std::rc::Rc<crate::image::Image>>> = const { std::cell::RefCell::new(None) });
    let Some(i) = crate::image::get(s(file)) else { return 0 };
    unsafe { *(to as *mut [i64; 3]) = [i.px.as_ptr() as i64, i.w as i64, i.h as i64] };
    LAST.with(|l| *l.borrow_mut() = Some(i));
    1
}
pub extern "C" fn mem_has_window() -> i64 {
    crate::app::has_window() as i64
}
pub extern "C" fn mem_window_frame(page: i64, text: i64) {
    crate::window::frame(page as u32, text as u32);
}
/// 1 to the sides, 2 up and down, 0 the usual pointer.
pub extern "C" fn mem_window_border(kind: i64) {
    crate::window::border_pointer(kind as usize);
}
/// The program decides itself about its end.
pub extern "C" fn mem_window_stays(on: i64) {
    STAY.store(on != 0, Relaxed);
}
/// Whether somebody wanted to close such a window.
pub extern "C" fn mem_window_leaves() -> i64 {
    LEAVE.swap(false, Relaxed) as i64
}
/// Whether the window can be drawn at all.
pub extern "C" fn mem_window_ready() -> i64 {
    DRAW.lock().unwrap().is_some() as i64
}
/// A line from the input, "" at its end.
pub extern "C" fn mem_typed_line() -> P {
    let mut t = String::new();
    let _ = std::io::stdin().read_line(&mut t);
    crate::mk_str(&t)
}
pub extern "C" fn mem_clipboard() -> P {
    crate::mk_str(&crate::window::clipboard_paste())
}
pub extern "C" fn mem_set_clipboard(t: P) {
    crate::window::clipboard_copy(s(t));
}
