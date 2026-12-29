//! Text patterns (regular expressions). Every place of the text is tried at most once for
//! every step of the pattern, so no pattern can take forever.

use crate::*;

#[derive(Debug)]
enum Node {
    Char(char),
    Any,
    Set(Vec<(char, char)>, bool),
    Start,
    End,
    Edge(bool),
    Group(Box<Node>, Option<usize>),
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    Rep(Box<Node>, usize, usize, bool),
}
enum Step {
    Char(char),
    Any,
    Set(Vec<(char, char)>, bool),
    Start,
    End,
    Edge(bool),
    Save(usize),
    /// The first place is tried first.
    Split(usize, usize),
    Go(usize),
    Done,
}
pub struct Pattern {
    steps: Vec<Step>,
    groups: usize,
    small: bool,
}
struct Reader {
    c: Vec<char>,
    i: usize,
    groups: usize,
    deep: usize,
}
type R<T> = Result<T, (usize, String)>;
const MANY: usize = usize::MAX;

fn class(c: char) -> Option<(Vec<(char, char)>, bool)> {
    Some((
        match c.to_ascii_lowercase() {
            'd' => vec![('0', '9')],
            'w' => vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_'), ('\u{aa}', '\u{2af}'), ('\u{370}', '\u{1fff}'), ('\u{3040}', '\u{d7ff}')],
            's' => vec![(' ', ' '), ('\t', '\r'), ('\u{a0}', '\u{a0}')],
            _ => return None,
        },
        c.is_ascii_uppercase(),
    ))
}

impl Reader {
    fn at(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        let y = self.at() == Some(c);
        self.i += y as usize;
        y
    }
    fn err<T>(&self, t: &str) -> R<T> {
        Err((self.i, t.into()))
    }
    fn alt(&mut self) -> R<Node> {
        self.deep += 1;
        if self.deep > 100 {
            return self.err("the pattern is nested too deeply");
        }
        let mut all = vec![];
        loop {
            let mut v = vec![];
            while self.at().is_some_and(|c| c != '|' && c != ')') {
                v.push(self.piece()?);
            }
            all.push(Node::Cat(v));
            if !self.eat('|') {
                break;
            }
        }
        self.deep -= 1;
        Ok(if all.len() == 1 { all.pop().unwrap() } else { Node::Alt(all) })
    }
    fn number(&mut self) -> Option<usize> {
        let a = self.i;
        while self.at().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        self.c[a..self.i].iter().collect::<String>().parse().ok()
    }
    fn piece(&mut self) -> R<Node> {
        let start = self.i;
        let n = self.atom()?;
        let (lo, hi) = match self.at() {
            Some('*') => (0, MANY),
            Some('+') => (1, MANY),
            Some('?') => (0, 1),
            Some('{') if self.c.get(self.i + 1).is_some_and(|c| c.is_ascii_digit()) => {
                self.i += 1;
                let lo = self.number().unwrap_or(MANY);
                let hi = if self.eat(',') { if self.at() == Some('}') { MANY } else { self.number().unwrap_or(0) } } else { lo };
                if self.at() != Some('}') {
                    return self.err("`{` needs numbers and `}`, like {2} or {1,3}");
                }
                if lo > 1000 || hi != MANY && (hi > 1000 || hi < lo) {
                    return self.err("a repeat goes from the smaller to the larger number, at most 1000");
                }
                (lo, hi)
            }
            _ => return Ok(n),
        };
        self.i += 1;
        if matches!(n, Node::Start | Node::End | Node::Edge(_)) {
            return Err((start, "this cannot be repeated".into()));
        }
        let lazy = self.eat('?');
        if matches!(self.at(), Some('*' | '+')) {
            return self.err("two repeats in a row; put the first into ( )");
        }
        Ok(Node::Rep(Box::new(n), lo, hi, lazy))
    }
    fn escape(&mut self) -> R<Node> {
        let Some(c) = self.at() else { return self.err("`\\` at the end") };
        self.i += 1;
        Ok(match c {
            'n' => Node::Char('\n'),
            't' => Node::Char('\t'),
            'r' => Node::Char('\r'),
            'b' => Node::Edge(true),
            'B' => Node::Edge(false),
            c if class(c).is_some() => {
                let (s, no) = class(c).unwrap();
                Node::Set(s, no)
            }
            c if c.is_ascii_alphanumeric() => {
                self.i -= 1;
                return self.err(&format!("unknown `\\{c}`; known: \\d \\w \\s \\b \\n \\t"));
            }
            c => Node::Char(c),
        })
    }
    fn atom(&mut self) -> R<Node> {
        let c = self.at().unwrap();
        self.i += 1;
        Ok(match c {
            '.' => Node::Any,
            '^' => Node::Start,
            '$' => Node::End,
            '*' | '+' | '?' => {
                self.i -= 1;
                return self.err(&format!("nothing to repeat before `{c}`; the letter itself is `\\{c}`"));
            }
            '\\' => self.escape()?,
            '(' => {
                let open = self.i - 1;
                let n = if self.eat('?') {
                    if !self.eat(':') {
                        return self.err("only (?: ) is known");
                    }
                    None
                } else {
                    self.groups += 1;
                    Some(self.groups)
                };
                let a = self.alt()?;
                if !self.eat(')') {
                    return Err((open, "`(` is not closed".into()));
                }
                Node::Group(Box::new(a), n)
            }
            '[' => {
                let open = self.i - 1;
                let not = self.eat('^');
                let mut v = vec![];
                let mut first = true;
                loop {
                    let Some(c) = self.at() else { return Err((open, "`[` is not closed".into())) };
                    self.i += 1;
                    if c == ']' && !first {
                        break;
                    }
                    first = false;
                    let mut one = |s: &mut Self, c: char| -> R<Option<char>> {
                        if c != '\\' {
                            return Ok(Some(c));
                        }
                        match s.escape()? {
                            Node::Char(c) => Ok(Some(c)),
                            Node::Set(x, false) => {
                                v.extend(x);
                                Ok(None)
                            }
                            _ => s.err("this does not work inside [ ]"),
                        }
                    };
                    let Some(a) = one(self, c)? else { continue };
                    if self.at() == Some('-') && self.c.get(self.i + 1).is_some_and(|c| *c != ']') {
                        self.i += 1;
                        let c = self.at().unwrap();
                        self.i += 1;
                        let Some(b) = one(self, c)? else { return self.err("a range needs two letters, like a-z") };
                        if b < a {
                            return self.err("a range goes from the smaller to the larger letter");
                        }
                        v.push((a, b));
                    } else {
                        v.push((a, a));
                    }
                }
                Node::Set(v, not)
            }
            c => Node::Char(c),
        })
    }
}

