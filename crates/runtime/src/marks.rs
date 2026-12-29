//! Text with marks, as AI models write it: **bold**, `code`, # titles, lists, blocks of code and changes.

use std::collections::HashMap;
use std::rc::Rc;

pub const BOLD: u8 = 1;
pub const CODE: u8 = 2;
pub const HEAD: u8 = 4;
pub const WEAK: u8 = 8;
pub const PLUS: u8 = 16;
pub const MINUS: u8 = 32;

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Line {
    /// Columns in front.
    pub inward: i64,
    /// A line of a block of code: its color goes to the right edge.
    pub block: bool,
    pub parts: Vec<(String, u8)>,
}

/// `**bold**` and `` `code` `` in one line. A mark without its end stays as it is.
fn inline(t: &str, base: u8, out: &mut Vec<(String, u8)>) {
    let mut now = String::new();
    let mut rest = t;
    while !rest.is_empty() {
        let hit = [("**", BOLD), ("`", CODE), ("*", 0)].into_iter().find_map(|(m, f)| {
            let inner = rest.strip_prefix(m)?;
            let end = inner.find(m).filter(|e| *e > 0)?;
            // 2 * 3 * 4 is no mark.
            if f == 0 && (inner.starts_with(' ') || inner[..end].ends_with(' ')) {
                return None;
            }
            Some((&inner[..end], f, &inner[end + m.len()..]))
        });
        if let Some((inner, f, after)) = hit {
            if !now.is_empty() {
                out.push((std::mem::take(&mut now), base));
            }
            if f == CODE { out.push((inner.into(), base | f)) } else { inline(inner, base | f, out) }
            rest = after;
        } else {
            let c = rest.chars().next().unwrap();
            now.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !now.is_empty() {
        out.push((now, base));
    }
}
/// `+21 -2` gets the colors of changes.
pub fn counted(t: &str, base: u8) -> Vec<(String, u8)> {
    let mut out: Vec<(String, u8)> = vec![];
    for (i, w) in t.split(' ').enumerate() {
        let n = |c: char| w.strip_prefix(c).is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()));
        let f = if n('+') { PLUS } else if n('-') { MINUS } else { base };
        let w = if i > 0 { format!(" {w}") } else { w.into() };
        match out.last_mut() {
            Some(l) if l.1 == f => l.0 += &w,
            _ => out.push((w, f)),
        }
    }
    out
}

/// Breaks parts of a line into lines that are not wider than `w`.
fn wrap(l: Line, w: f64, wide: &mut dyn FnMut(&str, u8) -> f64, out: &mut Vec<Line>) {
    let w = (w - wide(" ", 0) * l.inward as f64).max(1.0);
    let mut now = Line { parts: vec![], ..l.clone() };
    let mut used = 0.0;
    for (t, f) in &l.parts {
        for word in t.split_inclusive(' ') {
            let mut word = word;
            let full = wide(word.trim_end(), *f);
            if used > 0.0 && used + full > w {
                out.push(std::mem::replace(&mut now, Line { parts: vec![], ..l.clone() }));
                used = 0.0;
            }
            // A word that is wider than a whole line.
            while used == 0.0 && wide(word.trim_end(), *f) > w && word.chars().count() > 1 {
                let mut end = word.chars().next().unwrap().len_utf8();
                for (i, c) in word.char_indices().skip(1) {
                    if wide(&word[..i + c.len_utf8()], *f) > w {
                        break;
                    }
                    end = i + c.len_utf8();
                }
                out.push(Line { parts: vec![(word[..end].into(), *f)], ..l.clone() });
                word = &word[end..];
            }
            if word.is_empty() {
                continue;
            }
            used += wide(word, *f);
            match now.parts.last_mut() {
                Some(p) if p.1 == *f => p.0 += word,
                _ => now.parts.push((word.into(), *f)),
            }
        }
    }
    out.push(now);
}

