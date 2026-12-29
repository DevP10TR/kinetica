//! A text in a code field: its lines, the cursor, what can be undone, what was found.

use super::colors;

pub type At = (usize, usize);

struct Step {
    at: At,
    del: String,
    ins: String,
    cur: At,
    anchor: At,
    /// Letters typed one after another are undone together.
    typed: bool,
}
#[derive(Default)]
pub struct Find {
    pub text: String,
    pub with: String,
    /// The keys go to: 0 the text, 1 what comes in its place.
    pub field: usize,
    pub replace: bool,
    pub hits: Vec<(usize, usize, usize)>,
    of: (String, u64),
}
#[derive(Default)]
pub struct Code {
    pub src: String,
    pub lines: Vec<String>,
    crlf: bool,
    pub cur: At,
    pub anchor: At,
    want: usize,
    pub top: i64,
    pub left: i64,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// What is open at the end of each line, as far as it is known.
    states: Vec<u8>,
    version: u64,
    pub find: Option<Find>,
    pub marks: Vec<(usize, String)>,
    pub given: Vec<String>,
    /// The suggestions are shown, and the chosen one.
    pub pop: bool,
    pub all: bool,
    pub pick: usize,
    pub drag: bool,
    pub click: (f64, At, u32),
    pub follow: bool,
    /// The program works with clicks on the numbers of lines, and the last one, from 1.
    pub edge_used: bool,
    pub edge: i64,
    /// The program itself put something in.
    pub changed: bool,
}
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn byte(l: &str, col: usize) -> usize {
    l.char_indices().nth(col).map_or(l.len(), |x| x.0)
}
fn len(l: &str) -> usize {
    l.chars().count()
}

