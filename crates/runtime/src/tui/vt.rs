//! A terminal in a panel: reads what a program writes and keeps the cells.

use crate::screen::{BOLD, DIM, REV, Style, UNDER};
use std::collections::VecDeque;
use unicode_width::UnicodeWidthChar;

pub type Line = Vec<(char, Style)>;
pub struct Vt {
    pub w: usize,
    pub h: usize,
    pub lines: Vec<Line>,
    pub past: VecDeque<Line>,
    other: Option<(Vec<Line>, usize, usize)>,
    pub x: usize,
    pub y: usize,
    keep: (usize, usize, Style),
    top: usize,
    bottom: usize,
    now: Style,
    pub app_keys: bool,
    pub cursor: bool,
    pub paste: bool,
    rest: String,
    /// What the program wants to be told.
    pub answer: String,
    /// The shell waits with an empty line; it says so with the marks 133;A and 133;C.
    pub ready: bool,
}
const NAMES: [u32; 16] = [0x0c0c0c, 0xe05561, 0x4ebf71, 0xd9a33c, 0x4a90e2, 0xb07fd8, 0x3fb6c6, 0xcccccc, 0x767676, 0xff7b86, 0x7ee29a, 0xf2c55c, 0x7cb7ff, 0xd3a6f5, 0x74dbe8, 0xf2f2f2];
fn number(n: u32) -> u32 {
    0x100_0000
        | match n {
            0..=15 => NAMES[n as usize],
            16..=231 => {
                let f = |k: u32| if k == 0 { 0 } else { 55 + 40 * k };
                let n = n - 16;
                f(n / 36) << 16 | f(n / 6 % 6) << 8 | f(n % 6)
            }
            _ => (8 + 10 * (n.min(255) - 232)) * 0x010101,
        }
}
impl Vt {
    pub fn new(w: usize, h: usize) -> Vt {
        let s = Style::default();
        Vt { w, h, lines: vec![vec![(' ', s); w]; h], past: VecDeque::new(), other: None, x: 0, y: 0, keep: (0, 0, s), top: 0, bottom: h - 1, now: s, app_keys: false, cursor: true, paste: false, rest: String::new(), answer: String::new(), ready: false }
    }
    fn blank(&self) -> (char, Style) {
        (' ', Style { fg: 0, bg: self.now.bg, attr: 0 })
    }
    pub fn resize(&mut self, w: usize, h: usize) {
        let s = Style::default();
        let fit = |v: &mut Vec<Line>, past: Option<&mut VecDeque<Line>>, y: &mut usize| {
            // Lines at the top leave first, so that the cursor stays on the page.
            let drop = (*y + 1).saturating_sub(h).min(v.len());
            let gone: Vec<Line> = v.drain(..drop).collect();
            if let Some(p) = past {
                p.extend(gone);
            }
            *y -= drop.min(*y);
            v.resize(h, vec![(' ', s); w]);
            v.iter_mut().for_each(|l| l.resize(w, (' ', s)));
        };
        let full = self.other.is_some();
        fit(&mut self.lines, if full { None } else { Some(&mut self.past) }, &mut self.y);
        if let Some(o) = &mut self.other {
            fit(&mut o.0, None, &mut o.2);
        }
        (self.w, self.h, self.top, self.bottom) = (w, h, 0, h - 1);
        self.x = self.x.min(w - 1);
    }
    fn scroll(&mut self, up: bool) {
        let b = vec![self.blank(); self.w];
        if up {
            let l = self.lines.remove(self.top);
            if self.top == 0 && self.other.is_none() {
                self.past.push_back(l);
                if self.past.len() > 5000 {
                    self.past.pop_front();
                }
            }
            self.lines.insert(self.bottom, b);
        } else {
            self.lines.remove(self.bottom);
            self.lines.insert(self.top, b);
        }
    }
    fn down(&mut self) {
        if self.y == self.bottom { self.scroll(true) } else { self.y = (self.y + 1).min(self.h - 1) }
    }
    fn letter(&mut self, c: char) {
        let n = c.width().unwrap_or(0);
        if n == 0 {
            return;
        }
        if self.x + n > self.w {
            self.x = 0;
            self.down();
        }
        self.lines[self.y][self.x] = (c, self.now);
        if n == 2 && self.x + 1 < self.w {
            self.lines[self.y][self.x + 1] = ('\0', self.now);
        }
        self.x += n;
    }
    pub fn feed(&mut self, t: &str) {
        let all = std::mem::take(&mut self.rest) + t;
        let mut s = all.as_str();
        while let Some(c) = s.chars().next() {
            if c == '\x1b' {
                match self.code(s) {
                    Some(n) => s = &s[n..],
                    None if s.len() < 100_000 => {
                        self.rest = s.into();
                        return;
                    }
                    None => s = &s[1..],
                }
                continue;
            }
            match c {
                '\r' => self.x = 0,
                '\n' | '\x0b' | '\x0c' => self.down(),
                '\x08' => self.x = self.x.min(self.w - 1).saturating_sub(1),
                '\t' => self.x = ((self.x / 8 + 1) * 8).min(self.w - 1),
                c if c < ' ' => {}
                c => self.letter(c),
            }
            s = &s[c.len_utf8()..];
        }
    }
    /// One code at the start of `s`; gives its length, or None when its end has not come yet.
    fn code(&mut self, s: &str) -> Option<usize> {
        let b = s.as_bytes();
        match *b.get(1)? {
            b'[' => {
                let end = 2 + b[2..].iter().position(|c| (0x40..=0x7e).contains(c))?;
                self.act(&s[2..end], b[end]);
                Some(end + 1)
            }
            b']' | b'P' | b'_' | b'^' => {
                let bell = s.find('\x07').map(|i| i + 1);
                let st = s[2..].find("\x1b\\").map(|i| i + 4);
                let end = match (bell, st) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                if end.is_some() && s.starts_with("\x1b]133;") {
                    self.ready = s[6..].starts_with('A');
                }
                end
            }
            b'(' | b')' | b'#' => b.get(2).map(|_| 3),
            c => {
                match c {
                    b'7' => self.keep = (self.x, self.y, self.now),
                    b'8' => (self.x, self.y, self.now) = (self.keep.0.min(self.w - 1), self.keep.1.min(self.h - 1), self.keep.2),
                    b'M' if self.y == self.top => self.scroll(false),
                    b'M' => self.y = self.y.saturating_sub(1),
                    b'D' => self.down(),
                    b'E' => {
                        self.x = 0;
                        self.down();
                    }
                    b'c' => *self = Vt { past: std::mem::take(&mut self.past), ..Vt::new(self.w, self.h) },
                    _ => {}
                }
                Some(1 + s[1..].chars().next()?.len_utf8())
            }
        }
    }
    fn act(&mut self, args: &str, c: u8) {
        let own = args.starts_with(['?', '>', '<', '=']);
        let v: Vec<usize> = args.trim_start_matches(['?', '>', '<', '=']).split([';', ':']).map(|n| n.trim_end_matches(' ').parse().unwrap_or(0)).collect();
        let n = v[0].max(1);
        let blank = self.blank();
        let (w, h) = (self.w, self.h);
        let x = self.x.min(w - 1);
        if own {
            if matches!(c, b'h' | b'l') {
                let on = c == b'h';
                for k in v {
                    match k {
                        1 => self.app_keys = on,
                        25 => self.cursor = on,
                        2004 => self.paste = on,
                        47 | 1047 | 1049 if on && self.other.is_none() => {
                            let page = vec![vec![(' ', Style::default()); w]; h];
                            self.other = Some((std::mem::replace(&mut self.lines, page), self.x, self.y));
                        }
                        47 | 1047 | 1049 if !on => {
                            if let Some((l, x, y)) = self.other.take() {
                                (self.lines, self.x, self.y) = (l, x, y.min(h - 1));
                            }
                        }
                        _ => {}
                    }
                }
            }
            return;
        }
        match c {
            b'A' => self.y = self.y.saturating_sub(n),
            b'B' | b'e' => self.y = (self.y + n).min(h - 1),
            b'C' | b'a' => self.x = (x + n).min(w - 1),
            b'D' => self.x = x.saturating_sub(n),
            b'E' => (self.x, self.y) = (0, (self.y + n).min(h - 1)),
            b'F' => (self.x, self.y) = (0, self.y.saturating_sub(n)),
            b'G' | b'`' => self.x = (n - 1).min(w - 1),
            b'd' => self.y = (n - 1).min(h - 1),
            b'H' | b'f' => (self.y, self.x) = ((n - 1).min(h - 1), (v.get(1).copied().unwrap_or(1).max(1) - 1).min(w - 1)),
            b'J' => {
                let (a, b) = match v[0] {
                    0 => (self.y * w + x, w * h),
                    1 => (0, self.y * w + x + 1),
                    _ => (0, w * h),
                };
                (a..b).for_each(|i| self.lines[i / w][i % w] = blank);
                if v[0] == 3 {
                    self.past.clear();
                }
            }
            b'K' => {
                let r = match v[0] {
                    0 => x..w,
                    1 => 0..x + 1,
                    _ => 0..w,
                };
                self.lines[self.y][r].fill(blank);
            }
            b'X' => self.lines[self.y][x..(x + n).min(w)].fill(blank),
            b'P' => {
                let l = &mut self.lines[self.y];
                l.drain(x..(x + n).min(w));
                l.resize(w, blank);
            }
            b'@' => {
                let l = &mut self.lines[self.y];
                (0..n.min(w)).for_each(|_| l.insert(x, blank));
                l.truncate(w);
            }
            b'L' | b'M' if (self.top..=self.bottom).contains(&self.y) => {
                for _ in 0..n.min(h) {
                    let (from, to) = if c == b'L' { (self.bottom, self.y) } else { (self.y, self.bottom) };
                    self.lines.remove(from);
                    self.lines.insert(to, vec![blank; w]);
                }
            }
            b'S' => (0..n.min(h)).for_each(|_| self.scroll(true)),
            b'T' => (0..n.min(h)).for_each(|_| self.scroll(false)),
            b'r' => {
                let (a, b) = (n - 1, v.get(1).copied().filter(|b| *b > 0).unwrap_or(h).min(h) - 1);
                if a < b {
                    (self.top, self.bottom, self.x, self.y) = (a, b, 0, 0);
                }
            }
            b's' => self.keep = (self.x, self.y, self.now),
            b'u' => (self.x, self.y) = (self.keep.0.min(w - 1), self.keep.1.min(h - 1)),
            b'n' if v[0] == 6 => self.answer += &format!("\x1b[{};{}R", self.y + 1, x + 1),
            b'c' => self.answer += "\x1b[?1;2c",
            b'm' => self.colors(&v),
            _ => {}
        }
    }
    fn colors(&mut self, v: &[usize]) {
        let mut i = 0;
        while i < v.len() {
            let s = &mut self.now;
            match v[i] {
                0 => *s = Style::default(),
                1 => s.attr |= BOLD,
                2 => s.attr |= DIM,
                4 => s.attr |= UNDER,
                7 => s.attr |= REV,
                22 => s.attr &= !(BOLD | DIM),
                24 => s.attr &= !UNDER,
                27 => s.attr &= !REV,
                n @ 30..=37 => s.fg = number(n as u32 - 30),
                n @ 40..=47 => s.bg = number(n as u32 - 40),
                n @ 90..=97 => s.fg = number(n as u32 - 82),
                n @ 100..=107 => s.bg = number(n as u32 - 92),
                39 => s.fg = 0,
                49 => s.bg = 0,
                n @ (38 | 48) => {
                    let get = |k: usize| v.get(i + k).copied().unwrap_or(0).min(255) as u32;
                    let (c, used) = if get(1) == 5 { (number(get(2)), 2) } else { (0x100_0000 | get(2) << 16 | get(3) << 8 | get(4), 4) };
                    *(if n == 38 { &mut s.fg } else { &mut s.bg }) = c;
                    i += used;
                }
                _ => {}
            }
            i += 1;
        }
    }
    /// What a program expects to read for a key.
    pub fn key(&self, k: &str) -> String {
        let (mut m, mut base) = (1, k);
        for (t, n) in [("ctrl+", 4), ("alt+", 2), ("shift+", 1)] {
            if let Some(r) = base.strip_prefix(t).filter(|r| !r.is_empty()) {
                (m, base) = (m + n, r);
            }
        }
        if k.chars().count() == 1 {
            return k.into();
        }
        let arrow = |c: &str| if m > 1 { format!("\x1b[1;{m}{c}") } else if self.app_keys { format!("\x1bO{c}") } else { format!("\x1b[{c}") };
        let tilde = |n: u32| if m > 1 { format!("\x1b[{n};{m}~") } else { format!("\x1b[{n}~") };
        match base {
            "up" => arrow("A"),
            "down" => arrow("B"),
            "right" => arrow("C"),
            "left" => arrow("D"),
            "home" => arrow("H"),
            "end" => arrow("F"),
            "insert" => tilde(2),
            "delete" => tilde(3),
            "pageup" => tilde(5),
            "pagedown" => tilde(6),
            "enter" if m > 1 => "\x1b\r".into(),
            "enter" => "\r".into(),
            "tab" if m == 2 => "\x1b[Z".into(),
            "tab" => "\t".into(),
            "esc" => "\x1b".into(),
            "backspace" => if m > 4 { "\x17" } else { "\x7f" }.into(),
            f if f.starts_with('f') && f.len() > 1 => match f[1..].parse::<u8>() {
                Ok(n @ 1..=4) => format!("\x1bO{}", (b'O' + n) as char),
                Ok(n @ 5..=12) => tilde([15, 17, 18, 19, 20, 21, 23, 24][n as usize - 5]),
                _ => String::new(),
            },
            c if m > 4 && c.len() == 1 && c.as_bytes()[0].is_ascii_lowercase() => ((c.as_bytes()[0] - 96) as char).to_string(),
            c if m == 3 && c.chars().count() == 1 => format!("\x1b{c}"),
            _ => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn text(v: &Vt) -> Vec<String> {
        v.lines.iter().map(|l| l.iter().map(|c| c.0).collect::<String>().trim_end().to_string()).collect()
    }
    #[test]
    fn programs_write_on_the_page() {
        let mut v = Vt::new(10, 3);
        v.feed("ab\r\n\x1b[31mred\x1b[0m\r\nthird\r\nlast");
        assert_eq!((text(&v), v.past.len()), (vec!["red".to_string(), "third".into(), "last".into()], 1));
        assert_eq!(v.lines[0][0].1.fg, 0x1e0_5561);
        // A code in two pieces, the other page and back.
        v.feed("\x1b[?10");
        v.feed("49h\x1b[Hfull\x1b[6n");
        assert_eq!((text(&v)[0].as_str(), v.answer.as_str()), ("full", "\x1b[1;5R"));
        v.feed("\x1b[?1049l\x1b[1;2H\x1b[K\x1b[2;3r\x1b[3;1H\nx");
        assert_eq!(text(&v), ["r", "last", "x"]);
        v.resize(4, 2);
        assert_eq!((text(&v), v.y), (vec!["last".to_string(), "x".into()], 1));
        assert_eq!((v.key("shift+left"), v.key("ctrl+c"), v.key("up")), ("\x1b[1;2D".into(), "\x03".into(), "\x1b[A".into()));
    }
}