fn emit(n: &Node, s: &mut Vec<Step>) {
    if s.len() > 60_000 {
        return;
    }
    match n {
        Node::Char(c) => s.push(Step::Char(*c)),
        Node::Any => s.push(Step::Any),
        Node::Set(v, n) => s.push(Step::Set(v.clone(), *n)),
        Node::Start => s.push(Step::Start),
        Node::End => s.push(Step::End),
        Node::Edge(y) => s.push(Step::Edge(*y)),
        Node::Group(n, None) => emit(n, s),
        Node::Group(n, Some(i)) => {
            s.push(Step::Save(2 * i));
            emit(n, s);
            s.push(Step::Save(2 * i + 1));
        }
        Node::Cat(v) => v.iter().for_each(|n| emit(n, s)),
        Node::Alt(v) => {
            let mut ends = vec![];
            for (i, n) in v.iter().enumerate() {
                if i + 1 == v.len() {
                    emit(n, s);
                    break;
                }
                let at = s.len();
                s.push(Step::Done);
                emit(n, s);
                ends.push(s.len());
                s.push(Step::Done);
                s[at] = Step::Split(at + 1, s.len());
            }
            let z = s.len();
            ends.into_iter().for_each(|e| s[e] = Step::Go(z));
        }
        Node::Rep(n, lo, hi, lazy) => {
            let split = |a, b| if *lazy { Step::Split(b, a) } else { Step::Split(a, b) };
            (0..*lo).for_each(|_| emit(n, s));
            if *hi == MANY {
                let at = s.len();
                s.push(Step::Done);
                emit(n, s);
                s.push(Step::Go(at));
                s[at] = split(at + 1, s.len());
            } else {
                let mut open = vec![];
                for _ in *lo..*hi {
                    open.push(s.len());
                    s.push(Step::Done);
                    emit(n, s);
                }
                let z = s.len();
                open.into_iter().for_each(|o| s[o] = split(o + 1, z));
            }
        }
    }
}

