//! `kin into`, `kin install` and `kin update`: see commands/setup.kin and commands/update.kin.

use crate::front::{command, sections};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TERMINAL: &[(&str, &str)] = &[
    ("main.kin", include_str!("../../../terminal/main.kin")),
    ("grid.kin", include_str!("../../../terminal/grid.kin")),
    ("icons.kin", include_str!("../../../terminal/icons.kin")),
    ("keys.kin", include_str!("../../../terminal/keys.kin")),
    ("look.kin", include_str!("../../../terminal/look.kin")),
];

fn done(e: String) -> Result<(), String> {
    if e.is_empty() { Ok(()) } else { Err(e) }
}

pub fn into(folder: Option<&str>) -> Result<(), String> {
    done(command("into", &[VERSION, folder.unwrap_or(""), &crate::guide::AGENTS.replace('\r', "")], ""))
}
pub fn install() -> Result<(), String> {
    done(command("install", &[VERSION], &sections("file", TERMINAL)))
}
pub fn remove() -> Result<(), String> {
    done(command("install_off", &[VERSION], ""))
}
pub fn update(args: &[String]) -> Result<(), String> {
    done(command("update", &std::iter::once(VERSION).chain(args.iter().map(|s| s.as_str())).collect::<Vec<_>>(), ""))
}

/// `kin.exe` was opened with a double click by somebody who does not have it yet.
pub fn offer() {
    if command("offer", &[VERSION], "") == "1"
        && let Err(e) = install()
    {
        println!("{e}");
    }
}
