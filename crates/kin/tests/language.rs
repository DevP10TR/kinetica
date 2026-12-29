use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const KIN: &str = env!("CARGO_BIN_EXE_kin");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
/// Runs kin and returns stdout, stderr and success.
fn kin(args: &[&str], input: &str) -> (String, String, bool) {
    let mut c = Command::new(KIN);
    c.args(args).current_dir(root()).env("KIN_LEAKS", "1").env("KIN_SCREEN", "40x10 wait200");
    let mut p = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let o = p.wait_with_output().unwrap();
    let t = |b: Vec<u8>| String::from_utf8(b).unwrap().replace("\r\n", "\n");
    (t(o.stdout), t(o.stderr), o.status.success())
}

#[test]
fn programs_print_what_they_should_and_free_everything() {
    let mut n = 0;
    for f in std::fs::read_dir(root().join("tests/run")).unwrap().flatten() {
        let p = f.path();
        if p.extension().is_some_and(|e| e == "kin") {
            let (out, err, ok) = kin(&["run", p.to_str().unwrap()], "");
            let want = std::fs::read_to_string(p.with_extension("out")).unwrap().replace("\r\n", "\n");
            assert_eq!(out, want, "{p:?}\n{err}");
            assert!(ok);
            assert_eq!(err, "live objects: 0\n", "{p:?}");
            n += 1;
        }
    }
    assert!(n > 0);
}

#[test]
fn errors_are_exact() {
    for f in std::fs::read_dir(root().join("tests/errors")).unwrap().flatten() {
        let p = f.path();
        let name = p.to_str().unwrap();
        let src = std::fs::read_to_string(&p).unwrap();
        let want = src.lines().next().unwrap().strip_prefix("# expect: ").unwrap().replace("FILE", name);
        let (out, err, ok) = kin(&["run", name], "");
        assert!(!ok, "{name} should fail");
        let all = out + &err;
        assert_eq!(all.lines().next().unwrap_or(""), want, "{name}\n{all}");
    }
}

#[test]
fn calculator_works() {
    let input = "2 + 3 * 4\n(2 + 3) * -4\nans / 8\n1 / 0\n2 +\n7 )\n0.1 + 0.2\nexit\n";
    let (out, err, _) = kin(&["run", "examples/calculator.kin"], input);
    let got: Vec<&str> = out.lines().skip(1).collect();
    assert_eq!(
        got,
        [
            "> 14.0",
            "> -20.0",
            "> -2.5",
            "> error: cannot divide by zero",
            "> error: unexpected end",
            "> error: unexpected )",
            "> 0.30000000000000004",
            "> "
        ][..got.len()]
    );
    assert!(got.len() >= 7);
    assert_eq!(err, "live objects: 0\n");
}

#[test]
fn guessing_game_ends() {
    let input: String = (1..=100).map(|n| format!("{n}\n")).collect();
    let (out, _, ok) = kin(&["run", "examples/guess.kin"], &input);
    assert!(ok && out.contains("Yes!"), "{out}");
}

#[test]
fn shell_keeps_state_and_survives_errors() {
    let input = "x = 2\nto twice(n: int) -> int\n    give n * 2\n\ntwice(x) + 1\nxs = [1, 2]\nxs.push(x)\nxs\nxs[9]\ny = xs[7]\ny\nx = \"now text\"\nx\nto twice(n: int) -> int\n    give n * 20\n\ntwice(2)\neach i in 0..2\n    say(i)\n\n1 / 0\n\"still here\"\n";
    let (out, _, ok) = kin(&[], input);
    assert!(ok);
    let want = "5\n[1, 2, 2]\nR03 shell:1:1 index 9 is outside a list of length 3\nR03 shell:1:5 index 7 is outside a list of length 3\nno command `y`; `help` shows them all\n\"now text\"\n40\n0\n1\nR02 shell:1:1 division by zero\n\"still here\"\n";
    let out: String = out.lines().filter(|l| !l.starts_with("live objects")).map(|l| format!("{l}\n")).collect();
    assert_eq!(out, want);
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kin-test-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// Windows may hold a file for a moment after its program has ended.
fn gone(d: PathBuf) {
    for _ in 0..100 {
        if std::fs::remove_dir_all(&d).is_ok() || !d.exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
fn kin_in(dir: &PathBuf, args: &[&str]) -> (String, bool) {
    let o = Command::new(KIN).args(args).current_dir(dir).output().unwrap();
    (String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap(), o.status.success())
}

#[test]
fn live_reports_before_the_file_is_finished() {
    use std::io::{BufRead, BufReader};
    let d = scratch("live");
    let mut p = Command::new(KIN)
        .args(["live", "--stream", "a.kin"])
        .current_dir(&d)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut i = p.stdin.take().unwrap();
    let mut o = BufReader::new(p.stdout.take().unwrap()).lines();
    // `later` does not exist yet, which is fine. The wrong type is not.
    i.write_all(b"start\n    later()\n    x: int = \"a\"\n    say(x)\n").unwrap();
    i.flush().unwrap();
    assert_eq!(o.next().unwrap().unwrap(), "E204 a.kin:3:14 expected int, got text");
    assert!(!d.join("a.kin").exists(), "the file is written at the end");
    i.write_all(b"\nto later()\n    say(1)\n").unwrap();
    drop(i);
    assert_eq!(o.next().unwrap().unwrap(), "  fix F1: parse_int(...) ?? 0");
    assert!(o.next().is_none(), "nothing is repeated");
    assert!(!p.wait().unwrap().success());
    assert_eq!(kin_in(&d, &["fix", "F1"]), ("OK\n".into(), true));
    assert_eq!(kin_in(&d, &["check", "a.kin"]), ("OK\n".into(), true));
    gone(d);
}

#[test]
fn fixes_keep_their_numbers() {
    let d = scratch("fix");
    std::fs::write(d.join("a.kin"), "to add(xs: [int])\n    xs.append(1)\n\nstart\n    count = 1\n    say(cuont)\n    y: text = 5\n    add([y.len()])\n").unwrap();
    let (out, _) = kin_in(&d, &["check", "a.kin"]);
    assert_eq!(out.matches("fix F").count(), 3, "{out}");
    let (out, _) = kin_in(&d, &["fix", "F2"]);
    assert!(!out.contains("cuont") && out.contains("fix F3: text(...)"), "{out}");
    let (out, ok) = kin_in(&d, &["fix", "F3"]);
    assert!(!ok && out.contains("fix F1"), "{out}");
    let (out, ok) = kin_in(&d, &["fix", "F2"]);
    assert!(!ok && out.contains("does not exist"), "{out}");
    // A chain: append -> push -> `mut` parameter -> `mut` at the call.
    std::fs::write(d.join("b.kin"), "def add(xs: [int])\n    xs.append(1)\n\nstart:\n    a = [1]\n    add(a)\n    say(a.length)\n").unwrap();
    assert_eq!(kin_in(&d, &["fix", "b.kin"]), ("OK\n".into(), true));
    let want = "to add(mut xs: [int])\n    xs.push(1)\n\nstart\n    a = [1]\n    add(mut a)\n    say(a.len)\n";
    assert_eq!(std::fs::read_to_string(d.join("b.kin")).unwrap(), want);
    gone(d);
}

/// `kin short` and `kin nice` give the same program, and `nice` gives back what was written.
#[test]
fn both_forms_are_one_program() {
    let d = scratch("form");
    let src = "# Points.\nthing Point\n    x: int\n    y: int = 7   # a note\n\nthing Size\n    w: int\n    len: int\n\nto sign(n: int) -> text\n    if n < 0\n        give \"minus\"\n    else if n == 0\n        give \"zero\"\n    # The rest.\n    give \"plus\"\n\nstart\n    s = Size(w: 1, len: 2)\n    xs = [\n        1,  # one\n        2,\n    ]\n    match xs.len()\n        2\n            say sign(-3), -xs[0] - 1, s.len\n        else\n            say \"no\"\n    say xs.slice(0, 1), xs.slice(1, 2), xs.first() ?? 0\n    word = xs.len() > 1 ? \"many\" : \"one\"\n    say word.upper(), xs.map(to(x) x * 2)\n";
    std::fs::write(d.join("a.kin"), src).unwrap();
    let (short, ok) = kin_in(&d, &["short", "a.kin"]);
    let want = "# Points.\nthing Point\n x:int\n y:int=7 # a note\n\nthing Size(w:int,len:int)\n\nto sign(n:int)->text\n if n<0:give \"minus\"\n else if n==0:give \"zero\"\n # The rest.\n give \"plus\"\n\nstart\n s=Size(w:1,len:2)\n xs=[1,  # one\n  2,]\n match xs.len()\n  2:say sign(-3),-xs[0]-1,s.len\n  else:say \"no\"\n say xs[..1],xs[1..2],xs.first??0\n word=xs.len()>1?\"many\":\"one\"\n say word.upper,xs.map(to(x) x*2)\n";
    assert_eq!((short.as_str(), ok), (want, true));
    let (first, _) = kin_in(&d, &["run", "a.kin"]);
    assert_eq!(first, "minus -2 2\n[1] [2] 1\nMANY [2, 4]\n");
    assert_eq!(kin_in(&d, &["short", "a.kin", "-w"]), (String::new(), true));
    assert_eq!(kin_in(&d, &["run", "a.kin"]).0, first);
    assert_eq!(kin_in(&d, &["nice", "a.kin", "-w"]), (String::new(), true));
    assert_eq!(kin_in(&d, &["run", "a.kin"]).0, first);
    assert_eq!(kin_in(&d, &["short", "a.kin"]).0, want);
    // Every program of the project can be written both ways.
    for dir in ["examples", "examples/deepseek", "terminal", "compiler", "docs", "crates/kin/lib"] {
        for f in std::fs::read_dir(root().join(dir)).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "kin")) {
            let f = f.to_str().unwrap();
            for w in ["short", "nice"] {
                let (out, err, ok) = kin(&[w, f], "");
                assert!(ok, "{w} {f}: {out}{err}");
            }
        }
    }
    gone(d);
}

#[test]
fn one_function_can_be_read_and_replaced() {
    let d = scratch("edit");
    let f = d.join("a.kin");
    let f = f.to_str().unwrap();
    std::fs::write(f, "# A file.\nuse maths\n\n# Twice.\nto two(x: int) -> int\n    give x * 2\n\n# Three times.\nto three(x: int) -> int\n    give x * 3\n\nstart\n    say two(2), three(2)\n").unwrap();
    let text = || std::fs::read_to_string(f).unwrap();
    assert_eq!(kin(&["read", f], "").0, "2 use maths\n5 to two(x: int) -> int\n9 to three(x: int) -> int\n12 start\n");
    assert_eq!(kin(&["read", f, "two"], "").0, "# Twice.\nto two(x: int) -> int\n    give x * 2\n");
    assert!(kin(&["read", f, "twoo"], "").1.contains("did you mean `two`"));
    // A changed one, a new one, and a new `use`.
    assert_eq!(kin(&["edit", f], "use lists\nto two(x: int) -> int\n    give x + x\nto four(x: int) -> int: give x * 4").0, "OK\n");
    assert_eq!(text(), "# A file.\nuse maths\nuse lists\n\n# Twice.\nto two(x: int) -> int\n    give x + x\n\n# Three times.\nto three(x: int) -> int\n    give x * 3\n\nstart\n    say two(2), three(2)\n\nto four(x: int) -> int: give x * 4\n");
    // Broken code changes nothing.
    let before = text();
    let (out, _, ok) = kin(&["edit", f], "to two(x: int) -> int\n    give x +\n");
    assert!(!ok && out.contains("input:2:13") && out.contains("not written"), "{out}");
    assert_eq!(text(), before);
    // An error in another place is told at once.
    let (out, _, ok) = kin(&["edit", f, "drop", "three"], "");
    assert!(!ok && out.contains("E219"), "{out}");
    assert!(!text().contains("three(x"));
    gone(d);
}

/// The short ways of writing give the same as the long ones, in both kinds of programs.
#[test]
fn functions_are_values_and_errors_go_up() {
    let d = scratch("values");
    std::fs::write(d.join("a.kin"), include_str!("values.kin")).unwrap();
    let want = include_str!("values.out").replace('\r', "");
    assert_eq!(kin_in(&d, &["run", "a.kin"]), (want.clone(), true));
    let o = std::process::Command::new(KIN).current_dir(&d).args(["run", "a.kin"]).env("KIN_LEAKS", "1").output().unwrap();
    let all = String::from_utf8_lossy(&[o.stdout, o.stderr].concat()).into_owned();
    assert!(all.contains("live objects: 0"), "{all}");
    let exe = d.join("a.exe");
    assert!(kin_in(&d, &["build", "a.kin", "-o", exe.to_str().unwrap()]).1);
    let o = std::process::Command::new(&exe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout), want);
    for (code, src) in [
        ("E236 b.kin:2:10", "to f() -> int\n    give parse_int(\"\")?\n\nstart\n    say f()\n"),
        ("E236 b.kin:2:23", "start\n    say [1].map(to(x) parse_int(\"1\")?)\n"),
        ("E204 b.kin:2:9", "start\n    say 3?\n"),
        ("E301 b.kin:4:9", "start\n    n = 1\n    to f()\n        n = 2\n    f()\n"),
        ("E215 b.kin:2:14", "start\n    to f(mut x: int)\n        x = 2\n"),
        ("E206 b.kin:2:8", "start\n    to f(x: int) -> int\n        if x > 1: give 2\n    say f(1)\n"),
        ("E219 b.kin:3:9", "start\n    xs = [1]\n    say xs[0](2)\n"),
        ("E227 b.kin:2:9", "start\n    t = bg ask(\"a\")\n    say t.wait\n"),
        ("E212 b.kin:3:9", "start\n    fs = [to(x: int) x]\n    say fs[0](1, 2)\n"),
    ] {
        std::fs::write(d.join("b.kin"), src).unwrap();
        let (out, ok) = kin_in(&d, &["check", "b.kin"]);
        assert!(!ok && out.starts_with(code), "{src}\n{out}");
    }
    // In `start` the program stops and says why.
    std::fs::write(d.join("b.kin"), "start\n    t = bg read_file(\"no\")\n    if t.wait == none: say \"no file\"\n    say parse_int(\"7\")?\n    say read_file(\"nofile\")?\n").unwrap();
    let o = std::process::Command::new(KIN).current_dir(&d).args(["run", "b.kin"]).output().unwrap();
    assert!(!o.status.success());
    assert_eq!(String::from_utf8_lossy(&o.stdout).lines().collect::<Vec<_>>(), ["no file", "7"]);
    assert!(String::from_utf8_lossy(&o.stderr).starts_with("R13 b.kin:5:9 there is no value: nofile"), "{}", String::from_utf8_lossy(&o.stderr));
    gone(d);
}

