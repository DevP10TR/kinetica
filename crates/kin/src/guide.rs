//! What a model needs to know, in small pieces, so that it loads only what it uses.

pub const AGENTS: &str = include_str!("../guide/AGENTS.md");
pub const ERRORS: &str = include_str!("../guide/errors.txt");
pub const TOPICS: &[(&str, &str)] = &[
    ("basics", include_str!("../guide/basics.md")),
    ("habits", include_str!("../guide/habits.md")),
    ("optional", include_str!("../guide/optional.md")),
    ("lists", include_str!("../guide/lists.md")),
    ("maps", include_str!("../guide/maps.md")),
    ("icons", include_str!("../guide/icons.md")),
    ("commands", include_str!("../guide/commands.md")),
    ("things", include_str!("../guide/things.md")),
    ("kinds", include_str!("../guide/kinds.md")),
    ("text", include_str!("../guide/text.md")),
    ("files", include_str!("../guide/files.md")),
    ("data", include_str!("../guide/data.md")),
    ("library", include_str!("../guide/library.md")),
    ("db", include_str!("../guide/db.md")),
    ("pattern", include_str!("../guide/pattern.md")),
    ("test", include_str!("../guide/test.md")),
    ("debug", include_str!("../guide/debug.md")),
    ("shell", include_str!("../guide/shell.md")),
    ("shell.grid", include_str!("../guide/shell_grid.md")),
    ("shell.grid.more", include_str!("../guide/shell_grid_more.md")),
    ("draw", include_str!("../guide/draw.md")),
    ("draw.window", include_str!("../guide/draw_window.md")),
    ("kui", include_str!("../guide/kui.md")),
    ("world", include_str!("../guide/world.md")),
    ("world.frames", include_str!("../guide/world_frames.md")),
    ("process", include_str!("../guide/process.md")),
    ("dll", include_str!("../guide/dll.md")),
    ("bg", include_str!("../guide/bg.md")),
    ("editor", include_str!("../guide/editor.md")),
    ("style", include_str!("../guide/style.md")),
    ("chat", include_str!("../guide/chat.md")),
    ("cli", include_str!("../guide/cli.md")),
    ("web.look", include_str!("../guide/web_look.md")),
    ("web.server", include_str!("../guide/web_server.md")),
    ("web", include_str!("../guide/web.md")),
    ("terminal", include_str!("../guide/terminal.md")),
    ("functions", include_str!("../guide/functions.md")),
    ("modules", include_str!("../guide/modules.md")),
    ("parallel", include_str!("../guide/parallel.md")),
    ("agents", include_str!("../guide/hook.md")),
];

/// `kin learn`: see commands/learn.kin.
pub fn learn(q: &str) -> String {
    crate::front::command("learn", &[q], crate::front::guide())
}
pub fn explain(code: &str) -> Option<String> {
    Some(crate::front::command("explain", &[code], crate::front::guide())).filter(|e| !e.is_empty())
}

