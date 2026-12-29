//! `shell`: a program in the ordinary terminal, line by line. Without a terminal it is plain text.

use crate::{P, flush, items, mk_str, st};
use std::io::{BufRead, IsTerminal, Write};
use unicode_width::UnicodeWidthStr;

fn say(t: &str) {
    crate::OUT.lock().unwrap().extend_from_slice(t.as_bytes());
}
fn terminal() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("KIN_SCREEN").is_none()
}
pub extern "C" fn shell_color(t: P, look: P) -> P {
    let t = unsafe { st(t) };
    if !terminal() || std::env::var_os("NO_COLOR").is_some() {
        return mk_str(t);
    }
    mk_str(&format!("{}{t}\x1b[0m", crate::screen::codes(unsafe { st(look) })))
}
pub extern "C" fn shell_clear() {
    if terminal() {
        say("\x1b[2J\x1b[3J\x1b[H");
        flush();
    }
}
/// The width of a text without its colors.
fn wide(t: &str) -> usize {
    let mut plain = String::new();
    let mut it = t.chars();
    while let Some(c) = it.next() {
        if c == '\x1b' { it.by_ref().find(|c| c.is_ascii_alphabetic()); } else { plain.push(c) }
    }
    plain.width()
}
pub extern "C" fn shell_table(head: P, rows: P) {
    let cells = |r: P| unsafe { items(r) }.iter().map(|x| unsafe { st(*x as P) }).collect::<Vec<_>>();
    let (head, rows) = (cells(head), unsafe { items(rows) }.iter().map(|r| cells(*r as P)).collect::<Vec<_>>());
    let mut size: Vec<usize> = vec![];
    for r in rows.iter().chain([&head]) {
        for (i, c) in r.iter().enumerate() {
            if i == size.len() {
                size.push(0);
            }
            size[i] = size[i].max(wide(c));
        }
    }
    let line = |r: &[&str]| {
        let s: String = r.iter().enumerate().map(|(i, c)| format!("{c}{}  ", " ".repeat(size[i] - wide(c)))).collect();
        s.trim_end().to_string()
    };
    if !head.is_empty() {
        say(&if terminal() { format!("\x1b[90m{}\x1b[0m\n", line(&head)) } else { line(&head) + "\n" });
    }
    rows.iter().for_each(|r| say(&(line(r) + "\n")));
}
/// One line that fills up; it stays when `part` is 1.
pub extern "C" fn shell_progress(t: P, part: f64) {
    let (t, part) = (unsafe { st(t) }, if part.is_finite() { part.clamp(0.0, 1.0) } else { 0.0 });
    let percent = (part * 100.0).floor();
    if terminal() {
        let full = (part * 30.0) as usize;
        say(&format!("\r\x1b[94m{}\x1b[90m{}\x1b[0m {percent:3}%  {t}\x1b[K{}", "━".repeat(full), "━".repeat(30 - full), if part >= 1.0 { "\n" } else { "" }));
        flush();
    } else if part >= 1.0 {
        say(&format!("100%  {t}\n"));
    }
}
/// The number of the chosen line, or -1.
pub extern "C" fn shell_choose(question: P, xs: P) -> i64 {
    let (q, xs) = unsafe { (st(question), items(xs)) };
    let xs: Vec<&str> = xs.iter().map(|x| unsafe { st(*x as P) }).collect();
    if xs.is_empty() {
        return -1;
    }
    if !terminal() || !std::io::stdin().is_terminal() || crossterm::terminal::enable_raw_mode().is_err() {
        say(&format!("{q}\n"));
        xs.iter().enumerate().for_each(|(i, x)| say(&format!("{}  {x}\n", i + 1)));
        flush();
        let mut s = String::new();
        let _ = std::io::stdin().lock().read_line(&mut s);
        return s.trim().parse::<i64>().ok().filter(|n| (1..=xs.len() as i64).contains(n)).map_or(-1, |n| n - 1);
    }
    use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, read};
    say(&format!("{q}\r\n"));
    let (width, high) = crossterm::terminal::size().map_or((80, 24), |s| (s.0 as i64, s.1 as usize));
    let seen = xs.len().min(high.saturating_sub(2).max(1));
    let (mut at, mut top, mut first) = (0usize, 0usize, true);
    let picked = loop {
        top = top.min(at).max((at + 1).saturating_sub(seen));
        if !first {
            say(&format!("\x1b[{seen}A"));
        }
        first = false;
        for (i, x) in xs.iter().enumerate().skip(top).take(seen) {
            let x = crate::screen::fit(x, width - 3);
            say(&if i == at { format!("\r\x1b[1;94m~ {x}\x1b[0m\x1b[K\r\n") } else { format!("\r  {x}\x1b[K\r\n") });
        }
        flush();
        match read() {
            Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => match k.code {
                KeyCode::Up => at = (at + xs.len() - 1) % xs.len(),
                KeyCode::Down | KeyCode::Tab => at = (at + 1) % xs.len(),
                KeyCode::Home => at = 0,
                KeyCode::End => at = xs.len() - 1,
                KeyCode::Enter => break at as i64,
                KeyCode::Esc => break -1,
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                    let _ = crossterm::terminal::disable_raw_mode();
                    flush();
                    std::process::exit(130);
                }
                KeyCode::Char(c) => {
                    if let Some(n) = c.to_digit(10).map(|n| n as usize).filter(|n| (1..=xs.len()).contains(n)) {
                        at = n - 1;
                    }
                }
                _ => {}
            },
            Ok(_) => {}
            Err(_) => break -1,
        }
    };
    let _ = crossterm::terminal::disable_raw_mode();
    // Only the answer stays.
    say(&format!("\x1b[{seen}A\x1b[J"));
    if picked >= 0 {
        say(&format!("\x1b[94m~ {}\x1b[0m\n", xs[picked as usize]));
    }
    flush();
    let _ = std::io::stdout().flush();
    picked
}