#[test]
fn short_notation_works() {
    let d = scratch("notation");
    std::fs::write(d.join("a.kin"), include_str!("notation.kin")).unwrap();
    let want = include_str!("notation.out").replace('\r', "");
    assert_eq!(kin_in(&d, &["run", "a.kin"]), (want.clone(), true));
    assert_eq!(kin_in(&d, &["test", "a.kin"]).1, true);
    let exe = d.join("a.exe");
    assert!(kin_in(&d, &["build", "a.kin", "-o", exe.to_str().unwrap()]).1);
    let o = std::process::Command::new(&exe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout), want);
    for (code, src) in [
        ("E112", "start\n    if true:\n        say 1\n"),
        ("E121", "start\n    s = \"abc\"\n    say s[0:2]\n"),
        ("E204", "start\n    x = 1 > 0 ? \"a\" : 2\n    say x\n"),
        ("E110", "start\n    x = 1 > 0 ? \"a\"\n    say x\n"),
        ("E207", "start\n    xs = [1]\n    xs.len\n"),
        ("E218", "start\n    xs = [1]\n    say xs.size\n"),
    ] {
        std::fs::write(d.join("b.kin"), src).unwrap();
        let (out, ok) = kin_in(&d, &["check", "b.kin"]);
        assert!(!ok && out.starts_with(code), "{src}\n{out}");
    }
    gone(d);
}

#[test]
fn hook_is_silent_when_fine() {
    let d = scratch("hook");
    for (src, code) in [("start\n    say(1)\n", 0), ("start\n    say(z)\n", 2)] {
        let f = d.join("a.kin");
        std::fs::write(&f, src).unwrap();
        let json = format!("{{\"tool_input\":{{\"file_path\":\"{}\"}}}}", f.to_str().unwrap().replace('\\', "\\\\"));
        let mut p = Command::new(KIN).arg("hook").current_dir(&d).stdin(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
        let o = p.wait_with_output().unwrap();
        assert_eq!(o.status.code(), Some(code));
        assert_eq!(o.stderr.is_empty(), code == 0);
    }
    gone(d);
}

/// Built programs must behave exactly like `kin run`, errors included.
#[test]
fn built_programs_match_run() {
    let d = scratch("build");
    let mut files = vec![];
    for dir in ["tests/run", "tests/errors"] {
        for f in std::fs::read_dir(root().join(dir)).unwrap().flatten() {
            let p = f.path();
            let n = p.file_name().unwrap().to_str().unwrap().to_string();
            if n.ends_with(".kin") && !n.starts_with("e_") {
                files.push(p);
            }
        }
    }
    assert!(files.len() > 5);
    std::thread::scope(|s| {
        for p in &files {
            let d = &d;
            s.spawn(move || {
                let exe = d.join(p.file_stem().unwrap()).with_extension("exe");
                let (out, err, ok) = kin(&["build", p.to_str().unwrap(), "-o", exe.to_str().unwrap()], "");
                assert!(ok, "{p:?}: {out}{err}");
                let o = Command::new(&exe).env("KIN_LEAKS", "1").env("KIN_SCREEN", "40x10 wait200").output().unwrap();
                let (out, err, ok) = kin(&["run", p.to_str().unwrap()], "");
                let t = |b: Vec<u8>| String::from_utf8(b).unwrap().replace("\r\n", "\n");
                assert_eq!((t(o.stdout), t(o.stderr), o.status.success()), (out, err, ok), "{p:?}");
            });
        }
    });
    gone(d);
}

/// Drives the file manager through a script of keys and reads its frames.
#[test]
fn file_manager_works() {
    let d = scratch("files");
    let w = d.join("work");
    std::fs::create_dir_all(w.join("alpha/inner")).unwrap();
    std::fs::write(w.join("alpha/deep.txt"), "deep text\n").unwrap();
    std::fs::write(w.join("notes.txt"), "first line\nsecond line\n").unwrap();
    std::fs::write(w.join("zażółć.md"), "# Nagłówek\n").unwrap();
    let exe = d.join("files.exe");
    let (out, err, ok) = kin(&["build", "examples/files.kin", "-o", exe.to_str().unwrap()], "");
    assert!(ok, "{out}{err}");
    let go = |keys: &str| -> String {
        let o = Command::new(&exe).arg(&w).env("KIN_SCREEN", format!("90x16 {keys}")).env("KIN_LEAKS", "1").output().unwrap();
        let (out, err) = (String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap());
        assert!(o.status.success(), "{keys}: {out}\n{err}");
        if keys.ends_with(" q") {
            assert_eq!(err.trim(), "live objects: 0", "{keys}");
        }
        out
    };
    // The window is still opening in the second frame, and fully open later.
    let first = go("wait1 print q");
    let full = go("wait40 print q");
    let edge = |s: &str| s.lines().next().unwrap().find('╮').unwrap();
    assert!(edge(&first) < edge(&full), "{first}\n{full}");
    for t in ["alpha", "folder", "notes.txt", "zażółć.md", "3 items", "Name"] {
        assert!(full.contains(t), "{t}\n{full}");
    }
    assert!(go("down wait30 print q").contains("second line"));
    let inside = go("enter wait30 print q");
    assert!(inside.contains("inner") && inside.contains("deep.txt") && !inside.contains("notes.txt"), "{inside}");
    // Going back selects the directory we came from.
    assert!(go("enter wait2 backspace wait30 print q").contains("2 items"));
    let filtered = go("/ n o t wait30 print enter wait2 q");
    assert!(filtered.contains("Filter: not") && !filtered.contains("alpha"), "{filtered}");
    // Row 0 is the header line at y = 1, so y = 3 is the second entry.
    assert!(go("wait30 @5,3 wait2 print q").contains("first line"));

    go("n m a d e enter wait2 q");
    assert!(w.join("made").is_dir());
    let bad = go("n a : b enter wait2 print q");
    assert!(bad.contains("not allowed"), "{bad}");
    go("end r backspace backspace backspace . t x t enter wait2 q");
    assert!(w.join("zażółć.txt").exists());
    // Renaming never overwrites another file.
    std::fs::write(w.join("aaa.txt"), "keep").unwrap();
    std::fs::write(w.join("aab.txt"), "other").unwrap();
    let r = go("/ a a b enter r backspace backspace backspace backspace backspace a . t x t enter wait2 print q");
    assert!(r.contains("cannot do that"), "{r}");
    assert_eq!(std::fs::read_to_string(w.join("aaa.txt")).unwrap(), "keep");
    // Deleting asks first, and does not remove a directory that has content.
    go("/ a a b enter d x wait2 q");
    assert!(w.join("aab.txt").exists());
    go("/ a a b enter d y wait2 q");
    assert!(!w.join("aab.txt").exists());
    assert!(go("d y wait2 print q").contains("cannot delete"));
    assert!(w.join("alpha/deep.txt").exists());
    // Any size of terminal is fine.
    let o = Command::new(&exe).arg(&w).env("KIN_SCREEN", "3x2 down n x esc wait30 q").output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    gone(d);
}

/// A window driven by a script gives the same in both engines.
#[test]
fn windows_follow_a_script() {
    let d = scratch("window");
    let f = d.join("w.kin");
    let src = "start\n    draw.open(\"T\", 300, 200)\n    x = 0.0\n    while draw.show()\n        k = draw.key()\n        if k != \"\"\n            say(\"key\", k)\n        \
               if k == \"q\"\n            break\n        if draw.held(\"right\")\n            x += 10.0\n        if draw.clicked()\n            say(draw.mouse_x(), draw.mouse_y())\n        \
               draw.clear(\"black\")\n        draw.rect(x, 0, 100, 200, \"red\")\n    say(x, draw.width(), draw.height())\n";
    std::fs::write(&f, src).unwrap();
    let exe = d.join("w.exe");
    let (out, err, ok) = kin(&["build", f.to_str().unwrap(), "-o", exe.to_str().unwrap()], "");
    assert!(ok, "{out}{err}");
    let go = |c: &mut Command, script: &str| {
        let o = c.env("KIN_LEAKS", "1").env("KIN_WINDOW", script).output().unwrap();
        (String::from_utf8(o.stdout).unwrap().replace("\r\n", "\n"), String::from_utf8(o.stderr).unwrap().replace("\r\n", "\n"))
    };
    let script = "200x100 hold:right wait4 release:right @7,9 ctrl+c look q";
    let a = go(&mut Command::new(&exe), script);
    assert_eq!(a, go(Command::new(KIN).args(["run", f.to_str().unwrap()]), script));
    assert_eq!(a.1, "live objects: 0\n");
    let lines: Vec<&str> = a.0.lines().collect();
    assert_eq!(lines[0], "7.0 9.0");
    assert_eq!(lines[1], "key ctrl+c");
    assert_eq!(lines[2], format!("{}{}{}", "k".repeat(20), "r".repeat(40), "k".repeat(20)));
    assert_eq!(&lines[lines.len() - 2..], ["key q", "50.0 200.0 100.0"]);
    assert!(go(&mut Command::new(&exe), "close").0.starts_with("0.0 "));
    gone(d);
}

/// Commands of the system and of `kin` work between lines of code.
#[test]
fn shell_runs_commands() {
    let d = scratch("commands");
    std::fs::create_dir_all(d.join("a b")).unwrap();
    std::fs::write(d.join("hi.kin"), "start\n    say(\"file\", args())\n").unwrap();
    std::fs::write(d.join("act.bat"), "@set FROMBAT=yes\r\n").unwrap();
    let input = "x = 2\nhi.kin a \"b c\"\nrun hi.kin\ncd a b\ncd\ncd ..\necho one|findstr o\nset QQ=5\necho %QQ%\nact\necho %FROMBAT%\n$env:ZZ = \"zz\"\necho %ZZ%\nx + 2\nnosuch --x\ncd nowhere\ncheck hi.kin\nadd new\ncopy hi.kin new\ngo new\nrun hi.kin\nshow hi.kin | findstr say\ncopy hi.kin\nshow\nup\ncd\nadd new\ngo back\nup\nshow nothing\nscan = 7\nscan\n$v = 41\nfunction twice($x) {\n  $x * 2\n}\n$v + 1\ntwice 21\n$env:QQ\nSet-Location new; $env:NEW = 8\ncd\necho %NEW%\n";
    // This is what `kin do` allows for agents.
    let mut p = Command::new(KIN).current_dir(&d).env("KIN_ALL", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let o = p.wait_with_output().unwrap();
    let out: Vec<String> = String::from_utf8(o.stdout).unwrap().lines().map(|l| l.trim_end().to_string()).collect();
    let want = ["file [\"a\", \"b c\"]", "file []", "DIR", "one", "5", "yes", "zz", "4", "no command `nosuch`", "no folder `nowhere`", "OK", "new\\hi.kin", "file []", "    say(", "hi 2.kin", "hi 2.kin 30", "hi.kin 30", "BACK", "`new` already", "there is no file or folder `nothing`", "7", "42", "42", "5", "NEW", "8"];
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(out.len(), want.len(), "{out:?} {err}");
    for (o, w) in out.iter().zip(want) {
        assert!(if w == "DIR" { o.ends_with("a b") } else if w == "NEW" { o.ends_with("new") } else if w == "BACK" { !o.ends_with("new") && o.contains(':') } else { o.starts_with(w) }, "{o} instead of {w}");
    }
    gone(d);
}

/// The shell of a person has commands of its own, and only the programs that were added.
#[test]
fn our_shell_is_its_own() {
    let d = scratch("ownshell");
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("a.txt"), "one kin\ntwo\nthree kin\n").unwrap();
    std::fs::write(d.join("hello.bat"), "@echo hello %1\r\n").unwrap();
    let input = "dir\nipconfig\nGet-Date\ngit status\nnosuchthing a\ncd src\nmove a.txt src\nname src\\a.txt b.txt\nfind KIN\nfiles b.t\nshow src\\b.txt | find two\nfind kin src > c.txt\nfind three c.txt\nset QQ = 5\nset QQ\nlink hi = hello.bat\nhi Ann\nhi Ann | find hello\nbg hi Bob\nwait\nbg npm start\nlink dir = x y z\nend nosuchprogram\nx = 2\nx + 1\nsize = 4\nsize + x\nsize src\n";
    let mut p = Command::new(KIN).current_dir(&d).env("KIN_LINKS", d.join("links.txt")).env_remove("KIN_ALL").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let o = p.wait_with_output().unwrap();
    let out: Vec<String> = String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim_end().to_string()).collect();
    let all = out.join("\n");
    for w in [
        "no command `dir`; here it is `show`", "no command `ipconfig`; here it is `net`", "no command `Get-Date`", "no command `nosuchthing`", "no command `cd`; here it is `go FOLDER`", "src\\a.txt", "src\\b.txt",
        "src\\b.txt:1: one kin", "src\\b.txt:3: three kin", "two", "c.txt:2: src\\b.txt:3: three kin", "5", "hello Ann", "no program `nosuchprogram` is running", "3", "6",
    ] {
        assert!(out.iter().any(|l| l.starts_with(w)), "{w} is not in\n{all}");
    }
    assert_eq!(out.iter().filter(|l| *l == "hello Ann").count(), 2, "{all}");
    assert!(all.contains("hello Bob"), "{all}");
    assert!(String::from_utf8_lossy(&o.stderr).is_empty());
    gone(d);
}

