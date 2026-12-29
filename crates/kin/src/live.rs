//! Kinetica Live: checks code while it is being written.

use crate::diag::Diag;
use crate::front;
use crate::project::split;
use crate::project::Sources;
use crate::project::fixes::State;
use crate::{problems, report};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

/// Checks a file now and after every change, until stopped.
pub fn watch(file: &str, time: bool) -> ! {
    let mut last: Option<Sources> = None;
    loop {
        // An editor may have the file open for a moment; then the next round reads it.
        if let Ok(src) = std::fs::read_to_string(file).map(|s| Sources::load(file, s))
            && last.as_ref() != Some(&src)
        {
            let t = Instant::now();
            let d = problems(file, &front::check("check", &src));
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            report(&src, &d, true);
            if time {
                println!("  {ms:.2} ms");
            }
            let _ = std::io::stdout().flush();
            last = Some(src);
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Finds the errors that are certain although the text may go on.
pub struct Stream {
    file: String,
    pub text: String,
    sent: Vec<Diag>,
}

impl Stream {
    pub fn new(file: &str) -> Self {
        Stream { file: file.into(), text: String::new(), sent: vec![] }
    }
    pub fn sources(&self) -> Sources {
        Sources::load(&self.file, self.text.clone())
    }

    fn fresh(&mut self, d: Vec<Diag>) -> Vec<Diag> {
        let new: Vec<Diag> = d.into_iter().filter(|x| !self.sent.contains(x)).collect();
        self.sent.extend(new.clone());
        new
    }

    /// Takes complete lines and returns errors that were not reported before.
    pub fn push(&mut self, lines: &str) -> Vec<Diag> {
        self.text += lines;
        let Some(open) = split(&self.text).pop() else { return vec![] };
        let at = self.text.split_inclusive('\n').take(open.line as usize - 1).map(|l| l.len()).sum();
        let done = front::check_open(&Sources::load(&self.file, self.text[..at].into()), open.line, &open.text);
        let mut d = done.diags;
        // The last item is still open. An error on a finished line stays an error;
        // one at the very end only means that more text is coming.
        let end = self.text.matches('\n').count() as u32;
        d.extend(done.open.into_iter().filter(|x| if done.unread { x.pos.line <= end } else { x.code != "E206" }));
        // Something not defined yet may still be defined further down. A typo
        // suggestion is only certain at the end too.
        d.retain(|x| !x.pending && !matches!(x.code, "E201" | "E219"));
        self.fresh(d)
    }

    /// The whole text has arrived.
    pub fn finish(mut self) -> (Sources, Vec<Diag>, Vec<Diag>) {
        let src = self.sources();
        let all = problems(&self.file, &front::check("check", &src));
        let new = self.fresh(all.clone());
        (src, all, new)
    }
}

pub fn stream(file: &str) -> bool {
    let mut st = Stream::new(file);
    let mut state = State::for_file(file);
    let (mut buf, mut tmp) = (Vec::new(), [0u8; 4096]);
    let mut input = std::io::stdin().lock();
    let mut out = std::io::stdout();
    let mut all: Vec<Diag> = vec![];
    loop {
        let n = input.read(&mut tmp).unwrap_or(0);
        buf.extend(&tmp[..n]);
        let cut = if n == 0 { buf.len() } else { buf.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1) };
        if cut > 0 {
            let text = String::from_utf8_lossy(&buf[..cut]).replace('\r', "");
            buf.drain(..cut);
            let new = st.push(&text);
            all.extend(new.clone());
            show(&st.sources(), &all, &new, &mut state);
            let _ = out.flush();
        }
        if n == 0 {
            break;
        }
    }
    let (src, end, new) = st.finish();
    let text = &src.files[0].1;
    if text.trim().is_empty() {
        crate::die("nothing was written; the file stays as it was");
    }
    if std::fs::write(file, text).is_err() {
        crate::die(&format!("cannot write {file}"));
    }
    all.extend(new.clone());
    show(&src, &all, &new, &mut state);
    state.number(&src, &end);
    state.save();
    if end.is_empty() {
        println!("OK");
    }
    end.is_empty()
}

fn show(src: &Sources, all: &[Diag], new: &[Diag], state: &mut State) {
    let ids = state.number(src, all);
    for (d, id) in all.iter().zip(ids).filter(|x| new.contains(x.0)).take(3) {
        println!("{}", d.render(&src.names(), id));
    }
    if new.len() > 3 {
        println!("+{} more", new.len() - 3);
    }
}

/// For agents that run a command after each edit and pass a JSON description of
/// it. Silent when the code is fine; exit code 2 hands the errors to the model.
pub fn hook() -> i32 {
    let mut s = String::new();
    let _ = std::io::stdin().read_to_string(&mut s);
    let Some(file) = json_string(&s, "file_path") else { return 0 };
    if !crate::is_program(&file) {
        return 0;
    }
    let Ok(src) = std::fs::read_to_string(&file) else { return 0 };
    let src = Sources::load(&file, src);
    let d = problems(&file, &front::check("check", &src));
    let mut st = State::for_file(&file);
    let ids = st.number(&src, &d);
    st.save();
    for (x, id) in d.iter().zip(ids).take(3) {
        eprintln!("{}", x.render(&src.names(), id));
    }
    if d.len() > 3 {
        eprintln!("+{} more", d.len() - 3);
    }
    if d.is_empty() { 0 } else { 2 }
}

pub fn json_string(s: &str, key: &str) -> Option<String> {
    let k = format!("\"{key}\"");
    let rest = s[s.find(&k)? + k.len()..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut out = String::new();
    let mut it = rest.chars();
    loop {
        match it.next()? {
            '"' => return Some(out),
            '\\' => match it.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'u' => {
                    let h: String = it.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                }
                c => out.push(c),
            },
            c => out.push(c),
        }
    }
}