/// A text that stays in one line, with the colors of changes.
pub fn one(t: &str, wide: &mut dyn FnMut(&str, u8) -> f64) -> Line {
    let l = lines(t, 1e6, 2, wide)[0].clone();
    let parts = l.parts.iter().flat_map(|(t, f)| if *f == 0 { counted(t, 0) } else { vec![(t.clone(), *f)] }).collect();
    Line { parts, ..l }
}

fn read(t: &str, w: f64, wide: &mut dyn FnMut(&str, u8) -> f64) -> Vec<Line> {
    let mut out = vec![];
    let mut block: Option<String> = None;
    for l in t.trim_end().split('\n') {
        let l = &l.trim_end_matches('\r').replace('\t', "    ");
        let bare = l.trim_start();
        if let Some(lang) = bare.strip_prefix("```") {
            block = if block.is_some() { None } else { Some(lang.trim().to_lowercase()) };
            continue;
        }
        let mut n = Line::default();
        if let Some(lang) = &block {
            n.block = true;
            let f = if lang == "diff" && l.starts_with('+') { PLUS } else if lang == "diff" && l.starts_with('-') { MINUS } else { CODE };
            n.parts.push((l.clone(), f));
            wrap(n, w, wide, &mut out);
            continue;
        }
        let deep = (l.len() - bare.len()) as i64;
        let heads = bare.bytes().take_while(|b| *b == b'#').count();
        let number = bare.split_once(". ").filter(|(n, _)| !n.is_empty() && n.len() < 4 && n.bytes().all(|b| b.is_ascii_digit()));
        if (1..=6).contains(&heads) && bare[heads..].starts_with(' ') {
            inline(bare[heads..].trim(), HEAD | BOLD, &mut n.parts);
        } else if let Some(r) = bare.strip_prefix("- ").or(bare.strip_prefix("* ")) {
            n.inward = deep + 2;
            inline(r, 0, &mut n.parts);
            let from = out.len();
            wrap(n, w, wide, &mut out);
            out[from].inward -= 2;
            out[from].parts.insert(0, ("• ".into(), WEAK));
            continue;
        } else if let Some((k, r)) = number {
            n.inward = deep + k.len() as i64 + 2;
            inline(r, 0, &mut n.parts);
            let from = out.len();
            wrap(n, w, wide, &mut out);
            out[from].inward = deep;
            out[from].parts.insert(0, (format!("{k}. "), WEAK));
            continue;
        } else {
            n.inward = deep.min(20);
            inline(bare, 0, &mut n.parts);
        }
        wrap(n, w, wide, &mut out);
    }
    out
}

thread_local!(static READY: std::cell::RefCell<HashMap<(u64, u64, u8), Rc<Vec<Line>>>> = Default::default());
/// The lines of a text for a width. The same text is read only once, for a long talk is drawn in every frame.
pub fn lines(t: &str, w: f64, how: u8, wide: &mut dyn FnMut(&str, u8) -> f64) -> Rc<Vec<Line>> {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    t.hash(&mut h);
    let key = (h.finish(), w.to_bits(), how);
    if let Some(v) = READY.with(|m| m.borrow().get(&key).cloned()) {
        return v;
    }
    let v = Rc::new(read(t, w, wide));
    READY.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 3000 {
            m.clear();
        }
        m.insert(key, v.clone());
    });
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_are_read() {
        let v = read("# Hi\n- **a** `b`\n12. long line here\n```diff\n+x\n```\nopen **mark", 10.0, &mut |t, _| t.chars().count() as f64);
        assert_eq!(v[0].parts, [("Hi".to_string(), HEAD | BOLD)]);
        assert_eq!(v[1].parts, [("• ".to_string(), WEAK), ("a".into(), BOLD), (" ".into(), 0), ("b".into(), CODE)]);
        assert_eq!((v[2].inward, v[3].inward, v[3].parts[0].0.as_str()), (0, 4, "line "));
        assert_eq!((v[5].block, v[5].parts[0].1), (true, PLUS));
        assert_eq!(v.last().unwrap().parts[0].0, "**mark");
    }
}