/// KIN_WEB drives the web server with no sockets at all.
#[test]
fn web_scripted_requests_work() {
    let d = scratch("webscript");
    let f = d.join("web.kin");
    let src = "start\n    if not web.open(8080)\n        say(\"no\")\n        exit(1)\n    while web.next()\n        \
               if web.match(\"/item/:id\")\n            web.send(\"<p>\" + web.escape(web.part(\"id\")) + \" \" + web.query(\"x\") + \"</p>\")\n        \
               else if web.method() == \"POST\" and web.path() == \"/add\"\n            web.set_cookie(\"last\", web.form(\"name\"))\n            web.status(303)\n            web.redirect(\"/list\")\n        \
               else if web.path() == \"/api\"\n            web.send_json(\"{\\\"ok\\\":true}\")\n        \
               else if web.path() == \"/silent\"\n            say(\"left without an answer\")\n        \
               else\n            web.status(404)\n            web.send_text(\"nope\")\n    web.close()\n";
    std::fs::write(&f, src).unwrap();
    let script = "GET /item/3?x=hello+world ; POST /add name=tea&price=2 ; GET /api ; GET /silent ; GET /elsewhere";
    let o = Command::new(KIN).args(["run", f.to_str().unwrap()]).current_dir(root()).env("KIN_LEAKS", "1").env("KIN_WEB", script).output().unwrap();
    let out = String::from_utf8(o.stdout).unwrap().replace("\r\n", "\n");
    let err = String::from_utf8(o.stderr).unwrap().replace("\r\n", "\n");
    let want = "GET /item/3?x=hello+world -> 200 text/html; charset=utf-8\n<p>3 hello world</p>\n\
                POST /add -> 303 text/plain; charset=utf-8\n\
                GET /api -> 200 application/json; charset=utf-8\n{\"ok\":true}\n\
                left without an answer\nGET /silent -> 404 text/plain; charset=utf-8\nnot found\n\
                GET /elsewhere -> 404 text/plain; charset=utf-8\nnope\n";
    assert_eq!(out, want);
    assert!(o.status.success());
    assert_eq!(err, "live objects: 0\n");
    gone(d);
}

/// Reads one HTTP response; `with_body` is false for HEAD.
fn read_http(s: &mut std::net::TcpStream, buf: &mut Vec<u8>, with_body: bool) -> (u16, String, String) {
    use std::io::Read;
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let n = s.read(&mut tmp).unwrap();
        assert!(n > 0, "connection closed before the response head");
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end - 4]).into_owned();
    let mut lines = head.split("\r\n");
    let status: u16 = lines.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
    let headers: Vec<String> = lines.map(|l| l.to_ascii_lowercase()).collect();
    let flat = headers.join("\n");
    let len: usize = headers.iter().find_map(|l| l.strip_prefix("content-length: ")).map(|v| v.trim().parse().unwrap()).unwrap_or(0);
    let want = head_end + if with_body { len } else { 0 };
    while buf.len() < want {
        let n = s.read(&mut tmp).unwrap();
        assert!(n > 0, "connection closed before the body");
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = String::from_utf8_lossy(&buf[head_end..want]).into_owned();
    buf.drain(..want);
    (status, flat, body)
}

