//! The other own commands of the shell: `move name find files open size programs end net get now info set`.
//! With them the shell needs no command of Windows. They run in commands/files.kin and commands/computer.kin.

pub const WORDS: &[&str] = &["move", "name", "find", "files", "open", "size", "programs", "end", "net", "get", "now", "info", "set"];

/// What somebody may type out of habit, and what it is called here.
const HABITS: &[(&str, &str)] = &[
    ("dir", "show"), ("ls", "show"), ("tree", "files"), ("cat", "show FILE"), ("type", "show FILE"), ("more", "show FILE"), ("cd", "go FOLDER"), ("chdir", "go FOLDER"), ("pwd", "show"), ("mkdir", "add FOLDER"), ("md", "add FOLDER"),
    ("del", "bin FILE"), ("rm", "bin FILE"), ("erase", "bin FILE"), ("rmdir", "bin FOLDER"), ("rd", "bin FOLDER"), ("cp", "copy FILE PLACE"), ("xcopy", "copy FILE PLACE"), ("mv", "move FILE PLACE"), ("ren", "name FILE NEW"),
    ("rename", "name FILE NEW"), ("grep", "find TEXT"), ("findstr", "find TEXT"), ("where", "links"), ("which", "links"), ("start", "open FILE"), ("explorer", "open FOLDER"), ("tasklist", "programs"), ("ps", "programs"),
    ("taskkill", "end PROGRAM"), ("kill", "end PROGRAM"), ("ping", "net ADDRESS"), ("ipconfig", "net"), ("curl", "get ADDRESS"), ("wget", "get ADDRESS FILE"), ("date", "now"), ("time", "now"), ("systeminfo", "info"), ("ver", "info"),
    ("env", "set"), ("export", "set NAME = VALUE"), ("echo", "say \"text\""), ("print", "say \"text\""), ("sleep", "wait 5s"), ("timeout", "wait 5s"), ("cls", "clear"), ("alias", "link NAME = FILE"), ("man", "learn TOPIC"),
];
pub fn habit(word: &str) -> Option<&'static str> {
    HABITS.iter().find(|h| h.0.eq_ignore_ascii_case(word)).map(|h| h.1)
}
