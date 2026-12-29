//! Options of a program: `--port 80`, `--port=80`, `-p 80`, `--web`, and a `--help` that writes itself.

use crate::{ARGS, P, mk_str, st, str_list};
use std::sync::Mutex;

#[derive(Default)]
struct Cli {
    left: Option<Vec<String>>,
    about: String,
    help: Vec<(String, String)>,
    names: Vec<String>,
}
static CLI: Mutex<Cli> = Mutex::new(Cli { left: None, about: String::new(), help: vec![], names: vec![] });

fn stop(code: i64, t: &str) -> ! {
    crate::flush();
    println!("{t}");
    crate::screen::restore();
    std::process::exit(code as i32)
}
/// The first place of an option before `--`, and its value after `=`.
fn place(v: &[String], names: &[String]) -> Option<(usize, Option<String>)> {
    v.iter().take_while(|a| *a != "--").enumerate().find_map(|(i, a)| {
        let (n, x) = a.split_once('=').map_or((a.as_str(), None), |(n, x)| (n, Some(x.to_string())));
        names.iter().any(|m| m == n).then_some((i, x))
    })
}
fn names(n: &str) -> Vec<String> {
    n.split_whitespace().map(|n| n.trim_start_matches('-')).map(|n| if n.chars().count() == 1 { format!("-{n}") } else { format!("--{n}") }).collect()
}
fn with<T>(f: impl FnOnce(&mut Cli, &mut Vec<String>) -> T) -> T {
    let mut c = CLI.lock().unwrap();
    let mut v = c.left.take().unwrap_or_else(|| ARGS.lock().unwrap().clone());
    let r = f(&mut c, &mut v);
    c.left = Some(v);
    r
}

pub extern "C" fn cli_about(t: P) {
    let t = unsafe { st(t) }.to_string();
    with(|c, _| c.about = t);
}
pub extern "C" fn cli_option(name: P, value: P, help: P) -> P {
    let (n, value, help) = unsafe { (names(st(name)), st(value), st(help)) };
    let r = with(|c, v| {
        let more = if value.is_empty() { String::new() } else { format!(" ({value})") };
        c.help.push((format!("{} VALUE", n.join(", ")), format!("{help}{more}")));
        c.names.extend(n.clone());
        // The last one counts, as everywhere.
        let mut out = Ok(value.to_string());
        while let Some((i, x)) = place(v, &n) {
            let a = v.remove(i);
            out = match x {
                Some(x) => Ok(x),
                None if i < v.len() && v[i] != "--" => Ok(v.remove(i)),
                None => Err(format!("{a} needs a value: {help}")),
            };
        }
        out
    });
    match r {
        Ok(t) => mk_str(&t),
        Err(e) => stop(2, &e),
    }
}
pub extern "C" fn cli_on(name: P, help: P) -> i64 {
    let (n, help) = unsafe { (names(st(name)), st(help)) };
    with(|c, v| {
        c.help.push((n.join(", "), help.into()));
        c.names.extend(n.clone());
        let mut on = false;
        while let Some((i, x)) = place(v, &n) {
            v.remove(i);
            on = !x.is_some_and(|x| ["false", "no", "off", "0"].contains(&x.as_str()));
        }
        on
    }) as i64
}
/// What is left after all options. Answers `--help`, and refuses options that nobody asked for.
pub extern "C" fn cli_rest() -> P {
    let r = with(|c, v| {
        let end = v.iter().position(|a| a == "--").unwrap_or(v.len());
        if v[..end].iter().any(|a| a == "--help" || a == "-h") {
            let wide = c.help.iter().map(|h| h.0.chars().count()).max().unwrap_or(0).max(6);
            let mut t = if c.about.is_empty() { String::new() } else { format!("{}\n\n", c.about) };
            for (a, b) in c.help.iter().chain(&[("--help".to_string(), "this list".to_string())]) {
                t += &format!("  {a:wide$}  {b}\n");
            }
            return Err((0, t.trim_end().to_string()));
        }
        if let Some(a) = v[..end].iter().find(|a| a.len() > 1 && a.starts_with('-') && a.parse::<f64>().is_err()) {
            let n = a.split('=').next().unwrap();
            let near = c.names.iter().map(|m| (far(n, m), m)).min().filter(|m| m.0 <= 2);
            return Err((2, format!("unknown option {n}{}", near.map_or("; --help lists all".into(), |m| format!("; did you mean {}?", m.1)))));
        }
        let mut v = v.clone();
        if end < v.len() {
            v.remove(end);
        }
        Ok(v)
    });
    match r {
        Ok(v) => str_list(v.iter().map(|s| s.as_str())),
        Err((code, t)) => stop(code, &t),
    }
}
/// How many letters differ.
fn far(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let c = (last + (x != *y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            last = std::mem::replace(&mut row[j + 1], c);
        }
    }
    row[b.len()]
}
