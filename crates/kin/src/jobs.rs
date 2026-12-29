//! Commands that run in the background, and `kin do`: see commands/jobs.kin.

use crate::front::{FIELD, command};
use crate::shell;

fn code(name: &str, words: &[&str]) -> i32 {
    command(name, words, "").parse().unwrap_or(1)
}
fn with<'a>(word: &'a str, a: &'a [String]) -> Vec<&'a str> {
    std::iter::once(word).chain(a.iter().map(|s| s.as_str())).collect()
}

/// `bg COMMAND`, `bg` (what runs), `wait [N] [SECONDS]`, `out N [WORD]`, `stop N`.
pub fn run(word: &str, a: &[String]) -> i32 {
    code("jobs", &with(word, a))
}
/// `kin do [-t SECONDS] COMMAND`
pub fn run_do(a: &[String]) -> i32 {
    code("do", &a.iter().map(|s| s.as_str()).collect::<Vec<_>>())
}
/// Starts a command that goes on without us. `own`: a person started it in our shell, where only
/// our commands and links exist.
pub fn start(line: &str, own: bool) -> i32 {
    code("bg_start", &[if own { "own" } else { "" }, line])
}

/// The present time, for `below`.
pub fn now() -> String {
    command("time", &[], "")
}
/// Lines under the prompt: what runs, and what has ended since `since`. And how many run.
pub fn below(since: &str, w: usize) -> (Vec<String>, usize) {
    let a = command("below", &[since, &w.to_string()], "");
    let mut f = a.split(FIELD);
    let on = f.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    (f.map(String::from).collect(), on)
}

/// The process of a job.
pub fn job(n: &str) -> i32 {
    let a = command("job", &[n], "");
    let Some(lines) = a.strip_prefix("ok") else { return 1 };
    let c = shell::repl(Some(lines.lines().map(String::from).collect()));
    command("job_end", &[n, &c.to_string()], "");
    c
}
