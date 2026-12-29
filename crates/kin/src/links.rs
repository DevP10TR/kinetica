//! Commands of the user: `link git`, `link my tool = D:\tools\my tool.bat`; see commands/links.kin.

use crate::front::{self, FIELD};
use std::path::PathBuf;

/// The names of all links.
pub fn all() -> Vec<String> {
    front::command("links", &[], "").lines().map(String::from).collect()
}

/// `link NAME = COMMAND`, `links`, `unlink NAME`. None if the line is something else.
pub fn command(line: &str) -> Option<i32> {
    if !["link", "links", "unlink"].contains(&line.split_whitespace().next()?) {
        return None;
    }
    // A link cannot have a name that the shell has already.
    let own = crate::system::OWN.iter().chain(crate::words::WORDS).chain(crate::tools::WORDS).chain(&["kin", "link", "links", "unlink", "help", "clear", "cls", "exit", "quit"]);
    front::command("link", &std::iter::once(&line).chain(own).copied().collect::<Vec<_>>(), "").parse().ok()
}

pub enum Run {
    /// A file, and what follows it on the line.
    File(PathBuf, String),
    Line(String),
}
/// What a line means that starts with the name of a link.
pub fn find(line: &str) -> Option<Run> {
    let a = front::command("linked", &[line], "");
    let mut f = a.split(FIELD);
    match f.next()? {
        "file" => Some(Run::File(f.next()?.into(), f.next()?.into())),
        "line" => Some(Run::Line(f.next()?.into())),
        _ => None,
    }
}