impl Code {
    /// The text of the program; the same text as before changes nothing.
    pub fn set(&mut self, t: &str) {
        if t == self.src && !self.lines.is_empty() {
            return;
        }
        self.src = t.into();
        self.crlf = t.contains("\r\n");
        self.lines = t.split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect();
        self.undo.clear();
        self.redo.clear();
        self.states.clear();
        self.version += 1;
        (self.cur, self.anchor) = (self.fix(self.cur), self.fix(self.anchor));
    }
    pub fn fix(&self, (l, c): At) -> At {
        let l = l.min(self.lines.len().max(1) - 1);
        (l, c.min(len(self.lines.get(l).map_or("", |x| x))))
    }
    fn long(&self, l: usize) -> usize {
        len(&self.lines[l])
    }
    pub fn range(&self) -> (At, At) {
        (self.cur.min(self.anchor), self.cur.max(self.anchor))
    }
    pub fn between(&self, a: At, b: At) -> String {
        let l = &self.lines;
        if a.0 == b.0 {
            return l[a.0][byte(&l[a.0], a.1)..byte(&l[a.0], b.1)].into();
        }
        let mut s = l[a.0][byte(&l[a.0], a.1)..].to_string();
        for m in &l[a.0 + 1..b.0] {
            s.push('\n');
            s += m;
        }
        s.push('\n');
        s + &l[b.0][..byte(&l[b.0], b.1)]
    }
    /// The only place that changes the lines. Gives the end of the new text.
    fn put(&mut self, a: At, b: At, t: &str) -> At {
        let head = self.lines[a.0][..byte(&self.lines[a.0], a.1)].to_string();
        let tail = self.lines[b.0][byte(&self.lines[b.0], b.1)..].to_string();
        let mut new: Vec<String> = t.split('\n').map(|s| s.to_string()).collect();
        let end = (a.0 + new.len() - 1, len(new.last().unwrap()) + if new.len() == 1 { a.1 } else { 0 });
        new[0].insert_str(0, &head);
        *new.last_mut().unwrap() += &tail;
        self.lines.splice(a.0..=b.0, new);
        self.states.truncate(a.0);
        self.version += 1;
        end
    }
    fn change(&mut self, a: At, b: At, t: &str, typed: bool) {
        let del = self.between(a, b);
        if del.is_empty() && t.is_empty() {
            return;
        }
        let end = self.put(a, b, t);
        let join = typed && del.is_empty() && !t.contains([' ', '\n']) && self.undo.last().is_some_and(|s| s.typed && s.del.is_empty() && s.at.0 == a.0 && s.at.1 + len(&s.ins) == a.1);
        if join {
            self.undo.last_mut().unwrap().ins += t;
        } else {
            self.undo.push(Step { at: a, del, ins: t.into(), cur: self.cur, anchor: self.anchor, typed });
        }
        self.redo.clear();
        self.go(end, false);
    }
    fn go(&mut self, to: At, keep: bool) {
        self.cur = self.fix(to);
        self.want = self.cur.1;
        if !keep {
            self.anchor = self.cur;
        }
        self.follow = true;
    }
    pub fn jump(&mut self, to: At) {
        self.go(to, false);
        self.top = self.cur.0 as i64 - 8;
    }
    /// Text in the place of what is selected.
    pub fn insert(&mut self, t: &str, typed: bool) {
        let (a, b) = self.range();
        self.change(a, b, &t.replace("\r\n", "\n"), typed);
    }
    fn end(t: &str, at: At) -> At {
        let n = t.matches('\n').count();
        (at.0 + n, len(t.rsplit('\n').next().unwrap()) + if n == 0 { at.1 } else { 0 })
    }
    fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.put(s.at, Self::end(&s.ins, s.at), &s.del);
            (self.cur, self.anchor) = (s.cur, s.anchor);
            self.follow = true;
            self.redo.push(s);
        }
    }
    fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            let e = self.put(s.at, Self::end(&s.del, s.at), &s.ins);
            self.go(e, false);
            self.undo.push(s);
        }
    }
    fn left(&self) -> At {
        let (l, c) = self.cur;
        if c > 0 { (l, c - 1) } else if l > 0 { (l - 1, self.long(l - 1)) } else { (0, 0) }
    }
    fn right(&self) -> At {
        let (l, c) = self.cur;
        if c < self.long(l) { (l, c + 1) } else if l + 1 < self.lines.len() { (l + 1, 0) } else { (l, c) }
    }
    fn word_left(&self) -> At {
        let (l, mut c) = self.cur;
        if c == 0 {
            return self.left();
        }
        let t: Vec<char> = self.lines[l].chars().collect();
        while c > 0 && t[c - 1] == ' ' {
            c -= 1;
        }
        if c > 0 {
            let w = word(t[c - 1]);
            while c > 0 && t[c - 1] != ' ' && word(t[c - 1]) == w {
                c -= 1;
            }
        }
        (l, c)
    }
    fn word_right(&self) -> At {
        let (l, mut c) = self.cur;
        let t: Vec<char> = self.lines[l].chars().collect();
        if c == t.len() {
            return self.right();
        }
        let w = word(t[c]);
        while c < t.len() && t[c] != ' ' && word(t[c]) == w {
            c += 1;
        }
        while c < t.len() && t[c] == ' ' {
            c += 1;
        }
        (l, c)
    }
    pub fn select_word(&mut self, (l, c): At) {
        let t: Vec<char> = self.lines[l].chars().collect();
        let (mut a, mut b) = (c.min(t.len()), c.min(t.len()));
        while a > 0 && word(t[a - 1]) {
            a -= 1;
        }
        while b < t.len() && word(t[b]) {
            b += 1;
        }
        (self.anchor, self.cur) = ((l, a), (l, b));
    }
    pub fn select_line(&mut self, l: usize) {
        self.anchor = (l, 0);
        self.cur = if l + 1 < self.lines.len() { (l + 1, 0) } else { (l, self.long(l)) };
    }
    /// The part of a word before the cursor.
    pub fn before(&self) -> String {
        let l = &self.lines[self.cur.0];
        let t = &l[..byte(l, self.cur.1)];
        t[t.rfind(|c| !word(c)).map_or(0, |i| i + t[i..].chars().next().unwrap().len_utf8())..].into()
    }
    /// What can end the word before the cursor.
    pub fn fitting(&self, lang: &str) -> Vec<String> {
        let w = self.before().to_lowercase();
        let own: Vec<String>;
        let from = if self.all {
            let mut v: Vec<&str> = colors::words(lang);
            v.extend(self.lines.iter().flat_map(|l| l.split(|c| !word(c))).filter(|x| x.len() > 2 && !x.as_bytes()[0].is_ascii_digit()));
            v.sort();
            v.dedup();
            own = self.given.iter().cloned().chain(v.into_iter().map(String::from)).collect();
            &own
        } else {
            &self.given
        };
        let mut v: Vec<(bool, &String)> = from.iter().filter_map(|t| {
            let name = t.split("  ").next().unwrap().to_lowercase();
            (name.contains(&w) && (name != w || t.contains("  "))).then_some((!name.starts_with(&w), t))
        }).collect();
        v.sort_by_key(|x| x.0);
        v.into_iter().take(50).map(|x| x.1.clone()).collect()
    }
    fn accept(&mut self, t: &str) {
        let n = len(&self.before());
        let (l, c) = self.cur;
        self.change((l, c - n), (l, c), t.split("  ").next().unwrap(), false);
        self.pop = false;
    }
    fn rows(&self) -> (usize, usize) {
        let (a, b) = self.range();
        // A line of which nothing is selected does not count.
        (a.0, if b.0 > a.0 && b.1 == 0 { b.0 - 1 } else { b.0 })
    }
    /// Changes whole lines, and keeps them selected.
    fn each_line(&mut self, f: impl Fn(&str) -> String) {
        let (a, b) = self.rows();
        let (cur, anchor) = (self.cur, self.anchor);
        let old: Vec<String> = self.lines[a..=b].to_vec();
        let new: Vec<String> = old.iter().map(|l| f(l)).collect();
        self.change((a, 0), (b, self.long(b)), &new.join("\n"), false);
        let moved = |(l, c): At| {
            if l < a || l > b { (l, c) } else { (l, (c as i64 + len(&new[l - a]) as i64 - len(&old[l - a]) as i64).max(0) as usize) }
        };
        (self.cur, self.anchor) = (self.fix(moved(cur)), self.fix(moved(anchor)));
    }
    fn move_lines(&mut self, down: bool) {
        let (a, b) = self.rows();
        let (cur, anchor) = (self.cur, self.anchor);
        if if down { b + 1 >= self.lines.len() } else { a == 0 } {
            return;
        }
        let own = self.lines[a..=b].join("\n");
        if down {
            let t = format!("{}\n{own}", self.lines[b + 1]);
            self.change((a, 0), (b + 1, self.long(b + 1)), &t, false);
            (self.cur, self.anchor) = (self.fix((cur.0 + 1, cur.1)), self.fix((anchor.0 + 1, anchor.1)));
        } else {
            let t = format!("{own}\n{}", self.lines[a - 1]);
            self.change((a - 1, 0), (b, self.long(b)), &t, false);
            (self.cur, self.anchor) = ((cur.0 - 1, cur.1), (anchor.0 - 1, anchor.1));
        }
    }
    fn enter(&mut self, lang: &str) {
        let l = &self.lines[self.range().0.0];
        let before: String = l.chars().take(self.range().0.1).collect();
        let mut t: String = before.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        let last = before.trim_end();
        let opens = if lang.ends_with("kin") {
            let first = last.trim_start().split(' ').next().unwrap_or("");
            ["start", "to", "if", "else", "while", "each", "repeat", "match", "thing", "kind", "test"].contains(&first)
        } else {
            colors::lang(lang).is_some_and(|g| last.ends_with(|c| g.opens.contains(c)))
        };
        if opens {
            t += "    ";
        }
        self.insert(&format!("\n{t}"), false);
    }
    fn hits(&mut self) {
        let Some(f) = &mut self.find else { return };
        if f.of == (f.text.clone(), self.version) {
            return;
        }
        f.of = (f.text.clone(), self.version);
        f.hits.clear();
        let want: Vec<char> = f.text.to_lowercase().chars().collect();
        if want.is_empty() {
            return;
        }
        for (n, l) in self.lines.iter().enumerate() {
            // One letter stays one letter, so that columns fit.
            let t: Vec<char> = l.chars().map(|c| c.to_lowercase().next().unwrap()).collect();
            let mut i = 0;
            while i + want.len() <= t.len() {
                if t[i..].starts_with(&want) {
                    f.hits.push((n, i, want.len()));
                    i += want.len();
                } else {
                    i += 1;
                }
            }
        }
    }
    fn seek(&mut self, back: bool, here: bool) {
        self.hits();
        let Some(f) = &self.find else { return };
        let (a, b) = self.range();
        let hit = if back {
            f.hits.iter().rev().find(|h| (h.0, h.1) < a).or(f.hits.last())
        } else {
            f.hits.iter().find(|h| (h.0, h.1) >= if here { a } else { b }).or(f.hits.first())
        };
        if let Some(h) = hit.copied() {
            (self.anchor, self.cur) = ((h.0, h.1), (h.0, h.1 + h.2));
            self.follow = true;
        }
    }
    /// Which hit is selected, from 1.
    pub fn hit_at(&self) -> usize {
        let a = self.range().0;
        self.find.as_ref().and_then(|f| f.hits.iter().position(|h| (h.0, h.1) == a)).map_or(0, |i| i + 1)
    }
    fn find_key(&mut self, k: &str) -> bool {
        let Some(f) = &mut self.find else { return false };
        let field = if f.field == 1 { &mut f.with } else { &mut f.text };
        match k {
            "esc" => self.find = None,
            "tab" | "shift+tab" => {
                f.replace = true;
                f.field = 1 - f.field;
            }
            "backspace" => {
                field.pop();
                if f.field == 0 {
                    self.seek(false, true);
                }
            }
            "ctrl+backspace" => field.clear(),
            "ctrl+v" => *field += crate::window::clipboard_paste().lines().next().unwrap_or(""),
            "enter" if f.field == 1 => {
                let (with, hits) = (f.with.clone(), f.hits.clone());
                let (a, b) = self.range();
                if hits.contains(&(a.0, a.1, b.1.wrapping_sub(a.1))) && a.0 == b.0 {
                    self.change(a, b, &with, false);
                }
                self.seek(false, true);
            }
            "ctrl+enter" | "alt+enter" => {
                let (with, hits) = (f.with.clone(), f.hits.clone());
                if let (Some(a), Some(b)) = (hits.first(), hits.last()) {
                    // One step to undo for all of them.
                    let mut rows: Vec<Vec<char>> = self.lines[a.0..=b.0].iter().map(|l| l.chars().collect()).collect();
                    for h in hits.iter().rev() {
                        rows[h.0 - a.0].splice(h.1..h.1 + h.2, with.chars());
                    }
                    let t = rows.iter().map(|r| r.iter().collect::<String>()).collect::<Vec<_>>().join("\n");
                    self.change((a.0, 0), (b.0, self.long(b.0)), &t, false);
                }
            }
            "enter" | "down" | "f3" => self.seek(false, false),
            "shift+enter" | "up" | "shift+f3" => self.seek(true, false),
            k if k.chars().count() == 1 => {
                *field += k;
                if f.field == 0 {
                    self.seek(false, true);
                }
            }
            _ => return false,
        }
        true
    }
    /// Does what a key says; false if it has no meaning here.
    pub fn key(&mut self, k: &str, lang: &str, page: usize) -> bool {
        if self.find_key(k) {
            return true;
        }
        let pop = self.pop.then(|| self.fitting(lang)).filter(|v| !v.is_empty());
        if let Some(v) = &pop {
            let n = v.len();
            self.pick = self.pick.min(n - 1);
            match k {
                "down" => self.pick = (self.pick + 1) % n,
                "up" => self.pick = (self.pick + n - 1) % n,
                "enter" | "tab" => self.accept(&v[self.pick]),
                "esc" => self.pop = false,
                _ => self.pick = 0,
            }
            if ["down", "up", "enter", "tab", "esc"].contains(&k) {
                return true;
            }
        }
        let shift = k.contains("shift+");
        let (a, b) = self.range();
        let some = a != b;
        let was = self.pop;
        self.pop = false;
        match k.replace("shift+", "").as_str() {
            "left" if some && !shift => self.go(a, false),
            "right" if some && !shift => self.go(b, false),
            "left" => self.go(self.left(), shift),
            "right" => self.go(self.right(), shift),
            "ctrl+left" => self.go(self.word_left(), shift),
            "ctrl+right" => self.go(self.word_right(), shift),
            m @ ("up" | "down" | "pageup" | "pagedown") => {
                let by = if m.starts_with("page") { page.max(2) - 1 } else { 1 };
                let (l, want) = (self.cur.0, self.want);
                if m == "up" && l == 0 {
                    self.go((0, 0), shift);
                } else if m == "down" && l + 1 == self.lines.len() {
                    self.go((l, usize::MAX), shift);
                } else {
                    self.go((if m.ends_with("up") { l.saturating_sub(by) } else { l + by }, want), shift);
                    self.want = want;
                }
            }
            "home" => {
                // First to the first letter, then to the edge.
                let inward = self.lines[self.cur.0].chars().take_while(|c| *c == ' ').count();
                self.go((self.cur.0, if self.cur.1 == inward { 0 } else { inward }), shift);
            }
            "end" => self.go((self.cur.0, usize::MAX), shift),
            "ctrl+home" => self.go((0, 0), shift),
            "ctrl+end" => self.go((usize::MAX, usize::MAX), shift),
            "ctrl+a" => {
                self.anchor = (0, 0);
                self.cur = self.fix((usize::MAX, usize::MAX));
            }
            "ctrl+l" => self.select_line(self.cur.0),
            m @ ("ctrl+c" | "ctrl+x") => {
                if !some {
                    self.select_line(self.cur.0);
                }
                let (x, y) = self.range();
                crate::window::clipboard_copy(&self.between(x, y));
                if m == "ctrl+x" {
                    self.insert("", false);
                } else if !some {
                    (self.cur, self.anchor) = (a, a);
                }
            }
            "ctrl+v" => self.insert(&crate::window::clipboard_paste(), false),
            "ctrl+z" if !shift => self.undo(),
            "ctrl+y" | "ctrl+z" => self.redo(),
            "ctrl+f" | "ctrl+h" => {
                let t = if a.0 == b.0 { self.between(a, b) } else { String::new() };
                let mut f = self.find.take().unwrap_or_default();
                if !t.is_empty() {
                    f.text = t;
                }
                f.replace |= k == "ctrl+h";
                f.field = 0;
                self.find = Some(f);
                self.hits();
            }
            "f3" => self.seek(shift, false),
            "backspace" => {
                let from = if some { a } else {
                    // In front of a line it takes one step inward away.
                    let (l, c) = self.cur;
                    let inward = c > 0 && self.lines[l].chars().take(c).all(|x| x == ' ');
                    if inward { (l, (c - 1) / 4 * 4) } else { self.left() }
                };
                self.change(from, b, "", false);
                self.pop = was && !some;
            }
            "delete" => self.change(a, if some { b } else { self.right() }, "", false),
            "ctrl+backspace" | "ctrl+w" => self.change(if some { a } else { self.word_left() }, b, "", false),
            "ctrl+delete" => self.change(a, if some { b } else { self.word_right() }, "", false),
            "tab" if shift => self.each_line(|l| l[l.len() - l.trim_start_matches(' ').len().max(l.len().saturating_sub(4))..].into()),
            "tab" if a.0 != b.0 => self.each_line(|l| if l.is_empty() { String::new() } else { format!("    {l}") }),
            "tab" => self.insert(&" ".repeat(4 - a.1 % 4), false),
            "enter" => self.enter(lang),
            "alt+up" => self.move_lines(false),
            "alt+down" => self.move_lines(true),
            "ctrl+d" => {
                let (x, y) = self.rows();
                let (cur, n) = (self.cur, y - x + 1);
                let t = self.lines[x..=y].join("\n");
                self.change((y, self.long(y)), (y, self.long(y)), &format!("\n{t}"), false);
                self.go((cur.0 + n, cur.1), false);
            }
            "ctrl+/" | "ctrl+7" | "ctrl+_" => {
                let mark = colors::note(lang);
                let (x, y) = self.rows();
                let all = self.lines[x..=y].iter().filter(|l| !l.trim().is_empty()).all(|l| l.trim_start().starts_with(mark));
                self.each_line(|l| {
                    let n = l.len() - l.trim_start().len();
                    if l.trim().is_empty() {
                        l.into()
                    } else if all {
                        let r = &l[n + mark.len()..];
                        format!("{}{}", &l[..n], r.strip_prefix(' ').unwrap_or(r))
                    } else {
                        format!("{}{mark} {}", &l[..n], &l[n..])
                    }
                });
            }
            "ctrl+ " | "ctrl+space" => (self.pop, self.all, self.pick) = (true, true, 0),
            _ if k.chars().count() == 1 && !k.starts_with(|c: char| c.is_control()) => {
                self.insert(k, true);
                let w = word(k.chars().next().unwrap());
                self.all &= was;
                self.pop = (w || k == ".") && (was || !self.given.is_empty());
            }
            _ => {
                self.pop = was;
                return false;
            }
        }
        true
    }
    /// The text again, if it changed.
    pub fn save(&mut self, before: u64) -> bool {
        self.hits();
        if self.version != before {
            self.src = self.lines.join(if self.crlf { "\r\n" } else { "\n" });
        }
        self.version != before
    }
    pub fn version(&self) -> u64 {
        self.version
    }
    /// The kinds of the letters of a line.
    pub fn colors(&mut self, n: usize, lang: &str) -> Vec<u8> {
        while self.states.len() < n {
            let i = self.states.len();
            let l: Vec<char> = self.lines[i].chars().collect();
            let open = if i == 0 { 0 } else { self.states[i - 1] };
            self.states.push(colors::line(&l, open, lang).1);
        }
        let l: Vec<char> = self.lines[n].chars().collect();
        colors::line(&l, if n == 0 { 0 } else { self.states[n - 1] }, lang).0
    }
    /// The bracket at the cursor and the one that belongs to it, if both are near.
    pub fn pair(&self) -> Option<(At, At)> {
        const P: &str = "()[]{}";
        let l: Vec<char> = self.lines[self.cur.0].chars().collect();
        let at = [Some(self.cur.1), self.cur.1.checked_sub(1)].into_iter().flatten().find(|c| l.get(*c).is_some_and(|c| P.contains(*c)))?;
        let i = P.find(l[at])?;
        let (own, other) = (l[at], P.as_bytes()[i ^ 1] as char);
        let (mut deep, mut y, mut x) = (0, self.cur.0 as i64, at as i64);
        let step = if i % 2 == 0 { 1 } else { -1 };
        let mut now = l;
        for _ in 0..20_000 {
            if let Some(c) = usize::try_from(x).ok().and_then(|x| now.get(x)) {
                deep += (*c == own) as i32 - (*c == other) as i32;
                if deep == 0 {
                    return Some(((self.cur.0, at), (y as usize, x as usize)));
                }
                x += step;
            } else {
                y += step;
                now = self.lines.get(usize::try_from(y).ok()?)?.chars().collect();
                x = if step > 0 { 0 } else { now.len() as i64 - 1 };
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn keys(c: &mut Code, k: &str) {
        for k in k.split(' ') {
            assert!(c.key(k, "a.kin", 10), "{k}");
        }
    }
    #[test]
    fn code_is_edited() {
        let mut c = Code::default();
        c.set("start\r\nsay 1");
        keys(&mut c, "end enter a b c");
        assert!(c.save(0));
        assert_eq!(c.src, "start\r\n    abc\r\nsay 1");
        keys(&mut c, "ctrl+z");
        assert_eq!(c.lines, ["start", "    ", "say 1"]);
        keys(&mut c, "ctrl+z ctrl+y ctrl+y home shift+end ctrl+d ctrl+a tab ctrl+/");
        assert_eq!(c.lines, ["    # start", "        # abc", "        # abc", "    # say 1"]);
        keys(&mut c, "ctrl+/ shift+tab ctrl+home alt+down ctrl+z");
        assert_eq!(c.lines, ["start", "    abc", "    abc", "say 1"]);
        // Finds without regard to the size of letters, and changes all in one step.
        keys(&mut c, "ctrl+h A B tab x ctrl+enter esc");
        assert_eq!(c.lines, ["start", "    xc", "    xc", "say 1"]);
        keys(&mut c, "ctrl+z ctrl+end ctrl+backspace backspace");
        assert_eq!(c.lines[3], "say");
        c.given = vec!["sayings  a detail".into()];
        keys(&mut c, "i enter");
        assert_eq!((c.lines[3].as_str(), c.cur), ("sayings", (3, 7)));
        c.set("a(b\n[c)]d)");
        c.jump((0, 1));
        assert_eq!(c.pair(), Some(((0, 1), (1, 2))));
        assert_eq!(c.colors(0, "x.py"), [0, 5, 5].map(|_| 0).iter().enumerate().map(|(i, _)| if i == 0 { 5 } else { 0 }).collect::<Vec<u8>>());
    }
}
