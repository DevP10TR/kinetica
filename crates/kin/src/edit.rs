//! Typing a line in the shell: moving, history with up and down, names with tab.

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, poll, read};
use crossterm::{cursor, queue, style::Print, terminal};
use std::io::{Write, stdout};
use unicode_width::UnicodeWidthChar;

#[derive(Default)]
pub struct Editor {
    past: Vec<String>,
}

pub enum Entry {
    Line(String),
    /// ctrl+c: forget what was typed.
    Stop,
    End,
}

/// Row and column after some text, on a screen that is `w` cells wide.
fn place(t: impl Iterator<Item = char>, w: usize) -> (usize, usize) {
    let (mut row, mut col) = (0, 0);
    for c in t {
        let n = c.width().unwrap_or(0);
        if col + n > w {
            (row, col) = (row + 1, 0);
        }
        col += n;
        if col == w {
            (row, col) = (row + 1, 0);
        }
    }
    (row, col)
}

/// Raw mode ends also when something goes wrong in between.
struct Raw;
impl Drop for Raw {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

impl Editor {
    /// `names` gives what a started word can become, with the place where the word starts.
    /// `place` is the folder, in gray before the prompt.
    /// `below` gives lines under the prompt; they change while we wait for a key.
    pub fn line(&mut self, below: &dyn Fn(usize) -> Vec<String>, place_: &str, prompt: &str, color: &str, names: &dyn Fn(&str) -> (usize, Vec<String>)) -> Entry {
        if terminal::enable_raw_mode().is_err() {
            return Entry::End;
        }
        let _raw = Raw;
        let mut t: Vec<char> = vec![];
        let mut at = 0;
        let mut hist = self.past.len();
        let mut draft = vec![];
        // Row of the cursor, counted from the prompt.
        let mut row = 0;
        // While tab goes through the names: where they start, all of them, the current one.
        let mut tab: Option<(usize, Vec<String>, usize, Vec<char>)> = None;
        // A key that was read while a pasted text was taken in one go.
        let mut next = None;
        let mut out = stdout();
        // Tells an editor around us if a command can be sent: 133;A for an empty line, 133;C for none.
        let mut empty = None;
        loop {
            let w = terminal::size().map_or(80, |s| s.0.max(2)) as usize;
            let _ = queue!(out, cursor::Hide);
            if row > 0 {
                let _ = queue!(out, cursor::MoveUp(row as u16));
            }
            let text: String = t.iter().collect();
            let _ = queue!(out, Print("\r"), terminal::Clear(terminal::ClearType::FromCursorDown), Print("\x1b[90m"), Print(place_), Print(color), Print(prompt), Print("\x1b[0m"), Print(&text));
            let end = place(place_.chars().chain(prompt.chars()).chain(t.iter().copied()), w);
            // At the very edge the terminal waits with the next row.
            if end.1 == 0 && end.0 > 0 {
                let _ = queue!(out, Print("\r\n"));
            }
            let under = below(w);
            for l in &under {
                let _ = queue!(out, Print("\r\n"), Print(l));
            }
            let (r, c) = place(place_.chars().chain(prompt.chars()).chain(t[..at].iter().copied()), w);
            if end.0 + under.len() > r {
                let _ = queue!(out, cursor::MoveUp((end.0 + under.len() - r) as u16));
            }
            let _ = queue!(out, Print("\r"));
            if c > 0 {
                let _ = queue!(out, cursor::MoveRight(c as u16));
            }
            let _ = queue!(out, cursor::Show);
            if empty.replace(t.is_empty()) != Some(t.is_empty()) {
                let _ = queue!(out, Print(if t.is_empty() { "\x1b]133;A\x07" } else { "\x1b]133;C\x07" }));
            }
            let _ = out.flush();
            row = r;

            let leave = |out: &mut std::io::Stdout, mark: &str| {
                if end.0 > r {
                    let _ = queue!(out, cursor::MoveDown((end.0 - r) as u16));
                }
                let _ = queue!(out, cursor::MoveToColumn(end.1 as u16), terminal::Clear(terminal::ClearType::FromCursorDown));
                let _ = queue!(out, Print(mark), Print("\r\n"));
                let _ = out.flush();
            };
            let mut same = true;
            while same && next.is_none() && !poll(std::time::Duration::from_millis(500)).unwrap_or(true) {
                same = below(w) == under;
            }
            if !same {
                continue;
            }
            let k = match next.take().map_or_else(read, |k| Ok(Event::Key(k))) {
                Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => k,
                Ok(_) => continue,
                Err(_) => return Entry::End,
            };
            let ctrl = k.modifiers.contains(KeyModifiers::CONTROL) && !k.modifiers.contains(KeyModifiers::ALT);
            if !matches!(k.code, KeyCode::Tab | KeyCode::BackTab) {
                tab = None;
            }
            let word_left = |t: &[char], mut i: usize| {
                while i > 0 && t[i - 1] == ' ' {
                    i -= 1;
                }
                while i > 0 && t[i - 1] != ' ' {
                    i -= 1;
                }
                i
            };
            match k.code {
                KeyCode::Enter => {
                    leave(&mut out, "");
                    let s: String = t.iter().collect();
                    if !s.trim().is_empty() && self.past.last() != Some(&s) {
                        self.past.push(s.clone());
                    }
                    return Entry::Line(s);
                }
                KeyCode::Char('c') if ctrl => {
                    leave(&mut out, "^C");
                    return Entry::Stop;
                }
                KeyCode::Char('d') if ctrl && t.is_empty() => {
                    leave(&mut out, "");
                    return Entry::End;
                }
                KeyCode::Char('l') if ctrl => {
                    let _ = queue!(out, terminal::Clear(terminal::ClearType::All), cursor::MoveTo(0, 0));
                    row = 0;
                }
                KeyCode::Char('a') if ctrl => at = 0,
                KeyCode::Char('e') if ctrl => at = t.len(),
                KeyCode::Char('u') if ctrl => {
                    t.drain(..at);
                    at = 0;
                }
                KeyCode::Char('w') if ctrl => {
                    let i = word_left(&t, at);
                    t.drain(i..at);
                    at = i;
                }
                KeyCode::Backspace if ctrl => {
                    let i = word_left(&t, at);
                    t.drain(i..at);
                    at = i;
                }
                KeyCode::Char(_) if ctrl => {}
                KeyCode::Char(c) => {
                    t.insert(at, c);
                    at += 1;
                    // A pasted text is drawn once, not after every letter.
                    while next.is_none() && poll(std::time::Duration::ZERO).unwrap_or(false) {
                        match read() {
                            Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => match k.code {
                                KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) || k.modifiers.contains(KeyModifiers::ALT) => {
                                    t.insert(at, c);
                                    at += 1;
                                }
                                _ => next = Some(k),
                            },
                            Ok(_) => {}
                            Err(_) => break,
                        }
                    }
                }
                KeyCode::Backspace if at > 0 => {
                    at -= 1;
                    t.remove(at);
                }
                KeyCode::Delete if at < t.len() => {
                    t.remove(at);
                }
                KeyCode::Esc => {
                    t.clear();
                    at = 0;
                }
                KeyCode::Home => at = 0,
                KeyCode::End => at = t.len(),
                KeyCode::Left if ctrl => at = word_left(&t, at),
                KeyCode::Right if ctrl => {
                    while at < t.len() && t[at] != ' ' {
                        at += 1;
                    }
                    while at < t.len() && t[at] == ' ' {
                        at += 1;
                    }
                }
                KeyCode::Left => at = at.saturating_sub(1),
                KeyCode::Right => at = (at + 1).min(t.len()),
                KeyCode::Up if hist > 0 => {
                    if hist == self.past.len() {
                        draft = t.clone();
                    }
                    hist -= 1;
                    t = self.past[hist].chars().collect();
                    at = t.len();
                }
                KeyCode::Down if hist < self.past.len() => {
                    hist += 1;
                    t = self.past.get(hist).map_or(std::mem::take(&mut draft), |s| s.chars().collect());
                    at = t.len();
                }
                KeyCode::Tab | KeyCode::BackTab => {
                    let back = k.code == KeyCode::BackTab;
                    match &mut tab {
                        Some((_, v, i, _)) => *i = (*i + if back { v.len() - 1 } else { 1 }) % v.len(),
                        None => {
                            let (from, v) = names(&t[..at].iter().collect::<String>());
                            if !v.is_empty() {
                                let i = if back { v.len() - 1 } else { 0 };
                                tab = Some((from, v, i, t[at..].to_vec()));
                            }
                        }
                    }
                    if let Some((from, v, i, rest)) = &tab {
                        t.truncate(*from);
                        t.extend(v[*i].chars());
                        at = t.len();
                        t.extend(rest);
                    }
                }
                _ => {}
            }
        }
    }
}
