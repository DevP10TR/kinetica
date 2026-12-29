//! What a model needs to know, in small pieces, so that it loads only what it uses.

use crate::names::{BUILTINS, LIST_METHODS, MAP_METHODS, MODULES, SPECIAL, STR_METHODS};

pub const AGENTS: &str = include_str!("../guide/AGENTS.md");
const ERRORS: &str = include_str!("../guide/errors.txt");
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

/// The topic without its search words.
fn body(t: &str) -> String {
    t.replace('\r', "").lines().filter(|l| !l.starts_with("keys: ")).map(|l| format!("{l}\n")).collect()
}

fn title(t: &str) -> &str {
    t.lines().next().unwrap().trim_start_matches("# ")
}

fn index() -> String {
    let mut s = String::from("Describe the task: kin learn \"a todo list in files\"\nOne function or method: kin learn sort      An error: kin learn E204\nOne topic: kin learn TOPIC\n");
    for (_, t) in TOPICS {
        s += &format!("  {}\n", title(t));
    }
    s
}

/// 1 for the same word, less for another form of it (`plik` and `plików`).
fn alike(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let same = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let short = a.chars().count().min(b.chars().count());
    if same >= 4 && same + 1 >= short { 0.6 } else { 0.0 }
}

/// Topics that fit a description, best first. A word that few topics have says more.
fn search(q: &str) -> Vec<(f64, &'static str)> {
    const EMPTY: &[&str] = &["for", "if", "while", "set", "with", "that", "and", "the", "in", "my", "to", "of", "use"];
    let keys: Vec<Vec<&str>> = TOPICS.iter().map(|(_, t)| t.lines().find_map(|l| l.strip_prefix("keys: ")).unwrap_or("").split_whitespace().collect()).collect();
    let mut points = vec![0.0; TOPICS.len()];
    for w in q.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 1 && !EMPTY.contains(w)) {
        let fit: Vec<f64> = keys.iter().map(|k| k.iter().map(|k| alike(w, k)).fold(0.0, f64::max)).collect();
        let n = fit.iter().filter(|f| **f > 0.0).count().max(1);
        for ((p, f), (topic, _)) in points.iter_mut().zip(fit).zip(TOPICS) {
            // The name of the topic itself.
            *p += alike(w, topic);
            *p += f * (0.3 + (TOPICS.len() as f64 / n as f64).ln());
        }
    }
    let mut v: Vec<(f64, &str)> = points.into_iter().zip(TOPICS).filter(|h| h.0 > 0.0).map(|(p, t)| (p, t.1)).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v
}

/// Whether `line` calls `name`, and not a longer name that ends the same.
fn calls(line: &str, name: &str) -> bool {
    if ["say", "ask"].contains(&name) {
        return line.starts_with("say a, b") || line.contains("= ask \"") && name == "ask";
    }
    line.match_indices(&format!("{name}(")).any(|(i, _)| {
        let before = &line[..i];
        let module = MODULES.iter().any(|m| before.strip_suffix('.').is_some_and(|b| b.ends_with(m)));
        !module && !before.ends_with(|c: char| c.is_alphanumeric() || c == '_')
    })
}

/// One function or method: its types from the compiler, and the lines of the guide that use it.
fn name(q: &str) -> Option<String> {
    let q = q.trim_start_matches('.').trim_end_matches("()");
    let q = match q {
        "print" => "say",
        "input" => "ask",
        q => q,
    };
    let now = q.strip_prefix("app.").map(|q| format!("kui.{q}")).or_else(|| crate::front::tool("moved", q, &[]).ok().filter(|n| !n.is_empty()));
    let q = now.as_deref().unwrap_or(q);
    let types = |args: &str, result: &str| format!("({}){}{result}", args.replace(',', ", "), if result.is_empty() { "" } else { " -> " });
    let mut s = String::new();
    let mut known = SPECIAL.contains(&q) || LIST_METHODS.contains(&q) || MAP_METHODS.contains(&q) || crate::names::TASK_METHODS.contains(&q);
    for (n, args, result, _) in BUILTINS.iter().filter(|b| b.0 == q) {
        known = true;
        s += &format!("{n}{}\n", types(args, result));
    }
    for (n, args, result, _) in STR_METHODS.iter().filter(|b| b.0 == q) {
        known = true;
        s += &format!("text.{n}{}\n", types(args, result));
    }
    if !known && let Some(m) = crate::packages::has(q) {
        let l = crate::packages::LIBRARY.iter().find(|l| l.0 == m).unwrap().1.lines().find(|l| l.starts_with(&format!("to {q}("))).unwrap();
        return Some(format!("use {m}\n  {l}\nmore: kin learn library\n"));
    }
    if !known {
        return None;
    }
    let mut topics = vec![];
    let mut lines = 0;
    // The list of functions explains best, the table of habits least.
    let mut order: Vec<_> = TOPICS.iter().collect();
    order.sort_by_key(|t| match t.0 {
        "functions" => 0,
        "habits" => 2,
        _ => 1,
    });
    for (topic, t) in order {
        for l in t.lines().map(str::trim).filter(|l| calls(l, q)) {
            if lines < 6 && !s.contains(l) {
                s += &format!("  {l}\n");
                lines += 1;
            }
            if !topics.contains(topic) && topics.len() < 3 {
                topics.push(topic);
            }
        }
    }
    if !topics.is_empty() {
        s += &format!("more: {}\n", topics.iter().map(|t| format!("kin learn {t}")).collect::<Vec<_>>().join(", "));
    }
    Some(s)
}

pub fn learn(q: &str) -> String {
    let q = q.trim();
    if q.is_empty() {
        return index();
    }
    if let Some((_, t)) = TOPICS.iter().find(|t| t.0 == q || t.0.strip_suffix('s') == Some(q)) {
        return body(t);
    }
    if let Some(e) = explain(q) {
        return format!("{e}\n");
    }
    if let Some(v) = q.split_whitespace().map(name).collect::<Option<Vec<_>>>() {
        return v.concat();
    }
    let v = search(q);
    if v.is_empty() {
        return format!("nothing matches\n{}", index());
    }
    // The best topic in full, a second one only when it fits almost as well.
    let full = if v.len() > 1 && v[1].0 >= v[0].0 * 0.6 { 2 } else { 1 };
    let mut s = v[..full].iter().map(|t| body(t.1)).collect::<Vec<_>>().join("\n");
    if v.len() > full {
        s += "\nMaybe also, with kin learn TOPIC:\n";
        for t in v[full..].iter().take(3) {
            s += &format!("  {}\n", title(t.1));
        }
    }
    s
}

/// The same code as a text that lives as long as the program.
pub fn code(code: &str) -> &'static str {
    ERRORS.lines().filter_map(|l| l.split(' ').next()).find(|c| *c == code).unwrap_or("E000")
}

pub fn explain(code: &str) -> Option<&'static str> {
    let code = code.to_uppercase();
    ERRORS.lines().find(|l| l.split(' ').next() == Some(&code))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        for n in BUILTINS.iter().chain(STR_METHODS).map(|b| b.0).chain(LIST_METHODS.iter().copied()).filter(|n| !["kui.move", "kin.host", "dll.plain", "dll.whole"].contains(n) && !n.starts_with("dll.call")) {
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