/// A program that ends with the test, also when the test fails.
struct Running(Option<std::process::Child>);
impl Drop for Running {
    fn drop(&mut self) {
        if let Some(mut c) = self.0.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// A real server on 127.0.0.1: HEAD, keep-alive, files, cookies, a broken request and two clients at once.
#[test]
fn web_server_answers_real_clients() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;
    let d = scratch("websrv");
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    std::fs::write(d.join("data.txt"), "hello file\n").unwrap();
    let src = format!(
        "start\n    if not web.open({port})\n        say(\"busy\")\n        exit(1)\n    say(\"ready\")\n    while web.next()\n        \
         if web.path() == \"/quit\"\n            web.send_text(\"bye\")\n            break\n        \
         else if web.match(\"/hello/:name\")\n            web.send(\"<h1>\" + web.escape(web.part(\"name\")) + \"</h1>\")\n        \
         else if web.match(\"/f/:name\")\n            if not web.send_file(web.part(\"name\"))\n                web.status(404)\n                web.send_text(\"no file\")\n        \
         else if web.path() == \"/escape1\"\n            if not web.send_file(\"../secret.txt\")\n                web.status(404)\n                web.send_text(\"no file\")\n        \
         else if web.path() == \"/escape2\"\n            if not web.send_file(\"C:/Windows/win.ini\")\n                web.status(404)\n                web.send_text(\"no file\")\n        \
         else if web.path() == \"/cookie\"\n            if web.cookie(\"sid\") == \"42\" and web.header(\"x-token\") == \"abc\"\n                web.set_cookie(\"seen\", \"yes\\r\\nSet-Cookie: bad=1\")\n                web.send_text(\"ok\")\n            else\n                web.status(403)\n                web.send_text(\"bad\")\n        \
         else\n            web.status(404)\n            web.send_text(\"nope\")\n    web.close()\n    say(\"closed\")\n"
    );
    std::fs::write(d.join("srv.kin"), src).unwrap();
    let mut child = Running(Some(Command::new(KIN)
        .args(["run", "srv.kin"])
        .current_dir(&d)
        .env("KIN_LEAKS", "1")
        .env_remove("KIN_WEB")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()));
    let mut s = None;
    for _ in 0..100 {
        if let Ok(c) = TcpStream::connect(("127.0.0.1", port)) {
            s = Some(c);
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut s = s.expect("the server did not open the port");
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut buf: Vec<u8> = Vec::new();
    let send = |s: &mut TcpStream, text: &str| {
        s.write_all(text.as_bytes()).unwrap();
        s.flush().unwrap();
    };

    // A broken request line gets 400 and does not stop the server.
    send(&mut s, "BROKEN\r\n\r\n");
    let (st, _, body) = read_http(&mut s, &mut buf, true);
    assert_eq!((st, body.trim()), (400, "bad request line"));

    // A slow client does not block another one.
    let mut slow = TcpStream::connect(("127.0.0.1", port)).unwrap();
    slow.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    send(&mut slow, "GET /hello/");
    std::thread::sleep(Duration::from_millis(200));
    let mut fast = TcpStream::connect(("127.0.0.1", port)).unwrap();
    fast.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    send(&mut fast, "GET /hello/Ania HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    let mut fbuf: Vec<u8> = Vec::new();
    let (st, h, body) = read_http(&mut fast, &mut fbuf, true);
    assert_eq!(st, 200);
    assert!(h.contains("content-type: text/html; charset=utf-8"), "{h}");
    assert_eq!(body, "<h1>Ania</h1>");
    send(&mut slow, "Slow HTTP/1.0\r\n\r\n");
    let mut sbuf: Vec<u8> = Vec::new();
    let (st, _, body) = read_http(&mut slow, &mut sbuf, true);
    assert_eq!((st, body.as_str()), (200, "<h1>Slow</h1>"));

    // HEAD sends the length but no body.
    let mut hs = TcpStream::connect(("127.0.0.1", port)).unwrap();
    hs.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    send(&mut hs, "HEAD /hello/Bob HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    let mut hbuf: Vec<u8> = Vec::new();
    let (st, h, _) = read_http(&mut hs, &mut hbuf, false);
    assert_eq!(st, 200);
    assert!(h.contains("content-length: 12"), "{h}");
    let mut extra = [0u8; 16];
    assert_eq!(hs.read(&mut extra).unwrap(), 0, "HEAD must not send a body");

    // Two requests on one keep-alive connection.
    let mut ka = TcpStream::connect(("127.0.0.1", port)).unwrap();
    ka.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    send(&mut ka, "GET /hello/One HTTP/1.1\r\nHost: localhost\r\n\r\nGET /hello/Two HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    let mut kbuf: Vec<u8> = Vec::new();
    let (st, h, body) = read_http(&mut ka, &mut kbuf, true);
    assert_eq!((st, body.as_str()), (200, "<h1>One</h1>"));
    assert!(h.contains("connection: keep-alive"), "{h}");
    let (st, _, body) = read_http(&mut ka, &mut kbuf, true);
    assert_eq!((st, body.as_str()), (200, "<h1>Two</h1>"));

    // Cookies and headers go in and out; a line break in a cookie value is removed.
    s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    send(&mut s, "GET /cookie HTTP/1.1\r\nHost: localhost\r\nCookie: sid=42\r\nX-Token: abc\r\nConnection: close\r\n\r\n");
    buf.clear();
    let (st, h, body) = read_http(&mut s, &mut buf, true);
    assert_eq!((st, body.as_str()), (200, "ok"));
    assert_eq!(h.lines().filter(|l| l.starts_with("set-cookie:")).count(), 1, "{h}");
    assert!(h.contains("set-cookie: seen=yesset-cookie: bad=1; path=/; httponly; samesite=lax"), "{h}");
    assert!(!h.lines().any(|l| l.starts_with("bad=1")), "{h}");

    // Files stay inside the program folder.
    let mut fs = TcpStream::connect(("127.0.0.1", port)).unwrap();
    fs.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    send(&mut fs, "GET /f/data.txt HTTP/1.1\r\nHost: localhost\r\n\r\n");
    let mut fbuf2: Vec<u8> = Vec::new();
    let (st, h, body) = read_http(&mut fs, &mut fbuf2, true);
    assert_eq!((st, body.as_str()), (200, "hello file\n"));
    assert!(h.contains("content-type: text/plain; charset=utf-8"), "{h}");
    send(&mut fs, "GET /escape1 HTTP/1.1\r\nHost: localhost\r\n\r\n");
    let (st, _, body) = read_http(&mut fs, &mut fbuf2, true);
    assert_eq!((st, body.as_str()), (404, "no file"));
    send(&mut fs, "GET /escape2 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    let (st, _, body) = read_http(&mut fs, &mut fbuf2, true);
    assert_eq!((st, body.as_str()), (404, "no file"));

    // Too many header bytes get 431.
    let mut big = TcpStream::connect(("127.0.0.1", port)).unwrap();
    big.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let long = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(40000));
    let _ = big.write_all(long.as_bytes());
    let mut bbuf: Vec<u8> = Vec::new();
    let (st, _, _) = read_http(&mut big, &mut bbuf, true);
    assert_eq!(st, 431);

    // Quit answers and closes the server.
    let mut q = TcpStream::connect(("127.0.0.1", port)).unwrap();
    q.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    send(&mut q, "GET /quit HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    let mut qbuf: Vec<u8> = Vec::new();
    let (st, _, body) = read_http(&mut q, &mut qbuf, true);
    assert_eq!((st, body.as_str()), (200, "bye"));
    let o = child.0.take().unwrap().wait_with_output().unwrap();
    let out = String::from_utf8(o.stdout).unwrap().replace("\r\n", "\n");
    let err = String::from_utf8(o.stderr).unwrap().replace("\r\n", "\n");
    assert!(o.status.success(), "{out}{err}");
    assert_eq!(out, "ready\nclosed\n");
    assert_eq!(err, "live objects: 0\n");
    gone(d);
}

/// The parts of `app` react to typing, clicks and the keyboard.
#[test]
fn apps_answer_clicks_and_keys() {
    let d = scratch("app");
    let src = "start\n    kui.open(\"T\", 400, 400)\n    text = \"\"\n    n = 0\n    on = false\n    pick = 0\n    while kui.show()\n        text = kui.input(\"Name\", text)\n        if kui.button(\"Go\")\n            n += 1\n        on = kui.check(\"On\", on)\n        pick = kui.list(\"l\", [\"a\", \"b\", \"c\"], pick, 90)\n    say(text, n, on, pick)\n";
    std::fs::write(d.join("a.kin"), src).unwrap();
    // Types into the field, presses the button with the mouse and then with the keys.
    let script = "400x400 wait2 @100,30 ż ó backspace x wait1 @100,75 wait1 enter tab space @60,190 wait2 close";
    let o = Command::new(KIN).args(["run", "a.kin"]).current_dir(&d).env("KIN_WINDOW", script).env("KIN_LEAKS", "1").output().unwrap();
    assert_eq!((String::from_utf8_lossy(&o.stdout).trim(), String::from_utf8_lossy(&o.stderr).trim()), ("żx 2 true 2", "live objects: 0"));
    gone(d);
}

/// `kin do` runs any command, keeps the exit code, and goes on in the background when it takes long.
#[test]
fn agents_run_commands() {
    let d = scratch("agents");
    std::fs::create_dir_all(&d).unwrap();
    // Jobs are kept in the temporary folder.
    let run = |a: &[&str]| {
        let o = Command::new(KIN).args(a).current_dir(&d).env("TEMP", &d).env("TMP", &d).stdin(Stdio::null()).output().unwrap();
        (String::from_utf8_lossy(&o.stdout).replace('\r', ""), o.status.code().unwrap())
    };
    let show = |a: &[&str], out: &str, code: i32| assert_eq!(run(a), (out.to_string(), code), "{a:?}");
    show(&["do", "2 + 2"], "4\n", 0);
    show(&["do", "echo hi| findstr h"], "hi\n", 0);
    show(&["do", "exit 7"], "exit 7\n", 7);
    show(&["do", "shwo"], "no command `shwo`; did you mean `show`?\nexit 127\n", 127);
    show(&["do", "add new\ngo new\nadd in\nshow"], "in\\\n", 0);
    let (o, c) = run(&["do", "each i in 0..500\n    say(i)"]);
    assert!(c == 0 && o.lines().count() == 61 && o.ends_with("499\n"), "{o}");
    let (o, _) = run(&["out", "1", "49"]);
    assert!(o.starts_with("50: 49\n") && o.lines().count() == 15, "{o}");
    let t = std::time::Instant::now();
    let (o, c) = run(&["do", "-t", "0", "ping", "-n", "60", "127.0.0.1"]);
    assert!(c == 0 && o.contains("still running as bg 2"), "{o}");
    assert!(run(&["jobs"]).0.contains("2 running  ping -n 60"));
    show(&["stop"], "", 0);
    assert!(run(&["bg"]).0.contains("2 stopped"));
    assert!(t.elapsed().as_secs() < 30);
    show(&["stop", "2"], "bg 2 has ended already\n", 1);
    show(&["out", "9"], "there is no bg 9\n", 1);
    gone(d);
}

/// A website from parts: every visitor has their own values, shared ones are kept, an error ends only one visit.
#[test]
fn websites_need_no_html() {
    let d = scratch("pages");
    std::fs::create_dir_all(&d).unwrap();
    let port = 8391;
    let src = format!("to visit()\n    n = 0\n    name = \"\"\n    while web.show()\n        web.title(\"T <{{n}}>\")\n        name = web.input(\"Name\", name)\n        if web.button(\"Add\")\n            n += 1\n            shared.push(\"names\", name)\n            name = \"\"\n        web.list(shared.list(\"names\"))\n        web.link(\"B\", \"/b\")\n        if web.path() == \"/b\"\n            web.text(text(10 / n))\n\nstart\n    say(shared.file(\"s.txt\"))\n    if args().len() > 0\n        say(web.write(\"out.html\", once))\n    else\n        web.run({port}, visit)\n\nto once()\n    web.title(\"At {{web.path()}}\")\n    web.link(\"x\", \"/x\")\n");
    std::fs::write(d.join("p.kin"), src).unwrap();
    let run = |script: &str| {
        let o = Command::new(KIN).args(["run", "p.kin"]).env("KIN_WEB", script).current_dir(&d).output().unwrap();
        String::from_utf8_lossy(&o.stdout).replace('\r', "")
    };
    assert_eq!(
        run("/ ; input Name=Ann ; click Add ; click Add"),
        "true\n> /\n/ T <0>\n# T <0>\ninput Name = \nbutton Add\nlink B -> /b\n> input Name=Ann\n- input Name = \n+ input Name = Ann\n> click Add\n- # T <0>\n- input Name = Ann\n+ # T <1>\n+ input Name = \n+ - Ann\n> click Add\n- # T <1>\n+ # T <2>\n+ -\n".replace("+ -\n", "+ - \n")
    );
    assert!(run("/").contains("- Ann\n"), "shared values are kept in the file");
    let o = Command::new(KIN).args(["run", "p.kin", "write"]).current_dir(&d).output().unwrap();
    assert!(o.status.success(), "{o:?}");
    let html = std::fs::read_to_string(d.join("out.html")).unwrap();
    assert!(html.contains("<h1>At /</h1>") && html.contains("data-p=\"/x\"") && html.contains("At /x"));

    let mut p = Command::new(KIN).args(["run", "p.kin"]).current_dir(&d).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let ask = |req: String| {
        for _ in 0..100 {
            if let Ok(mut s) = std::net::TcpStream::connect(("127.0.0.1", port)) {
                s.write_all(req.as_bytes()).unwrap();
                let mut t = String::new();
                std::io::Read::read_to_string(&mut s, &mut t).unwrap();
                return t;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("no server");
    };
    let get = |path: &str| ask(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"));
    let post = |b: String| ask(format!("POST /_kin HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{b}", b.len()));
    let id = |t: &str| t.split("SID=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let (a, b) = (id(&get("/")), id(&get("/")));
    assert!(a != b && a.len() == 32);
    let t = post(format!("s={a}&v.i%3AName=%3Cb%3E&c=b%3AAdd"));
    assert!(t.contains("<h1>T &lt;1&gt;</h1>") && t.contains("<li>&lt;b&gt;</li>"), "{t}");
    assert!(post(format!("s={b}")).contains("<h1>T &lt;0&gt;</h1>"));
    assert!(post(format!("s={b}&p=/b")).starts_with("HTTP/1.1 500"));
    assert!(post(format!("s={b}")).starts_with("HTTP/1.1 410"));
    assert!(post(format!("s={a}&p=/b")).contains("<p>10</p>"));
    assert!(get("/_kin/file?p=s.txt").starts_with("HTTP/1.1 404"));
    p.kill().unwrap();
    p.wait().unwrap();
    gone(d);
}

#[test]
fn tests_tell_only_failures() {
    let d = scratch("tests");
    std::fs::create_dir_all(d.join("lib")).unwrap();
    std::fs::write(d.join("lib/up.kin"), "to up(x: int) -> int\n    give x + 1\n\ntest \"one up\"\n    expect up(1) == 2\n").unwrap();
    let main = |n: i64| format!("use lib/up\n\nstart\n    say(up(1))\n\ntest \"main\"\n    expect up.up(2) == {n}\n");
    let run = |a: &[&str]| {
        let o = Command::new(KIN).args(a).current_dir(&d).output().unwrap();
        (String::from_utf8_lossy(&o.stdout).replace('\r', ""), o.status.code().unwrap())
    };
    std::fs::write(d.join("main.kin"), main(3)).unwrap();
    assert_eq!(run(&["test"]), ("OK 2 tests\n".into(), 0));
    assert_eq!(run(&["test", "main.kin", "main"]), ("OK 1 tests\n".into(), 0));
    assert_eq!(run(&["run", "main.kin"]), ("2\n".into(), 0));
    std::fs::write(d.join("main.kin"), main(4)).unwrap();
    assert_eq!(run(&["test", "main.kin"]), ("FAILED main\n  T01 main.kin:7:5 expected 4, got 3\n1 failed, 1 passed\n".into(), 1));
}

/// The documentation is a website in Kinetica inside of `kin.exe`; it needs no files.
#[test]
fn documentation_is_a_website() {
    let d = scratch("doc");
    std::fs::create_dir_all(&d).unwrap();
    let o = Command::new(KIN).args(["doc"]).current_dir(&d).env("KIN_WEB", "/ref/functions ; input Search=json").output().unwrap();
    let t = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success() && t.contains("functions: every built-in function") && t.contains("- link Maps") && !t.contains("- link Data "), "{t}");
}

#[test]
fn old_words_are_converted() {
    let d = scratch("convert");
    let old = "import lib/up\n\nenum Kind\n    A\n    B(n: i64)\n\nstruct P\n    name: str\n\nfn f(xs: [f64], g: fn(f64) -> bool) -> str?\n    for x in xs\n        if g(x)\n            return str(x)\n    return none\n\nfn main()\n    name = input(\"Name: \")\n    print(\"Hi {str(1)}\")\n    print(f([1.5], fn(x) x > 1.0) ?? \"-\", name)\n    print()\n    xs = [2, 1]\n    xs.sort(fn(x) -x) # fn stays\n";
    let new = "use lib/up\n\nkind Kind\n    A\n    B(n: int)\n\nthing P\n    name: text\n\nto f(xs: [num], g: to(num) -> flag) -> text?\n    each x in xs\n        if g(x)\n            give text(x)\n    give none\n\nstart\n    name = ask \"Name: \"\n    say \"Hi {text(1)}\"\n    say f([1.5], to(x) x > 1.0) ?? \"-\", name\n    say \"\"\n    xs = [2, 1]\n    xs.sort(to(x) -x) # fn stays\n";
    std::fs::write(d.join("a.kin"), old).unwrap();
    std::fs::write(d.join("a.md"), format!("fn main()\n```kin\n{old}```\n")).unwrap();
    let o = Command::new(KIN).current_dir(&d).args(["convert", "a.kin", "a.md"]).output().unwrap();
    assert!(o.status.success());
    assert_eq!(std::fs::read_to_string(d.join("a.kin")).unwrap(), new);
    assert_eq!(std::fs::read_to_string(d.join("a.md")).unwrap(), format!("fn main()\n```kin\n{new}```\n"));
}

#[test]
fn opened_programs_keep_their_window() {
    let d = scratch("open");
    std::fs::create_dir_all(d.join("a b")).unwrap();
    std::fs::write(d.join("a b/start.kin"), "start\n    $ cd > here.txt\n    say \"ready\"\n    $ exit /b 4\n").unwrap();
    let o = Command::new(KIN).current_dir(&d).args(["open", "a b/start.kin"]).stdin(Stdio::null()).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("ready") && out.contains("Stopped by an error. Enter closes this window."), "{out}");
    assert!(String::from_utf8_lossy(&o.stderr).contains(":4:5 exit 4"));
    assert!(d.join("a b/here.txt").exists());
}

#[test]
fn terminals_with_pictures_get_small_icons() {
    let d = scratch("icons");
    std::fs::write(d.join("a.kin"), "start\n    p = [\"M4 12h16\"]\n    say \"\\e[31m\" + icon(p, \"-\") + \" text\"\n    say icon(p, \"-\", size: 2)\n    say icon(p, \"-\").len()\n").unwrap();
    let run = |on: &str| {
        let o = Command::new(KIN).current_dir(&d).args(["run", "a.kin"]).env("KIN_SIXEL", on).output().unwrap();
        String::from_utf8(o.stdout).unwrap()
    };
    let out = run("1");
    // One picture for a small icon, one for each line of the larger one, and lengths stay true.
    assert_eq!(out.matches("\x1bP0;1;0q\"1;1;20;20").count(), 1, "{out:?}");
    assert_eq!(out.matches("\x1bP0;1;0q\"1;1;40;20").count(), 2);
    assert!(out.contains("#1;2;36;5;8") && out.contains("\x1b[2C text\n") && out.ends_with("\n2\n"), "{out:?}");
    assert_eq!(run("0"), "\x1b[31m-  text\n-   \n    \n2\n");
}

#[test]
fn windows_need_no_console() {
    let d = scratch("no-console");
    let kind = |name: &str, src: &str| {
        std::fs::write(d.join(name), src).unwrap();
        let (o, ok) = kin_in(&d, &["build", name, "-o", "a.exe"]);
        assert!(ok, "{o}");
        let b = std::fs::read(d.join("a.exe")).unwrap();
        b[u32::from_le_bytes(b[60..64].try_into().unwrap()) as usize + 24 + 68]
    };
    assert_eq!(kind("w.kin", "start\n    kui.open(\"A\", 200, 200)\n    while kui.show()\n        kui.text(\"x\")\n"), 2);
    assert_eq!(kind("t.kin", "start\n    say 1\n"), 3);
}

#[test]
fn screens_are_saved_as_pictures() {
    let d = scratch("save");
    let src = "start\n    draw.canvas(10, 10, 1)\n    draw.rect(0, 0, 10, 10, \"#ff0000\")\n    say draw.save(\"in.png\")\n    draw.canvas(40, 40, 1)\n    say draw.picture(0, 0, 20, 0, \"in.png\"), draw.picture(0, 0, 0, 0, \"none.png\")\n    shell.grid(\"T\")\n    while shell.next_key() != \"q\"\n        shell.fill(0, 0, 10, 3, \"on #0000ff\")\n        shell.paint(0, 0, 4, 2)\n        shell.icon(6, 0, 1, \"white\", [\"M0 12h24\"], \"-\")\n        shell.show()\n    shell.close()\n    draw.canvas(100, 60, 1)\n    draw.picture(0, 0, 0, 0, \"out.png\")\n    say draw.look(10)\n";
    std::fs::write(d.join("a.kin"), src).unwrap();
    let o = Command::new(KIN).current_dir(&d).args(["run", "a.kin"]).env("KIN_SCREEN", "10x3 wait1 save:out.png print q").output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).replace('\r', "");
    // Half of the picture is empty, there the screen shows through.
    assert_eq!(out, "saved out.png\n▀▀    -\n\n\ntrue\ntrue false\nrrbbbbkkbb\nbbbbbbbbbb\nbbbbbbbbbb\n(r red, b blue, k black)\n\n", "{}", String::from_utf8_lossy(&o.stderr));
}

/// Styles color the parts, the line at the top can go away, and a picture keeps the color under it.
#[test]
fn apps_have_styles() {
    let d = scratch("style");
    let src = "start\n    draw.canvas(20, 20, 1)\n    draw.rect(0, 0, 10, 20, \"#ff0000\")\n    say draw.save(\"half.png\")\n    kui.style(\"bar\", \"hidden\")\n    kui.style(\"page\", \"on #000000\")\n    text = \"\"\n    talk: [text] = []\n    kui.terminal(\"T\")\n    while kui.show()\n        kui.box(\"on #0000ff\")\n        say kui.picture(\"half.png\", 20)\n        kui.end()\n        text = kui.prompt(\"Ask\", text)\n        if kui.sent()\n            talk.push(text)\n            text = \"\"\n    say talk\n    draw.canvas(200, 200, 1)\n    draw.picture(0, 0, 0, 0, \"out.png\")\n    say draw.look(40)\n";
    std::fs::write(d.join("a.kin"), src).unwrap();
    let o = Command::new(KIN).current_dir(&d).args(["run", "a.kin"]).env("KIN_SCREEN", "20x10 wait3 h i shift+enter y enter wait2 save:out.png ctrl+q").output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).replace('\r', "");
    assert!(out.contains("[\"hi\\ny\"]"), "{out} {}", String::from_utf8_lossy(&o.stderr));
    // Red is the left half of the picture; its clear half and the box are blue.
    let look = &out[out.rfind(']').unwrap()..];
    assert!(look.contains("rb") && !look.contains("rk"), "{look}");
    for (part, style, want) in [("buton", "red", "there is no part `buton`"), ("button", "rond 3", "`rond` is not a word of a style"), ("button", "round x", "`round` needs a number")] {
        std::fs::write(d.join("b.kin"), format!("start\n    kui.style(\"{part}\", \"{style}\")\n")).unwrap();
        let (out, ok) = kin_in(&d, &["check", "b.kin"]);
        assert!(!ok && out.contains("E234") && out.contains(want), "{out}");
    }
    gone(d);
}

/// Work goes on while the program does something else, and `bg.stop` ends it.
#[test]
fn work_runs_in_the_background() {
    let d = scratch("bg");
    std::fs::create_dir(d.join("sub")).unwrap();
    std::fs::write(d.join("sub/x.txt"), "one\nneedle here\n").unwrap();
    let src = "start\n    t = clock()\n    ids = [1, 2, 3, 4, 5].map(to(i) bg.run(\"cmd /c echo a{i} & ping -n 2 127.0.0.1 >nul & echo b{i}\"))\n    slow = bg.run(\"ping -n 60 127.0.0.1\")\n    say clock() - t < 1000.0\n    text = \"\"\n    while ids.any(to(i) bg.running(i))\n        each i in ids\n            text += bg.read(i)\n        sleep(5)\n    say text.lines().len(), ids.all(to(i) bg.code(i) == 0)\n    bg.stop(slow)\n    f = bg.find(\"sub\", \"NEEDLE\")\n    text = \"\"\n    while bg.running(f)\n        text += bg.read(f)\n        sleep(1)\n    say text.trim().split(\"\\t\")\n    say diff(\"a\\nb\\nc\", \"a\\nx\\nc\"), clock() - t < 20000.0\n";
    std::fs::write(d.join("a.kin"), src).unwrap();
    let (out, _) = kin_in(&d, &["run", "a.kin"]);
    let out = out.replace('\r', "");
    assert_eq!(out.trim(), "true\n10 true\n[\"sub\\\\x.txt\", \"2\", \"1\", \"needle here\"]\n[\"  a\", \"- b\", \"+ x\", \"  c\"] true", "{out}");
    gone(d);
}

/// `--port 80` for programs, and commands of one's own.
#[test]
fn programs_have_options_and_links() {
    let d = scratch("cli");
    std::fs::write(d.join("a.kin"), "start\n    cli.about(\"Shows a folder\")\n    port = cli.option(\"port p\", \"8787\", \"port of the page\")\n    web = cli.on(\"web\", \"open the browser\")\n    say port, web, cli.rest()\n").unwrap();
    let (out, ok) = kin_in(&d, &["run", "a.kin", "-p", "80", "x", "--web"]);
    assert!(ok && out.contains("80 true [\"x\"]"), "{out}");
    let (out, ok) = kin_in(&d, &["run", "a.kin", "--prt", "80"]);
    assert!(!ok && out.contains("--port"), "{out}");
    let (out, _) = kin_in(&d, &["run", "a.kin", "--help"]);
    assert!(out.contains("Shows a folder") && out.contains("open the browser"), "{out}");
    let links = d.join("links.txt");
    let mut p = Command::new(KIN).current_dir(&d).env("KIN_LINKS", &links).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(b"link my app = a.kin\nadd sub\ngo sub\nmy app -p 7 y\nunlink my app\n").unwrap();
    let o = p.wait_with_output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("7 false [\"y\"]"), "{out} {}", String::from_utf8_lossy(&o.stderr));
    assert!(!std::fs::read_to_string(&links).unwrap_or_default().contains("my app"));
    gone(d);
}

/// A floating box covers only its round shape, takes the clicks on it and gives none to what is under it.
#[test]
fn boxes_float() {
    let d = scratch("float");
    let src = "start\n    kui.style(\"bar\", \"hidden\")\n    kui.style(\"page\", \"on #ff0000\")\n    under = 0\n    yes = 0\n    kui.terminal(\"T\")\n    while kui.show()\n        kui.style(\"button\", \"white on #ff0000\")\n        each i in 0..3\n            if kui.button(\"under {i} ------------------------------\")\n                under += 1\n        kui.box(\"floating wide 200 on #0000ff round 40\")\n        if kui.button(\"Yes\")\n            yes += 1\n        kui.text(\" \")\n        kui.text(\" \")\n        kui.end()\n    say under, yes\n    draw.canvas(400, 200, 1)\n    draw.picture(0, 0, 0, 0, \"out.png\")\n    say draw.look(40)\n";
    std::fs::write(d.join("a.kin"), src).unwrap();
    // Two clicks on the box, one of them on its button, and one on a button beside it.
    let o = Command::new(KIN).current_dir(&d).args(["run", "a.kin"]).env("KIN_SCREEN", "40x10 wait3 save:out.png @12,3 wait1 @25,6 wait1 @4,2 wait1 ctrl+q").output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).replace('\r', "");
    assert!(out.contains("\n1 1\n"), "{out} {}", String::from_utf8_lossy(&o.stderr));
    let rows: Vec<&str> = out.lines().filter(|l| l.contains("bbbb")).collect();
    let wide = |l: &str| l.rfind('b').unwrap() - l.find('b').unwrap() + 1;
    // Its first line is shorter than the middle one: there the corners show what is under them.
    assert!(rows.len() > 2 && wide(rows[0]) < 14 && rows.iter().any(|l| wide(l) >= 17), "{out}");
    gone(d);
}

/// Panels, code, a search and commands of a bigger app, in a terminal and in a window.
#[test]
fn editors_can_be_made() {
    let d = scratch("editor");
    let src = r#"start
    t = "start\n    say 1"
    n = 0
    kui.NEW
    while kui.show()
        do = kui.commands(["Go  ctrl+g", "Files  f2"])
        if do == 0
            say "go"
        if do == 1
            kui.pop("files")
        kui.columns("m", [100, 0])
        kui.pane("LEFT")
        kui.end()
        kui.pane("")
        n = kui.files(["a.kin", "b.kin"], n)
        gone = kui.closed()
        if gone >= 0
            say "closed {gone}"
        t = kui.code("a", t, "kin", 0)
        kui.end()
        kui.end()
        pick = kui.palette("files", "Find", ["one.txt", "two.txt", "three.txt"])
        if pick >= 0
            say "picked {pick}"
    say t
"#;
    std::fs::write(d.join("a.kin"), src.replace("NEW", "terminal(\"T\")")).unwrap();
    std::fs::write(d.join("b.kin"), src.replace("NEW", "window(\"T\", 500, 200)")).unwrap();
    // The border goes from column 10 to 16, and the cross of the first tab moves with it.
    let keys = "wait2 @20,3 end enter h i ctrl+z ctrl+y ctrl+g f2 t h r enter press:10,5 move:16,5 up:16,5 @24,0 print ctrl+q";
    let o = Command::new(KIN).current_dir(&d).args(["run", "a.kin"]).env("KIN_SCREEN", format!("50x10 {keys}")).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).replace('\r', "");
    for want in ["go\n", "picked 2", "closed 0", " LEFT", "│ a.kin", "    hi"] {
        assert!(out.contains(want), "{want}: {out} {}", String::from_utf8_lossy(&o.stderr));
    }
    let keys = "wait2 @200,70 end enter h i f2 t h r enter save:a.png close";
    let o = Command::new(KIN).current_dir(&d).args(["run", "b.kin"]).env("KIN_WINDOW", format!("500x200 {keys}")).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).replace('\r', "");
    assert!(out.contains("picked 2") && out.contains("    hi") && d.join("a.png").exists(), "{out} {}", String::from_utf8_lossy(&o.stderr));
    std::fs::write(d.join("c.kin"), "start\n    kui.open(\"x\", 200, 200)\n    kui.pane(\"\")\n").unwrap();
    let o = Command::new(KIN).current_dir(&d).args(["run", "c.kin"]).env("KIN_WINDOW", "200x200 close").output().unwrap();
    assert!(String::from_utf8_lossy(&o.stderr).contains("R11 c.kin:3:"), "{}", String::from_utf8_lossy(&o.stderr));
    gone(d);
}

/// Functions for any type, long texts, bits and joined lists, in both back ends.
#[test]
fn any_type_long_text_and_bits() {
    let d = scratch("any");
    std::fs::write(d.join("a.kin"), r#####"thing Pair
    a: int
    b: text

const HELP = """
    usage: "x" {{y}}
      two
    """

to first(xs: [T]) -> T?
    if xs.len() == 0
        give none
    give xs[0]

to keep(xs: [T], ok: to(T) -> flag) -> [T]
    out: [T] = []
    each x in xs
        if ok(x)
            out.push(x)
    give out

to change(xs: [T], f: to(T) -> R) -> [R]
    out: [R] = []
    each x in xs
        out.push(f(x))
    give out

to put(mut m: {K: [V]}, k: K, v: V)
    l = m.get(k) ?? []
    l.push(v)
    m[k] = l

to biggest(xs: [T], by: to(T) -> int) -> T?
    best = first(xs)
    each x in xs
        if let b = best
            if by(x) > by(b)
                best = x
    give best

to big(p: Pair) -> flag
    give p.a > 1

to pair(p: Pair) -> int
    give p.a

to same(a: T, b: T) -> flag
    give a == b

start
    say first([1, 2]) ?? 0, first(["a"]) ?? "", first([[1.5]]) ?? []
    ps = [Pair(a: 1, b: "x"), Pair(a: 3, b: "y"), Pair(a: 2, b: "z")]
    say keep(ps, big)
    say ps.keep(to(p) p.a < 3).change(to(p) p.b)
    say change([1, 2, 3], to(x) x * 2), change([1, 2], to(x) "{x}!")
    m: {text: [int]} = {}
    put(mut m, "a", 1)
    m.put("a", 2)
    m.put("b", 3)
    say m
    say biggest(ps, pair)
    say same(1, 2), same("a", "a")
    n = 7
    t = """
        <b>{n}</b> "quoted" \{ok\}
          in

        end {n * 2}
        """
    say t
    say r"""
        \d+ {n}
        """
    say HELP
    say 0xff, 0b1010, 0xFFFF_FFFF, 0xff & 0x0f, 1 << 10, -16 >> 2, 6 ^ 3, 6 | 1, ~5
    u: uint = 0xffff_ffff_ffff_ffff
    v: uint = 1
    say u, v << 63, ~v, (v << 63) >> 63
    h = 5
    h <<= 3
    h |= 1
    h ^= 2
    h &= 0xff
    say h, 1 + 2 << 3, 5 & 3 == 1
    xs = [1, 2] + [3]
    xs += xs
    ys = xs
    ys += [9]
    say xs, ys, ["a"] + ["b", "c"]
"#####).unwrap();
    let want = r#####"1 a [1.5]
[Pair(a: 3, b: "y"), Pair(a: 2, b: "z")]
["x", "z"]
[2, 4, 6] ["1!", "2!"]
{"a": [1, 2], "b": [3]}
Pair(a: 3, b: "y")
false true
<b>7</b> "quoted" {ok}
  in

end 14
\d+ {n}
usage: "x" {y}
  two
255 10 4294967295 15 1024 -4 5 7 -6
18446744073709551615 9223372036854775808 18446744073709551614 1
43 24 true
[1, 2, 3, 1, 2, 3] [1, 2, 3, 1, 2, 3, 9] ["a", "b", "c"]
"#####;
    let text = |o: std::process::Output| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)).replace('\r', "");
    let run = |a: &[&str]| text(Command::new(KIN).current_dir(&d).env("KIN_LEAKS", "1").args(a).output().unwrap());
    assert_eq!(run(&["run", "a.kin"]), format!("{want}live objects: 0\n"));
    run(&["build", "a.kin", "-o", "a.exe"]);
    assert_eq!(text(Command::new(d.join("a.exe")).output().unwrap()), want);
    for (code, err) in [
        ("to f(xs: [T]) -> T?\n    give xs.first()\n\nstart\n    say f([])\n", "E235 b.kin:5:9"),
        ("to f(a: T) -> T\n    give a - a\n\nstart\n    say f(\"x\")\n", "E211 b.kin:2:10"),
        ("to f(a: int) -> T\n    give a\n\nstart\n    say f(1)\n", "E201 b.kin:1:17"),
        ("start\n    say 0xfg\n", "E104 b.kin:2:9"),
        ("start\n    say 1.5 & 2.0\n", "E211 b.kin:2:9"),
        ("start\n    say \"\"\"\n        a\n      b\n        \"\"\"\n", "E109 b.kin:4:7"),
        ("start\n    n = 64\n    say 1 << n\n", "R12 b.kin:3:9"),
    ] {
        std::fs::write(d.join("b.kin"), code).unwrap();
        let o = run(&["run", "b.kin"]);
        assert!(o.contains(err), "{err}: {o}");
    }
    gone(d);
}

/// Runs kin in another folder.
fn kin_at(d: &std::path::Path, args: &[&str]) -> (String, bool) {
    let o = Command::new(KIN).args(args).current_dir(d).env("KIN_LEAKS", "1").stdin(Stdio::null()).output().unwrap();
    let t = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    (t.replace("\r\n", "\n"), o.status.success())
}

#[test]
fn the_library_gives_right_answers() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/library");
    let want = std::fs::read_to_string(here.join("all.out")).unwrap().replace("\r\n", "\n");
    for how in ["run", "build"] {
        let d = scratch(&format!("library_{how}"));
        std::fs::copy(here.join("all.kin"), d.join("all.kin")).unwrap();
        if how == "run" {
            assert_eq!(kin_at(&d, &["run", "all.kin"]).0, format!("{want}live objects: 0\n"));
        } else {
            assert!(kin_at(&d, &["build", "all.kin", "-o", "all.exe"]).1);
            let o = Command::new(d.join("all.exe")).current_dir(&d).output().unwrap();
            assert_eq!(String::from_utf8(o.stdout).unwrap().replace("\r\n", "\n"), want);
        }
    }
}

#[test]
fn packages_come_and_go() {
    let d = scratch("packages");
    std::fs::create_dir_all(d.join("shapes")).unwrap();
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("shapes/shapes.kin"), "to area(w: int, h: int) -> int\n    give w * h\n").unwrap();
    std::fs::write(d.join("app/main.kin"), "use shapes\nstart\n    say area(2, 3)\n").unwrap();
    let app = d.join("app");
    assert_eq!(kin_at(&app, &["add", "../shapes"]).0, "shapes added; write `use shapes`\n");
    assert_eq!(kin_at(&app, &["run", "main.kin"]).0, "6\nlive objects: 0\n");
    std::fs::remove_dir_all(app.join("packages")).unwrap();
    assert_eq!(kin_at(&app, &["add"]).0, "shapes added\n");
    assert_eq!(kin_at(&app, &["remove", "shapes"]).0, "shapes removed\n");
    assert!(kin_at(&app, &["check", "main.kin"]).0.starts_with("E124 "));
    // The same files or none.
    assert!(kin_at(&app, &["add", "../shapes"]).1);
    std::fs::write(app.join("packages/shapes/shapes.kin"), "to area(w: int, h: int) -> int\n    give 0\n").unwrap();
    assert!(kin_at(&app, &["add"]).0.contains("was changed here"));
    std::fs::write(d.join("shapes/shapes.kin"), "to area(w: int, h: int) -> int\n    give 1\n").unwrap();
    std::fs::remove_dir_all(app.join("packages/shapes")).unwrap();
    assert!(!kin_at(&app, &["add"]).1 && !app.join("packages/shapes").exists());
    // A list of somebody else cannot name a place outside.
    std::fs::write(app.join("packages.txt"), "../../shapes\t../shapes\t\t\n").unwrap();
    std::fs::rename(d.join("shapes"), d.join("shape")).unwrap();
    assert!(!kin_at(&app, &["add"]).1);
    // A folder that is no package leaves nothing behind.
    std::fs::create_dir_all(d.join("empty")).unwrap();
    assert!(!kin_at(&app, &["add", "../empty"]).1);
    assert_eq!(std::fs::read_dir(app.join("packages")).unwrap().count(), 0);
}

