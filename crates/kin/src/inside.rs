//! Texts that are a part of kin.exe; the commands in Kinetica ask for them by name.

macro_rules! texts { ($($n:literal $p:literal)*) => { &[$(($n, include_str!($p))),*] } }

type Texts = &'static [(&'static str, &'static str)];

const TOPICS: Texts = texts! {
    "basics" "../guide/basics.md"
    "habits" "../guide/habits.md"
    "optional" "../guide/optional.md"
    "lists" "../guide/lists.md"
    "maps" "../guide/maps.md"
    "icons" "../guide/icons.md"
    "commands" "../guide/commands.md"
    "things" "../guide/things.md"
    "kinds" "../guide/kinds.md"
    "text" "../guide/text.md"
    "files" "../guide/files.md"
    "data" "../guide/data.md"
    "library" "../guide/library.md"
    "db" "../guide/db.md"
    "pattern" "../guide/pattern.md"
    "test" "../guide/test.md"
    "debug" "../guide/debug.md"
    "shell" "../guide/shell.md"
    "shell.grid" "../guide/shell_grid.md"
    "shell.grid.more" "../guide/shell_grid_more.md"
    "draw" "../guide/draw.md"
    "draw.window" "../guide/draw_window.md"
    "kui" "../guide/kui.md"
    "world" "../guide/world.md"
    "world.frames" "../guide/world_frames.md"
    "process" "../guide/process.md"
    "dll" "../guide/dll.md"
    "bg" "../guide/bg.md"
    "editor" "../guide/editor.md"
    "style" "../guide/style.md"
    "chat" "../guide/chat.md"
    "cli" "../guide/cli.md"
    "web.look" "../guide/web_look.md"
    "web.server" "../guide/web_server.md"
    "web" "../guide/web.md"
    "terminal" "../guide/terminal.md"
    "functions" "../guide/functions.md"
    "modules" "../guide/modules.md"
    "parallel" "../guide/parallel.md"
    "agents" "../guide/hook.md"
};
const LIBRARY: Texts = texts! {
    "lists" "../lib/lists.kin"
    "maths" "../lib/maths.kin"
    "stats" "../lib/stats.kin"
    "texts" "../lib/texts.kin"
    "csv" "../lib/csv.kin"
    "folders" "../lib/folders.kin"
    "matrix" "../lib/matrix.kin"
    "big" "../lib/big.kin"
};
const TERMINAL: Texts = texts! {
    "main.kin" "../../../terminal/main.kin"
    "grid.kin" "../../../terminal/grid.kin"
    "icons.kin" "../../../terminal/icons.kin"
    "keys.kin" "../../../terminal/keys.kin"
    "look.kin" "../../../terminal/look.kin"
};
const ONE: Texts = texts! {
    "agents" "../guide/AGENTS.md"
    "errors" "../guide/errors.txt"
    "session" "session.ps1"
    "hot" "../../../library/kin.library.hot"
    "editor" "../../../examples/editor.kin"
    "site" "../../../docs/site.kin"
    "book" "../../../docs/book.txt"
};

/// All texts of a sort, or one of them.
pub fn find(what: &str) -> Vec<(&'static str, String)> {
    let (all, one) = match what {
        "topic" => (TOPICS, false),
        "module" => (LIBRARY, false),
        "terminal" => (TERMINAL, false),
        _ => (ONE, true),
    };
    all.iter().filter(|t| !one || t.0 == what).map(|t| (t.0, t.1.replace('\r', ""))).collect()
}
