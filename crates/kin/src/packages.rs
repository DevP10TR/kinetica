//! The library that is inside of kin.exe, and packages of other people: `kin add`, `kin remove`.

use std::path::Path;

pub const LIBRARY: &[(&str, &str)] = &[
    ("lists", include_str!("../lib/lists.kin")),
    ("maths", include_str!("../lib/maths.kin")),
    ("stats", include_str!("../lib/stats.kin")),
    ("texts", include_str!("../lib/texts.kin")),
    ("csv", include_str!("../lib/csv.kin")),
    ("folders", include_str!("../lib/folders.kin")),
    ("matrix", include_str!("../lib/matrix.kin")),
    ("big", include_str!("../lib/big.kin")),
];

/// Where `use NAME` finds a file that is not next to the program.
pub fn find(root: &Path, name: &str) -> Option<(String, String)> {
    let d = root.join("packages").join(name);
    for f in [d.join(format!("{name}.kin")), d.join("main.kin")] {
        if let Ok(t) = std::fs::read_to_string(&f) {
            return Some((f.to_string_lossy().into_owned(), t));
        }
    }
    LIBRARY.iter().find(|m| m.0 == name).map(|m| (format!("kinetica{}{name}.kin", std::path::MAIN_SEPARATOR), m.1.replace('\r', "")))
}

fn run(name: &str, words: &[&str]) -> Result<(), String> {
    match crate::front::command(name, words, "") {
        e if e.is_empty() => Ok(()),
        e => Err(e),
    }
}
/// `kin add SOURCE...`, or only `kin add` for all that `packages.txt` names; see commands/packages.kin.
pub fn add(args: &[String]) -> Result<(), String> {
    run("add", &args.iter().map(|a| a.as_str()).collect::<Vec<_>>())
}
pub fn remove(name: &str) -> Result<(), String> {
    run("remove", &[name])
}