#[test]
fn expenses_are_kept_in_a_database() {
    let d = scratch("expenses");
    let f = root().join("examples/expenses.kin");
    let run = |a: &[&str]| kin_at(&d, &[&["run", f.to_str().unwrap()], a].concat()).0;
    assert!(run(&["add", "12.50", "food", "bread; 'milk'"]).starts_with("added as 1\n"));
    assert!(run(&["add", "7,5", "books"]).starts_with("added as 2\n"));
    let l = run(&["list"]);
    assert!(l.contains("bread; 'milk'") && l.contains("2 expenses, together 20.00"), "{l}");
    assert!(run(&["report"]).contains("a usual expense: 10.00"));
    assert!(run(&["remove", "9"]).starts_with("there is no expense 9"));
    assert!(run(&["remove", "1"]).starts_with("removed"));
    assert!(run(&["save", "x.csv"]).starts_with("saved 1"));
}

/// The compiler written in Kinetica must write exactly what this one writes.
#[test]
fn both_compilers_agree() {
    let d = scratch("both");
    let exe = d.join("kk.exe");
    assert!(kin(&["build", "compiler/main.kin", "-o", exe.to_str().unwrap()], "").2);
    let mut files = vec![];
    for f in ["examples", "terminal", "compiler", "docs", "crates/kin/lib", "crates/kin/tests/library"] {
        files.extend(std::fs::read_dir(root().join(f)).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "kin")));
    }
    assert!(files.len() > 30);
    let queue = std::sync::Mutex::new(files);
    std::thread::scope(|s| {
        for n in 0..4 {
            let (d, exe, queue) = (&d, &exe, &queue);
            s.spawn(move || {
                let at = |x: &str| d.join(format!("{n}{x}")).to_str().unwrap().to_string();
                let (a, b, code) = (at("a"), at("b"), at("code"));
                let same = |what: &str, f: &str, mine: &str| {
                    let _ = (std::fs::remove_file(&a), std::fs::remove_file(&b));
                    kin(&["parts", what, f, &a], "");
                    assert!(Command::new(exe).args([what, mine, &b]).output().unwrap().status.success(), "{what} {f}");
                    assert!(std::fs::read(&a).unwrap() == std::fs::read(&b).unwrap(), "{what} {f} differ");
                };
                loop {
                    let Some(f) = queue.lock().unwrap().pop() else { break };
                    let f = f.to_str().unwrap();
                    same("tokens", f, f);
                    same("tree", f, f);
                    let _ = std::fs::remove_file(&code);
                    // A file without `start` has no code.
                    if kin(&["parts", "code", f, &code], "").2 && std::path::Path::new(&code).exists() {
                        same("llvm", f, &code);
                    }
                }
            });
        }
    });
}