/// What the search keeps between two finds.
#[derive(Default)]
struct Seen {
    bits: Vec<u64>,
    used: Vec<usize>,
}

impl Pattern {
    pub fn new(p: &str) -> R<Pattern> {
        let small = p.starts_with("(?i)");
        let c: Vec<char> = p.chars().collect();
        let mut r = Reader { i: if small { 4 } else { 0 }, c, groups: 0, deep: 0 };
        let n = r.alt()?;
        if r.i < r.c.len() {
            return r.err("`)` without `(`; the letter itself is `\\)`");
        }
        let mut steps = vec![];
        emit(&n, &mut steps);
        if steps.len() > 60_000 {
            return Err((0, "the pattern is too large".into()));
        }
        steps.push(Step::Done);
        Ok(Pattern { steps, groups: r.groups + 1, small })
    }

    fn fits(&self, c: char, s: &Step) -> bool {
        let one = |c: char| match s {
            Step::Char(x) => *x == c,
            Step::Set(v, not) => v.iter().any(|r| r.0 <= c && c <= r.1) != *not,
            _ => c != '\n',
        };
        if !self.small {
            return one(c);
        }
        let (l, u) = (c.to_lowercase().next().unwrap_or(c), c.to_uppercase().next().unwrap_or(c));
        if matches!(s, Step::Set(_, true)) { one(l) && one(u) } else { one(l) || one(u) }
    }

    /// The first match at or after `from`: places where the whole and the groups start and end.
    fn find(&self, t: &[char], from: usize, whole: bool, seen: &mut Seen) -> Option<Vec<usize>> {
        let word = |i: usize| t.get(i).is_some_and(|c| c.is_alphanumeric() || *c == '_');
        let wide = t.len() + 1;
        seen.bits.resize((self.steps.len() * wide).div_ceil(64), 0);
        let mut found = None;
        // A step to try, or a value to put back when the way did not work.
        enum Job {
            Try(usize, usize),
            Back(usize, usize),
        }
        let mut save = vec![MANY; self.groups * 2];
        let mut jobs = vec![];
        'all: for start in from..=t.len() {
            jobs.push(Job::Try(0, start));
            while let Some(j) = jobs.pop() {
                let (mut at, mut i) = match j {
                    Job::Back(n, v) => {
                        save[n] = v;
                        continue;
                    }
                    Job::Try(at, i) => (at, i),
                };
                loop {
                    let b = at * wide + i;
                    if seen.bits[b / 64] >> (b % 64) & 1 != 0 {
                        break;
                    }
                    if seen.bits[b / 64] == 0 {
                        seen.used.push(b / 64);
                    }
                    seen.bits[b / 64] |= 1 << (b % 64);
                    match &self.steps[at] {
                        Step::Done if whole && i < t.len() => break,
                        Step::Done => {
                            (save[0], save[1]) = (start, i);
                            found = Some(save);
                            break 'all;
                        }
                        Step::Go(to) => {
                            at = *to;
                            continue;
                        }
                        Step::Split(a, b) => {
                            jobs.push(Job::Try(*b, i));
                            at = *a;
                            continue;
                        }
                        Step::Save(n) => {
                            jobs.push(Job::Back(*n, save[*n]));
                            save[*n] = i;
                        }
                        Step::Start if i == 0 => {}
                        Step::End if i == t.len() => {}
                        Step::Edge(y) if (i > 0 && word(i - 1)) != word(i) => {
                            if !*y {
                                break;
                            }
                        }
                        Step::Edge(false) => {}
                        s @ (Step::Char(_) | Step::Any | Step::Set(..)) if i < t.len() && self.fits(t[i], s) => i += 1,
                        _ => break,
                    }
                    at += 1;
                }
            }
            if whole {
                break;
            }
        }
        seen.used.drain(..).for_each(|w| seen.bits[w] = 0);
        found
    }

    fn all(&self, t: &[char]) -> Vec<Vec<usize>> {
        let (mut v, mut from, mut seen) = (vec![], 0, Seen::default());
        while from <= t.len()
            && let Some(m) = self.find(t, from, false, &mut seen)
        {
            from = if m[1] == m[0] { m[1] + 1 } else { m[1] };
            v.push(m);
        }
        v
    }
}