/// The same code as a text that lives as long as the program.
pub fn code(code: &str) -> &'static str {
    ERRORS.lines().filter_map(|l| l.split(' ').next()).find(|c| *c == code).unwrap_or("E000")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::{BUILTINS, STR_METHODS};

    /// The topic without its search words.
    fn body(t: &str) -> String {
        t.replace('\r', "").lines().filter(|l| !l.starts_with("keys: ")).map(|l| format!("{l}\n")).collect()
    }


    /// Every example in the guide must compile, or it would teach mistakes.
    #[test]
    fn examples_compile() {
        let mut n = 0;
        let pages: Vec<(String, String)> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/pages"))
            .unwrap()
            .flatten()
            .map(|f| (f.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(f.path()).unwrap()))
            .collect();
        let pages = pages.iter().map(|p| (p.0.as_str(), p.1.as_str()));
        for (name, t) in TOPICS.iter().copied().chain([("AGENTS", AGENTS)]).chain(pages) {
            for code in t.replace('\r', "").split("```kin\n").skip(1) {
                let code = code.split("```").next().unwrap();
                let c = crate::front::check("check", &crate::project::Sources::load("guide.kin", code.into()));
                assert!(c.diags.is_empty(), "{name}: {:?}\n{code}", c.diags);
                n += 1;
            }
        }
        assert!(n >= 9);
    }

    /// About four characters per token.
    #[test]
    fn guides_stay_small() {
        assert!(AGENTS.len() < 1900, "AGENTS.md: {}", AGENTS.len());
        for (n, t) in TOPICS {
            assert!(body(t).len() < 3200, "{n}: {}", body(t).len());
        }
    }

    #[test]
    fn every_code_is_explained() {
        let src = [
            // Where the compiler in Kinetica names its errors.
            include_str!("../../../compiler/tokens.kin"),
            include_str!("../../../compiler/parser.kin"),
            include_str!("../../../compiler/old.kin"),
            include_str!("../../../compiler/names.kin"),
            include_str!("../../../compiler/scope.kin"),
            include_str!("../../../compiler/collect.kin"),
            include_str!("../../../compiler/lines.kin"),
            include_str!("../../../compiler/values.kin"),
            include_str!("../../../compiler/calls.kin"),
            include_str!("../../../compiler/methods.kin"),
            include_str!("../../../compiler/whole.kin"),
            include_str!("../../../compiler/lower.kin"),
            include_str!("../../../compiler/form.kin"),
            include_str!("../../../compiler/desk.kin"),
            include_str!("project.rs"),
            include_str!("../../runtime/src/lib.rs"),
            include_str!("../../runtime/src/map.rs"),
            include_str!("../../runtime/src/threads.rs"),
        ]
        .concat();
        for w in src.split('"').filter(|w| w.len() >= 3 && w.len() <= 4 && w[1..].bytes().all(|b| b.is_ascii_digit())) {
            if w.starts_with(['E', 'R']) {
                assert!(explain(w).is_some(), "{w} has no explanation");
            }
        }
    }

    #[test]
    fn descriptions_find_topics() {
        assert!(learn("I want a calculator").contains("# optional"));
        assert!(learn("menedżer plików, lista").contains("# lists"));
        assert!(learn("xyz").contains("nothing matches"));
        assert!(learn("count words in a text").contains("# maps"));
        let first = |q: &str| learn(q).lines().next().unwrap().split(':').next().unwrap().to_string();
        for (q, topic) in [
            ("a snake game in a window", "# draw.window"),
            ("gra w okienku z myszą", "# draw.window"),
            ("todo list saved in files", "# files"),
            ("strona internetowa z formularzem", "# web"),
            ("a json api server", "# web.server"),
            ("a 3d world with light", "# world"),
            ("desktop app with buttons", "# kui"),
            ("menedżer plików", "# files"),
            ("full-screen terminal dashboard", "# shell.grid"),
            ("run git and read its output", "# process"),
            ("my own svg icon", "# draw"),
            ("use all cores", "# parallel"),
            ("I know python", "# habits"),
            ("match on an enum", "# kinds"),
            ("run bash commands from an agent", "# agents"),
        ] {
            assert_eq!(first(q), topic, "{q}");
            assert!(learn(q).len() < 6800, "{q}: {}", learn(q).len());
        }
    }

    /// Every function and method can be looked up, and the guide mentions it.
    #[test]
    fn names_are_found() {
        for n in BUILTINS.iter().chain(STR_METHODS).map(|b| b.0).chain("push pop insert remove clear sort reverse join map filter sum min max any all find first last index unique".split(' ')).filter(|n| !["kui.move", "kin.host", "dll.plain", "dll.whole"].contains(n) && !n.starts_with("dll.call")) {
            let s = learn(n);
            assert!(s.contains("more: ") || TOPICS.iter().any(|t| t.1.contains(n.rsplit('.').next().unwrap())), "{n} is not in the guide: {s}");
            assert!(s.len() < 1500, "{n}: {}", s.len());
        }
        assert!(!learn("push").contains("draw.push"));
        assert!(learn("draw.open").starts_with("draw.open(text, num, num)"));
        assert!(learn("random sleep").contains("sleep(int)"));
        assert!(learn("tally").starts_with("use lists\n  to tally("));
        assert!(learn("E204").starts_with("E204"));
    }
}