/// All programs that are here, and those of the tests.
fn programs() -> Vec<String> {
    let mut todo: Vec<PathBuf> = ["examples", "compiler", "terminal", "tests", "docs", "crates/kin/tests", "crates/kin/lib"].iter().map(|d| root().join(d)).collect();
    let mut v = vec![];
    while let Some(d) = todo.pop() {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()) {
            if f.is_dir() {
                todo.push(f);
            } else if f.extension().is_some_and(|e| e == "kin") {
                v.push(f.to_string_lossy().into_owned());
            }
        }
    }
    v.sort();
    v
}

/// The compiler in Kinetica, which is a part of kin.exe, against the first one in Rust.
#[test]
fn both_compilers_say_the_same() {
    let all = programs();
    assert!(all.len() > 100);
    let parts: Vec<_> = all.chunks(all.len().div_ceil(4)).map(|c| c.to_vec()).collect();
    let runs: Vec<_> = parts
        .into_iter()
        .map(|p| {
            std::thread::spawn(move || {
                let mut args = vec!["parts", "same"];
                args.extend(p.iter().map(|s| s.as_str()));
                let (out, err, _) = kin(&args, "");
                assert!(out.contains(&format!("{0} of {0} same", p.len())), "{out}{err}");
            })
        })
        .collect();
    runs.into_iter().for_each(|r| r.join().unwrap());
}

/// `compiler/kin.seed` is what the compiler makes of its own code, and what the one in Rust makes of it.
#[test]
fn the_compiler_makes_itself() {
    let d = scratch("seed");
    let seed = std::fs::read(root().join("compiler/kin.seed")).unwrap();
    let make = |name: &str, rust: bool| {
        let to = d.join(name);
        let mut c = Command::new(env!("CARGO_BIN_EXE_kin"));
        c.args(["parts", "seed"]).arg(root().join("compiler/seed.kin")).arg(&to);
        if rust {
            c.env("KIN_RUST", "1");
        }
        let o = c.output().unwrap();
        assert!(o.status.success() && o.stderr.is_empty(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        std::fs::read(&to).unwrap()
    };
    std::thread::scope(|s| {
        let (a, b) = (s.spawn(|| make("own", false)), s.spawn(|| make("rust", true)));
        let how = "is old; make it again: kin parts seed compiler/seed.kin compiler/kin.seed";
        assert!(a.join().unwrap() == seed, "compiler/kin.seed {how}");
        assert!(b.join().unwrap() == seed, "the compiler in Rust makes another compiler/kin.seed");
    });
}

/// `kin into` puts the language into a folder, keeps what is there, and can be repeated.
#[test]
fn a_project_has_its_own_kinetica() {
    let d = scratch("into");
    std::fs::write(d.join("AGENTS.md"), "# Mine\r\nKeep this.\r\n").unwrap();
    std::fs::write(d.join("a.kin"), "start: say \"here\"\n").unwrap();
    let (out, ok) = kin_in(&d, &["into"]);
    assert!(ok && out.starts_with("Added AGENTS.md and .kin to ") && out.ends_with("\nNext: kin code\n"), "{out}");
    let first = std::fs::read_to_string(d.join("AGENTS.md")).unwrap();
    assert!(first.starts_with("# Mine\nKeep this.\n\n<!-- kinetica") && first.contains(".kin/kin.exe") && first.contains("Work loop"), "{first}");
    // Its own copy works, and does the same again.
    let own = |args: &[&str]| Command::new(d.join(".kin/kin.exe")).current_dir(&d).args(args).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&own(&["run", "a.kin"]).stdout).trim(), "here");
    // The first versions put the logo on the folder; now it is an ordinary one.
    std::fs::write(d.join(".kin/desktop.ini"), "[.ShellClassInfo]\r\nIconResource=kin.exe,0\r\n").unwrap();
    assert!(own(&["into"]).status.success());
    assert!(!d.join(".kin/desktop.ini").exists());
    assert_eq!(std::fs::read_to_string(d.join("AGENTS.md")).unwrap(), first);
    let names: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    // A folder that does not exist yet, and folders that are no projects.
    assert!(kin_in(&d, &["into", "new/app"]).1 && d.join("new/app/.kin/kin.exe").exists());
    for no in ["C:\\", "C:\\Windows\\kin-test"] {
        let (out, ok) = kin_in(&d, &["into", no]);
        assert!(!ok && out.contains("not a folder for a project"), "{out}");
    }
}

/// Into a folder and a key of the test; nothing of the real Windows changes.
#[test]
fn installing_can_be_undone() {
    let d = scratch("install");
    let run = |args: &[&str]| {
        let o = Command::new(KIN).args(args).env("KIN_INSTALL_TEST", &d).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    let base = format!(r"HKCU\Software\KineticaTest\{}", d.file_name().unwrap().to_string_lossy());
    let value = |key: &str, name: &str| {
        let mut c = Command::new("reg");
        c.args(["query", &format!(r"{base}\{key}")]);
        if name.is_empty() { c.arg("/ve") } else { c.args(["/v", name]) };
        String::from_utf8_lossy(&c.output().unwrap().stdout).into_owned()
    };
    let old = r"%SystemRoot%\x;C:\tools";
    assert!(Command::new("reg").args(["add", &format!(r"{base}\Environment"), "/v", "Path", "/t", "REG_EXPAND_SZ", "/d", old, "/f"]).output().unwrap().status.success());
    run(&["install"]);
    // The first versions opened code in the editor with a double click.
    let verb = format!(r"{base}\Software\Classes\Kinetica.File\shell\open\command");
    assert!(Command::new("reg").args(["add", &verb, "/ve", "/d", "old", "/f"]).output().unwrap().status.success());
    run(&["install"]);
    assert_eq!(value(r"Software\Classes\Kinetica.File\shell", ""), "");
    assert!(value(r"Software\Classes\Kinetica.Script\shell\open\command", "").contains("open"));
    assert!(d.join("Kinetica/kin.exe").exists() && d.join("Kinetica/terminal.exe").exists());
    assert!(value(r"Software\Classes\Kinetica.File\DefaultIcon", "").contains("kin.exe\",0"));
    assert!(value(r"Software\Classes\Kinetica.Script\DefaultIcon", "").contains("kin.exe\",1"));
    let path = value("Environment", "Path");
    assert!(path.contains(&format!("{old};")) && path.contains("REG_EXPAND_SZ") && path.matches("Kinetica").count() == 1 + base.matches("Kinetica").count(), "{path}");
    run(&["install", "off"]);
    assert!(!d.join("Kinetica").exists() && !value(r"Software\Classes\.kin", "").contains("Kinetica.File"));
    assert!(value("Environment", "Path").trim_end().ends_with(old));
    let _ = Command::new("reg").args(["delete", &base, "/f"]).output();
}

/// From a server of the test: a damaged file changes nothing, a good one can be taken back.
#[test]
fn an_update_is_checked_and_can_be_undone() {
    use std::io::{Read, Write};
    let d = scratch("update");
    std::fs::write(d.join("new.kin"), "start:say \"kin 9.9.9\"\n").unwrap();
    if !kin_in(&d, &["build", "new.kin"]).1 {
        return; // built without LLVM
    }
    let new = std::fs::read(d.join("new.exe")).unwrap();
    let hash = Command::new("certutil").arg("-hashfile").arg(d.join("new.exe")).arg("SHA256").output().unwrap();
    let good = String::from_utf8_lossy(&hash.stdout).lines().nth(1).unwrap().trim().to_string();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for c in listener.incoming() {
            let Ok(mut c) = c else { continue };
            let mut b = vec![0; 4096];
            let n = c.read(&mut b).unwrap_or(0);
            let ask = String::from_utf8_lossy(&b[..n]).into_owned();
            let path = ask.split(' ').nth(1).unwrap_or("").to_string();
            let body = match path.as_str() {
                "/bad/list" | "/good/list" => br#"[{"tag_name":"v0.0.9"},{"tag_name":"v9.9.9"}]"#.to_vec(),
                "/old/list" => br#"[{"tag_name":"v0.0.9"}]"#.to_vec(),
                "/bad/v9.9.9/SHA256SUMS.txt" => format!("{}  kin.exe\n", "0".repeat(64)).into_bytes(),
                "/good/v9.9.9/SHA256SUMS.txt" => format!("{}  x.zip\n{good}  kin.exe\n", "0".repeat(64)).into_bytes(),
                p if p.ends_with("/v9.9.9/kin.exe") => new.clone(),
                _ => vec![],
            };
            let _ = c.write_all(format!("HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if body.is_empty() { 404 } else { 200 }, body.len()).as_bytes());
            let _ = c.write_all(&body);
        }
    });
    let exe = d.join("kin.exe");
    std::fs::copy(KIN, &exe).unwrap();
    let go = |exe: &std::path::Path, from: &str, args: &[&str]| {
        let o = Command::new(exe).args(args).env("KIN_UPDATE_TEST", format!("http://127.0.0.1:{port}/{from}")).output().unwrap();
        (String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr), o.status.success())
    };
    let own = go(&exe, "", &["version"]).0;
    assert!(go(&exe, "old", &["update"]).0.contains("is the newest"));
    let (out, ok) = go(&exe, "bad", &["update"]);
    assert!(!ok && out.contains("damaged") && go(&exe, "", &["version"]).0 == own, "{out}");
    let (out, ok) = go(&exe, "good", &["update"]);
    assert!(ok && out.contains("to 9.9.9") && go(&exe, "", &["version"]).0.trim() == "kin 9.9.9", "{out}");
    // The copy from before takes its place again.
    let before = d.join("again.exe");
    std::fs::rename(d.join("kin.before"), &before).unwrap();
    std::fs::rename(&exe, d.join("again.before")).unwrap();
    let (out, ok) = go(&before, "", &["update", "back"]);
    assert!(ok && out.contains("9.9.9 is back"), "{out}");
}