thread_local!(static LAST: std::cell::RefCell<Vec<(String, std::rc::Rc<Pattern>)>> = const { std::cell::RefCell::new(vec![]) });
fn pattern(p: P, pos: i64) -> std::rc::Rc<Pattern> {
    let p = unsafe { st(p) };
    LAST.with_borrow_mut(|v| {
        if let Some(x) = v.iter().find(|x| x.0 == p) {
            return x.1.clone();
        }
        match Pattern::new(p) {
            Ok(x) => {
                if v.len() > 15 {
                    v.remove(0);
                }
                v.push((p.into(), std::rc::Rc::new(x)));
                v.last().unwrap().1.clone()
            }
            Err((i, e)) => fail("R09", pos, &format!("bad pattern at letter {}: {e}", i + 1)),
        }
    })
}
fn part(t: &[char], m: &[usize], g: usize) -> String {
    if m[2 * g] == MANY || m[2 * g + 1] == MANY { String::new() } else { t[m[2 * g]..m[2 * g + 1]].iter().collect() }
}

pub extern "C" fn str_fits(t: P, p: P, pos: i64) -> i64 {
    let (p, t) = (pattern(p, pos), unsafe { st(t) }.chars().collect::<Vec<_>>());
    p.find(&t, 0, true, &mut Seen::default()).is_some() as i64
}
pub extern "C" fn str_groups(t: P, p: P, pos: i64) -> P {
    let (p, t) = (pattern(p, pos), unsafe { st(t) }.chars().collect::<Vec<_>>());
    p.find(&t, 0, false, &mut Seen::default()).map_or(std::ptr::null_mut(), |m| {
        let v: Vec<String> = (0..p.groups).map(|g| part(&t, &m, g)).collect();
        str_list(v.iter().map(|s| s.as_str()))
    })
}
pub extern "C" fn str_find_all(t: P, p: P, pos: i64) -> P {
    let (p, t) = (pattern(p, pos), unsafe { st(t) }.chars().collect::<Vec<_>>());
    let v: Vec<String> = p.all(&t).iter().map(|m| part(&t, m, 0)).collect();
    str_list(v.iter().map(|s| s.as_str()))
}
/// `$1` in the new text is the first group.
pub extern "C" fn str_replace_all(t: P, p: P, new: P, pos: i64) -> P {
    let (p, t) = (pattern(p, pos), unsafe { st(t) }.chars().collect::<Vec<_>>());
    let new: Vec<char> = unsafe { st(new) }.chars().collect();
    let (mut o, mut at) = (String::new(), 0);
    for m in p.all(&t) {
        o.extend(&t[at..m[0]]);
        at = m[1];
        let mut i = 0;
        while i < new.len() {
            let g = new.get(i + 1).and_then(|c| c.to_digit(10)).map(|g| g as usize);
            if let ('$', Some(g)) = (new[i], g.filter(|g| *g < p.groups)) {
                o += &part(&t, &m, g);
                i += 2;
            } else {
                o.push(new[i]);
                i += 1;
            }
        }
    }
    o.extend(&t[at..]);
    mk_str(&o)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(p: &str, t: &str) -> Vec<String> {
        let t: Vec<char> = t.chars().collect();
        Pattern::new(p).unwrap().all(&t).iter().map(|m| part(&t, m, 0)).collect()
    }
    #[test]
    fn patterns_find_text() {
        assert_eq!(all(r"\d+", "a1 22 b333"), ["1", "22", "333"]);
        assert_eq!(all(r"\b\w{3}\b", "ala ma kot żuk"), ["ala", "kot", "żuk"]);
        assert_eq!(all("a|ab|c", "abc"), ["a", "c"]);
        assert_eq!(all("<.+?>", "<b>x</b>"), ["<b>", "</b>"]);
        assert_eq!(all("(?i)kot", "Kot KOT kit"), ["Kot", "KOT"]);
        assert_eq!(all("[^a-c]+", "abxyc]"), ["xy", "]"]);
        assert_eq!(all("x*", "axx"), ["", "xx", ""]);
        assert_eq!(all("^a|b$", "aab"), ["a", "b"]);
        let slow = "a".repeat(3000);
        assert!(all("(a*)*b", &slow).is_empty());
        for bad in ["(", "[a", "*", "a{2", r"\q", "a)", "a**"] {
            assert!(Pattern::new(bad).is_err(), "{bad}");
        }
    }
}