/// Requests that people send who want to break in.
#[test]
fn a_server_refuses_tricks() {
    use std::io::{Read, Write};
    let d = scratch("tricks");
    std::fs::create_dir_all(d.join(".hidden folder")).unwrap();
    std::fs::write(d.join(".hidden folder/config"), "secret").unwrap();
    std::fs::write(d.join("open.txt"), "fine").unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::write(d.join("a.kin"), format!("start\n if not web.open({port}):exit(1)\n while web.next()\n  if not web.send_file(web.path()[1..])\n   web.status(404)\n   web.send_text(\"no\")\n")).unwrap();
    let mut p = Command::new(KIN).args(["run", "a.kin"]).current_dir(&d).env_remove("KIN_HOST").spawn().unwrap();
    let ask = |t: String| {
        for _ in 0..200 {
            if let Ok(mut c) = std::net::TcpStream::connect(("127.0.0.1", port)) {
                c.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
                c.write_all(t.as_bytes()).unwrap();
                let mut b = vec![];
                let _ = c.read_to_end(&mut b);
                return String::from_utf8_lossy(&b).into_owned();
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        "no server".into()
    };
    let get = |path: &str, host: &str| ask(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"));
    let raw = |h: &str, body: &str| ask(format!("POST / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{h}\r\n\r\n{body}"));
    let mut seen = vec![];
    let mut is = |what: &str, got: String, code: &str| {
        if !got.starts_with(&format!("HTTP/1.1 {code} ")) || got.contains("secret") {
            seen.push(format!("{what}: {got}"));
        }
    };
    is("a file", get("/open.txt", "localhost:1"), "200");
    is("an address", get("/open.txt", "[::1]:80"), "200");
    // The short name that Windows gives to a hidden folder; where there are none, there is no file.
    is("a short name", get("/HIDDEN~1/config", "localhost"), "404");
    is("a hidden name", get("/.hidden%20folder/config", "localhost"), "404");
    is("the folder above", get("/..%5c..%5cCargo.toml", "localhost"), "404");
    is("a strange name", get("/open.txt", "evil.example"), "403");
    is("two lengths", raw("Content-Length: 1\r\nTransfer-Encoding: chunked", "0\r\n\r\n"), "400");
    is("a hidden coding", raw("Transfer-Encoding: xchunked", "0\r\n\r\n"), "400");
    is("a space in a name", raw("Content-Length : 1", "a"), "400");
    is("a line that goes on", raw("A: b\r\n c: d", ""), "400");
    is("a length with a sign", raw("Content-Length: +1", "a"), "400");
    is("a chunk with a sign", raw("Transfer-Encoding: chunked", "+1\r\na\r\n0\r\n\r\n"), "400");
    let kind = get("/open.txt", "localhost").contains("X-Content-Type-Options: nosniff");
    let _ = p.kill();
    let _ = p.wait();
    assert!(seen.is_empty() && kind, "{seen:#?}");
}

/// Modes were joined: the old names are one error, whose fix changes all of them.
#[test]
fn old_names_of_modes_are_converted() {
    let d = scratch("modes");
    let old = "start\n window.open(\"x\",1,1)\n while window.show():scene.box(1,1,1,\"red\")\n window.close()\n\nto serve()\n while web.next():web.text(\"hi {web.path()}\")\n\nto mine(page:text)->int:give page.len()\n";
    let new = "start\n draw.open(\"x\",1,1)\n while draw.show():world.box(1,1,1,\"red\")\n draw.quit()\n\nto serve()\n while web.next():web.send_text(\"hi {web.path()}\")\n\nto mine(page:text)->int:give page.len()\n";
    std::fs::write(d.join("a.kin"), old).unwrap();
    let (out, ok) = kin_in(&d, &["check", "a.kin"]);
    assert!(!ok && out.contains("E125 a.kin:2:2 `window.open` is written `draw.open`") && out.contains("`web.text` is written `web.send_text`"), "{out}");
    assert!(kin_in(&d, &["fix", "all"]).1);
    assert_eq!(std::fs::read_to_string(d.join("a.kin")).unwrap(), new);
    std::fs::write(d.join("a.kin"), old).unwrap();
    assert!(kin_in(&d, &["convert", "a.kin"]).1);
    assert_eq!(std::fs::read_to_string(d.join("a.kin")).unwrap(), new);
}

/// Runs a program that draws, with a script instead of a window or a browser.
fn scripted(name: &str, code: &str, var: &str, script: &str) -> String {
    let d = std::env::temp_dir().join(format!("kin_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("a.kin"), code).unwrap();
    let o = Command::new(KIN).args(["run", "a.kin"]).current_dir(&d).env(var, script).env("KIN_LEAKS", "1").output().unwrap();
    let _ = std::fs::remove_dir_all(&d);
    (String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)).replace("\r\n", "\n")
}

#[test]
fn solids_move_on_their_own() {
    let code = r#"
to near(a:num,b:num)->flag:give abs(a-b)<0.02

start
 world.open("t")
 a=world.add("box 2 red",0,0,0)
 world.watch(a)
 b=world.add("ball 0.5 blue shine 0.5",5,0,0)
 moon=world.add("ball 0.1 white",6,0.4,0)
 moon.join(b)
 dog=world.add("box 1 2 1 #00ff00",-9,0,0)
 dog.follow(a,1000)
 b.go(1.4,0,0,160)
 b.turn(0,90,0)
 say "{b.moving} {a.hits(b)}"
 i=0
 while world.show()
  i+=1
  if a.clicked:say "clicked {i}"
  if i==12
   say "{b.moving} {a.hits(b)} {near(b.x,1.4)}"
   say "{near(moon.x,1.4)} {near(moon.z,-1.0)} {near(moon.y,0.4)}"
   say "{dog.hits(a)} {dog.x<-1.0}"
   b.jump(3,320)
  if i==22:say "high {near(b.y,3)} {a.hits(b)}"
  if i==23
   a.remove()
   say "gone {a.hits(b)}"
"#;
    let out = scripted("solids", code, "KIN_WINDOW", "400x400 wait13 @200,200 wait20");
    assert_eq!(out, "true false\nfalse true true\ntrue true true\ntrue true\nclicked 14\nhigh true false\ngone false\nscript ended\n");
}

#[test]
fn a_wrong_look_is_an_error() {
    let d = std::env::temp_dir().join(format!("kin_look_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("a.kin"), "to v():web.motion(\"rise 5 zoom\")\nstart\n b=world.add(\"bal 2 red\",0,0,0)\n b.jmp(2,1)\n web.run(1,v)\n").unwrap();
    std::fs::write(d.join("b.kin"), "start\n look=\"box 0 red\"\n b=world.add(look,0,0,0)\n").unwrap();
    let (out, ok) = kin_at(&d, &["check", "a.kin"]);
    assert!(!ok && out.contains("E234 a.kin:1:19 `zoom` is not a word of a motion"), "{out}");
    assert!(out.contains("E234 a.kin:3:14 `bal` is not a shape") && out.contains("Solid has no method `jmp`"), "{out}");
    let (out, ok) = kin_at(&d, &["run", "b.kin"]);
    assert!(!ok && out.contains("R09") && out.contains("must be above 0"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn websites_move_and_draw() {
    let code = r##"
to visit()
 while web.show()
  web.style("button Send","white on #1f6feb to #8957e5 round 20")
  web.motion("draw 900 float 4000")
  draw.canvas(200,100,1)
  draw.line(0,0,200,100,4,"red")
  web.drawing(400)
  web.end()
  web.box("center on #161b22 round 20 pad 40")
  web.motion("rise blur 700 each 120 over lift")
  web.title("Hello")
  if web.button("Send"):web.message("sent")
  web.code("say 1","kin")
  web.end()
  web.end()

start
 say web.write("out.html",visit)
 page=read_file("out.html")??""
 each part in ["class=\"m dr float\"","--t:900ms;--l:4000ms;","viewBox=\"0 0 200 100\"","width=\"400\" height=\"200\"","pathLength=\"1\"","[id=\"b:Send\"]","linear-gradient(90deg,#1f6feb,#8957e5)","class=\"m in o-lift\"","--y:28px;--b:10px;--t:700ms;--e:120ms;","text-align:center","data-c>Copy</button>"]
  if not page.contains(part):say "missing {part}"
 web.run(8098,visit)
"##;
    let out = scripted("moving", code, "KIN_WEB", "/ ; click Send");
    assert!(out.starts_with("true\n> /\n") && out.contains("message sent"), "{out}");
    assert!(!out.contains("missing"), "{out}");
}

#[test]
fn shell_is_plain_text_for_a_program() {
    let d = scratch("shell_lines");
    let src = "start\n n=shell.choose(\"Which?\",[\"Tea\",\"Coffee\"])\n say shell.color(\"picked {n}\",\"bold green on black\")\n shell.progress(\"half\",0.5)\n shell.progress(\"all\",1)\n shell.table([\"File\",\"Size\"],[[\"a.txt\",\"12\"],[\"żółw.txt\",\"4\"]])\n shell.clear()\n say shell.choose(\"Which?\",[\"Tea\"])\n";
    std::fs::write(d.join("a.kin"), src).unwrap();
    let mut p = Command::new(KIN).args(["run", "a.kin"]).current_dir(&d).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(b"2\n7\n").unwrap();
    let out = String::from_utf8(p.wait_with_output().unwrap().stdout).unwrap().replace("\r\n", "\n");
    assert_eq!(out, "Which?\n1  Tea\n2  Coffee\npicked 1\n100%  all\nFile      Size\na.txt     12\nżółw.txt  4\nWhich?\n1  Tea\n-1\n");
    // Drawing by places was a part of `kui` before.
    std::fs::write(d.join("b.kin"), "start\n kui.grid(\"T\")\n while kui.show()\n  kui.put(0,0,\"{kui.width()}\",\"\")\n  if kui.next_key()==\"q\":break\n kui.close()\n").unwrap();
    std::fs::write(d.join("c.kin"), "start\n kui.open(\"T\",300,200)\n while kui.show():kui.text(\"{kui.width()}\")\n").unwrap();
    let (out, ok) = kin_at(&d, &["check", "b.kin"]);
    assert!(!ok && out.contains("`kui.grid` is written `shell.grid`"), "{out}");
    let old = std::fs::read_to_string(d.join("c.kin")).unwrap();
    kin_at(&d, &["convert", "b.kin", "c.kin"]);
    let new = std::fs::read_to_string(d.join("b.kin")).unwrap();
    assert!(!new.contains("kui.") && new.contains("while shell.show()"), "{new}");
    assert_eq!(std::fs::read_to_string(d.join("c.kin")).unwrap(), old);
    assert_eq!(kin_at(&d, &["check", "b.kin"]), ("OK\n".to_string(), true));
    gone(d);
}

#[test]
fn pages_have_a_bar_contents_and_tiles() {
    let d = scratch("look2");
    let src = "to visit()\n while web.show()\n  web.bar()\n  web.row()\n  web.link(\"Home\",\"/\")\n  web.end()\n  web.end()\n  web.contents()\n  web.style(\"page\",\"#111111|#eeeeee on #222222\")\n  web.style(\"title\",\"white into #6ba1ff size 72\")\n  web.box(\"glow #2563eb mono size 20 on #ffffff|#0b0d12\")\n  web.title(\"Hi\")\n  web.end()\n  web.heading(\"One `a`\")\n  web.tile(\"/two\")\n  web.heading(\"In a tile\")\n  web.end()\n  web.heading(\"Two\")\nstart:say web.write(\"a.html\",visit)\n";
    std::fs::write(d.join("a.kin"), src).unwrap();
    let (out, ok) = kin_at(&d, &["run", "a.kin"]);
    assert!(ok && out.starts_with("true\n"), "{out}");
    let h = std::fs::read_to_string(d.join("a.html")).unwrap();
    for part in ["<header><div class=row><a href=\"/\"", "</div></header>", "<h2 id=\"h:0\">One <code>a</code></h2>", "<h2>In a tile</h2></a>", "<button data-h=\"h:0\">One a</button><button data-h=\"h:1\">Two</button></nav>", "background-clip:text", "clamp(41.76px,6.55vw,72px)", "0 0 90px -20px #2563eb", "font-family:'Cascadia Mono','Cascadia Code',Consolas,monospace;font-variant-ligatures:none", "background:light-dark(#ffffff,#0b0d12)", "#k{--ink:light-dark(#111111,#eeeeee);color:light-dark(#111111,#eeeeee);--bg:#222222;}", "data-p=\"/two\""] {
        assert!(h.contains(part), "{part}\n{}", &h[h.find("<body").unwrap()..]);
    }
    gone(d);
}

/// Round panels with room inside, gaps in place of borders, and panels in panels.
#[test]
fn panels_can_be_round() {
    let d = scratch("round");
    let src = "start\n kui.style(\"split\",\"hidden\")\n kui.style(\"pane\",\"on #131822 round 14 pad 10\")\n kui.style(\"tab\",\"round 12\")\n kui.terminal(\"T\")\n while kui.show()\n  kui.columns(\"m\",[100,0])\n  kui.pane(\"LEFT\")\n  kui.end()\n  kui.stack(\"r\",[0,80])\n  kui.pane(\"\")\n  n=kui.files([\"a.kin\",\"b.kin\"],0)\n  if n==1:say \"second\"\n  kui.end()\n  kui.pane(\"LOW\")\n  kui.text(\"below\")\n  kui.end()\n  kui.end()\n  kui.end()\n";
    std::fs::write(d.join("a.kin"), src).unwrap();
    let o = Command::new(KIN).current_dir(&d).args(["run", "a.kin"]).env("KIN_SCREEN", "50x14 wait2 @24,2 print ctrl+q").output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).replace('\r', "");
    let lines: Vec<&str> = out.lines().filter(|l| !l.contains("second")).collect();
    assert!(out.contains("second") && !out.contains('│') && !out.contains('─'), "{out} {}", String::from_utf8_lossy(&o.stderr));
    // The cross is a picture of two cells.
    assert!(lines[1].starts_with(" LEFT") && lines[2].contains(" a.kin ×") && lines[2].contains(" b.kin"), "{out}");
    let low = lines.iter().position(|l| l.contains(" LOW")).unwrap();
    assert!(lines[low + 1].contains(" below"), "{out}");
    gone(d);
}

#[test]
fn a_label_keeps_the_colors_under_it() {
    let d = scratch("label");
    std::fs::write(d.join("a.kin"), "start\n kui.style(\"page\",\"white on #000000\")\n kui.style(\"input\",\"on #0000ff border #ff0000 round 12\")\n kui.terminal(\"T\")\n while kui.show():kui.input(\"Search\",\"\")\n").unwrap();
    std::fs::write(d.join("b.kin"), "start\n draw.canvas(800,240,1)\n draw.picture(0,0,800,240,\"out.png\")\n say draw.look(80)\n").unwrap();
    let o = Command::new(KIN).current_dir(&d).args(["run", "a.kin"]).env("KIN_SCREEN", "40x6 wait2 print save:out.png ctrl+q").output().unwrap();
    assert!(String::from_utf8_lossy(&o.stdout).contains("─ Search ─"), "{}", String::from_utf8_lossy(&o.stdout));
    let (out, _) = kin_in(&d, &["run", "b.kin"]);
    let lines: Vec<&str> = out.lines().collect();
    // The line has a gap for the label, but over it is still the page and under it the field.
    let at = lines.iter().position(|l| l.contains("bbbbbbbb")).unwrap();
    assert_eq!((&lines[at - 1][8..10], &lines[at][8..10]), ("kk", "bb"), "{out}");
    gone(d);
}

/// A program that asks for it ends itself, so it can save first.
#[test]
fn an_app_can_ask_before_it_closes() {
    let d = scratch("quit");
    std::fs::write(d.join("a.kin"), "start\n n=0\n kui.terminal(\"T\")\n while kui.show()\n  if kui.quit():n+=1\n  if n==2:break\n say \"asked {n}\"\n").unwrap();
    let o = Command::new(KIN).current_dir(&d).args(["run", "a.kin"]).env("KIN_SCREEN", "20x4 wait1 ctrl+q wait2 ctrl+q wait2").output().unwrap();
    assert!(String::from_utf8_lossy(&o.stdout).contains("asked 2"), "{} {}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    gone(d);
}

const SHOP: &str = "thing Item(name:text,price:num)\n\nto total(items:[Item],off:num)->num\n sum=0.0\n each item in items\n  sum+=item.price\n  if item.price>3:sum-=off\n give sum\n\nstart\n items=[Item(name:\"tea\",price:2.5),Item(name:\"cake\",price:4.0)]\n maybe:text?=none\n bill=total(items,0.5)\n say \"bill {bill}\"\n";

/// Stops, steps and values; the program itself does the same as always.
#[test]
fn the_debugger_stops_and_shows() {
    let d = scratch("debug");
    std::fs::write(d.join("shop.kin"), SHOP).unwrap();
    let file = d.join("shop.kin").to_string_lossy().into_owned();
    let run = |lines: &[&str], input: &str| kin(&[&["debug", file.as_str()], lines].concat(), input).0.replace('\r', "").replace(&format!("{file}:"), "@");
    let o = run(&["7"], "sum\ncalls\nnope\ngo\nclear\nout\nall\ngo\n");
    for x in ["@7 total if item.price>3", "\n  off = 0.5\n", "\n  item = Item(name: \"tea\", price: 2.5)\n", "\n  @7 total\n  @13 start\n", "no variable `nope`", "\n  sum = 6.5\n", "@14 start say", "\n  maybe = none\n", "\n  bill = 6.0\n"] {
        assert!(o.contains(x), "{x:?} is missing in\n{o}");
    }
    assert!(o.ends_with("bill 6.0\n"), "{o}");
    // Next goes over a function, in goes into it.
    let o = run(&[], "\n\n\n");
    assert!(o.contains("@14 start") && !o.contains(" total sum"), "{o}");
    assert!(run(&["13"], "in\nquit\n").contains("@4 total sum=0.0"));
    assert!(run(&["99"], "").is_empty());
}

/// Whole numbers, fractions, texts and memory go to libraries and back; mistakes have a place.
#[test]
fn functions_of_a_dll_work() {
    let d = scratch("dll");
    std::fs::write(d.join("a.kin"), r#"to power(x:num,y:num)->num from "msvcrt.dll pow"
to lstrlenW(s:text)->int from "kernel32.dll"
to strlen(s:text)->uint from "msvcrt.dll"
to upper(s:text)->text from "user32.dll CharUpperW"
to print_into(into:uint,size:int,form:text,a:int,b:num,c:text,d:int,e:num)->int from "msvcrt.dll _snprintf"
to nap(ms:int) from "kernel32.dll Sleep"
to CloseHandle(h:uint)->flag from "kernel32.dll"

start
 say power(2.0,10.0),lstrlenW("zażółć"),strlen("zażółć"),upper("zażółć")
 m=dll.memory(64)
 say print_into(m,64,"%d %.2f %s %d %.1f",-5,2.5,"abc",7,0.5),dll.read_text(m,false)
 dll.write(m,4,-7)
 say dll.read(m,4),CloseHandle(12345),dll.error()
 nap(1)
 dll.free(m)
"#).unwrap();
    let good = "1024.0 6 10 ZAŻÓŁĆ\n17 -5 2.50 abc 7 0.5\n-7 false 6\nlive objects: 0\n";
    assert_eq!(kin_at(&d, &["run", "a.kin"]).0, good);
    let stops = |text: &str, with: &str| {
        std::fs::write(d.join("b.kin"), text).unwrap();
        let o = kin_in(&d, &["run", "b.kin"]);
        assert!(!o.1 && o.0.starts_with(with), "{text}\n{}", o.0);
    };
    stops("to strlen(s:uint)->uint from \"msvcrt.dll\"\nstart\n say strlen(1000)\n", "R14 b.kin:1:");
    stops("to nope(s:int)->int from \"kernel32.dll\"\nstart\n say nope(1)\n", "R14 b.kin:1:21 kernel32.dll has no function nope");
    stops("to nope(s:int)->int from \"not here.dll\"\nstart\n say nope(1)\n", "R14 b.kin:1:21 not");
    stops("to nope(s:[int])->int from \"a.dll\"\nstart:say 1\n", "E110 b.kin:1:9");
    stops("start\n m=dll.memory(8)\n say dll.read(m+8,1)\n", "R14 b.kin:3:");
}

/// The same as VS Code asks for it.
#[test]
fn editors_can_debug() {
    use std::io::{BufRead, Read, Write};
    let d = scratch("dap");
    std::fs::write(d.join("shop.kin"), SHOP).unwrap();
    let file = d.join("shop.kin").to_string_lossy().replace('\\', "/");
    let mut p = Command::new(KIN).arg("debug-server").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (mut to, mut from) = (p.stdin.take().unwrap(), std::io::BufReader::new(p.stdout.take().unwrap()));
    let mut ask = |command: &str, arguments: String, wait: &str| {
        let m = format!("{{\"seq\":1,\"type\":\"request\",\"command\":\"{command}\",\"arguments\":{arguments}}}");
        write!(to, "Content-Length: {}\r\n\r\n{m}", m.len()).unwrap();
        let mut all = String::new();
        while !all.contains(wait) {
            let mut l = String::new();
            assert!(from.read_line(&mut l).unwrap() > 0, "it ended before {wait}: {all}");
            let n: usize = l.trim().strip_prefix("Content-Length: ").unwrap().parse().unwrap();
            from.read_line(&mut l).unwrap();
            let mut b = vec![0; n];
            from.read_exact(&mut b).unwrap();
            all += &String::from_utf8(b).unwrap();
        }
        all
    };
    ask("launch", format!("{{\"program\":\"{file}\"}}"), "\"initialized\"");
    ask("setBreakpoints", format!("{{\"source\":{{\"path\":\"{file}\"}},\"breakpoints\":[{{\"line\":7}}]}}"), "\"verified\":true");
    ask("configurationDone", "{}".into(), "\"stopped\"");
    let s = ask("stackTrace", "{}".into(), "stackFrames");
    assert!(s.contains("\"line\":7") && s.contains("\"line\":13"), "{s}");
    let v = ask("variables", "{}".into(), "\"variables\":");
    assert!(v.contains("\"name\":\"sum\",\"value\":\"2.5\""), "{v}");
    ask("setBreakpoints", format!("{{\"source\":{{\"path\":\"{file}\"}},\"breakpoints\":[]}}"), "\"setBreakpoints\"");
    let e = ask("continue", "{}".into(), "\"terminated\"");
    assert!(e.contains("bill 6.0") && e.contains("\"exitCode\":0"), "{e}");
    ask("disconnect", "{}".into(), "\"disconnect\"");
    p.wait().unwrap();
}

/// What the page about the rules of the language promises.
#[test]
fn the_rules_hold() {
    let f = root().join("docs/rules.kin");
    let (out, err, ok) = kin(&["test", f.to_str().unwrap()], "");
    assert!(ok && out.starts_with("OK"), "{out}{err}");
    let d = scratch("rules");
    // Programs that must stop or be refused, with the code of the error.
    for (code, text) in [
        ("R01", "start\n n=9223372036854775807\n say n+1\n"),
        ("R01", "start\n u:uint=0\n say u-1\n"),
        ("R02", "start\n n=0\n say 1/n\n"),
        ("R03", "start\n xs=[1]\n say xs[-1]\n"),
        ("R04", "start\n x=1e300\n say int(x)\n"),
        ("R04", "start\n n=-1\n say uint(n)\n"),
        ("R08", "start\n m={1:2}\n say m[3]\n"),
        ("R12", "start\n n=64\n say 1<<n\n"),
        ("R13", "start\n x:int?=none\n say x?\n"),
        ("E120", "start\n x=1\n say 0<x<2\n"),
        ("E202", "to f(a:int)->int:give 1\nto f(a:text)->int:give 2\nstart:say 1\n"),
        ("E203", "thing T(t:T)\nstart:say 1\n"),
        ("E204", "start\n x=1\n x=2.0\n"),
        ("E204", "start\n n=1\n say n+1.0\n"),
        ("E204", "start\n if 1:say 2\n"),
        ("E206", "to f()->int\n if true:give 1\nstart:say f()\n"),
        ("E207", "start\n 3+4\n"),
        ("E209", "start\n xs=[]\n"),
        ("E211", "start\n say [1]<[2]\n"),
        ("E216", "start\n if true:y=1\n say y\n"),
        ("E230", "kind K(A,B)\nstart\n k=K.A\n match k\n  A:say 1\n"),
        ("E301", "to f(n:int)\n n=2\nstart:f(1)\n"),
        ("E301", "start\n each i in 0..2:i=1\n"),
        ("E303", "to f(mut xs:[int]):xs.push(1)\nstart\n xs=[1]\n f(xs)\n"),
        ("E304", "to f(mut a:[int],mut b:[int]):a.push(b.len)\nstart\n xs=[1]\n f(mut xs,mut xs)\n"),
    ] {
        std::fs::write(d.join("a.kin"), text).unwrap();
        let o = kin_in(&d, &["run", "a.kin"]);
        assert!(!o.1 && o.0.starts_with(code), "{code}: {text}\n{}", o.0);
    }
    gone(d);
}
