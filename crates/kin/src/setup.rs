//! `kin into`: puts the language into a project. `kin install`: makes Windows know it.
use std::path::{Path, PathBuf};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const BEGIN: &str = "<!-- kinetica: written by `kin into`; run it again to renew this part -->\n";
const END: &str = "<!-- /kinetica -->\n";

type Done<T> = Result<T, String>;

fn write(p: &Path, t: impl AsRef<[u8]>) -> Done<()> {
    std::fs::write(p, t).map_err(|e| format!("cannot write {}: {e}", p.display()))
}
fn make(d: &Path) -> Done<()> {
    std::fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))
}
fn me() -> Done<PathBuf> {
    std::env::current_exe().map_err(|e| e.to_string())
}
fn same(a: &Path, b: &Path) -> bool {
    a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

/// A program that runs cannot be written, but it can get another name.
fn replace(from: &Path, to: &Path) -> Done<()> {
    if same(from, to) {
        return Ok(());
    }
    let bad = |e: std::io::Error| format!("cannot write {}: {e}", to.display());
    let (new, old) = (to.with_extension("new"), to.with_extension("old"));
    std::fs::copy(from, &new).map_err(bad)?;
    let _ = std::fs::remove_file(&old);
    let had = to.exists();
    if had {
        std::fs::rename(to, &old).map_err(bad)?;
    }
    if let Err(e) = std::fs::rename(&new, to) {
        if had {
            let _ = std::fs::rename(&old, to);
        }
        return Err(bad(e));
    }
    let _ = std::fs::remove_file(&old);
    Ok(())
}

// ---- a project ----

/// The text of AGENTS.md: what a person wrote there stays.
fn agents(old: Option<String>) -> String {
    let text = crate::guide::AGENTS.replace('\r', "");
    let (title, rest) = text.split_once('\n').unwrap_or((&text, ""));
    let part = format!("{BEGIN}{title}\n\nThe language lies in this folder: `.kin/kin.exe` is the command `kin` of this text.\n{rest}{END}");
    let Some(old) = old.map(|o| o.replace('\r', "")).filter(|o| !o.trim().is_empty()) else { return part };
    match (old.find(BEGIN), old.find(END)) {
        (Some(a), Some(b)) if a < b => format!("{}{part}{}", &old[..a], &old[b + END.len()..]),
        _ => format!("{}\n\n{part}", old.trim_end()),
    }
}

/// Folders that belong to Windows or hold everything of a person are no projects.
fn refused(d: &Path) -> bool {
    let is = |v: &str| std::env::var_os(v).is_some_and(|v| same(d, Path::new(&v)));
    let inside = |v: &str| std::env::var_os(v).and_then(|v| Path::new(&v).canonicalize().ok()).is_some_and(|v| d.canonicalize().is_ok_and(|d| d.starts_with(v)));
    d.canonicalize().is_ok_and(|d| d.parent().is_none()) || is("USERPROFILE") || ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"].iter().any(|v| inside(v))
}

pub fn into(folder: Option<&str>) -> Done<()> {
    let d = std::path::absolute(folder.unwrap_or(".")).map_err(|e| e.to_string())?;
    let nearest = d.ancestors().find(|p| p.is_dir()).unwrap_or(&d);
    if refused(&d) || nearest != d && nearest.parent().is_some() && refused(nearest) && !std::env::var_os("USERPROFILE").is_some_and(|v| same(nearest, Path::new(&v))) {
        return Err(format!("{} is not a folder for a project; name one: kin into my_app", d.display()));
    }
    let own = d.join(".kin");
    make(&own)?;
    replace(&me()?, &own.join("kin.exe"))?;
    write(&own.join("version.txt"), format!("{VERSION}\n"))?;
    // Git leaves this folder out; a project needs no file of its own for that.
    write(&own.join(".gitignore"), "*\n")?;
    folder_icon(&own)?;
    let a = d.join("AGENTS.md");
    let old = match std::fs::read(&a) {
        Ok(b) => Some(String::from_utf8(b).map_err(|_| format!("{} is not UTF-8 text; it stays as it is", a.display()))?),
        Err(_) => None,
    };
    write(&a, agents(old))?;
    println!("OK Kinetica {VERSION} is in {}\n  AGENTS.md  what an AI model has to know\n  .kin       the language", d.display());
    Ok(())
}

/// Windows shows the logo on the folder, also where Kinetica is not installed.
fn folder_icon(d: &Path) -> Done<()> {
    let ini = d.join("desktop.ini");
    // A hidden file cannot be written over.
    win::attributes(&ini, win::NORMAL);
    write(&ini, "[.ShellClassInfo]\r\nIconResource=kin.exe,0\r\n")?;
    win::attributes(&ini, win::HIDDEN | win::SYSTEM);
    // This is how Windows knows that there is a desktop.ini; the folder can still be written.
    win::attributes(d, win::READ_ONLY);
    Ok(())
}

// ---- Windows ----

struct Place {
    /// Where the programs lie.
    dir: PathBuf,
    /// Already on PATH, by hand: nothing is copied and nothing is taken away.
    fixed: bool,
    /// Before `Software\Classes` and `Environment`.
    base: String,
    link: PathBuf,
    test: bool,
}
fn place() -> Done<Place> {
    let var = |v: &str| std::env::var_os(v).map(PathBuf::from).ok_or(format!("Windows does not tell %{v}%"));
    // The tests install into a folder and a key of their own.
    if let Some(t) = std::env::var_os("KIN_INSTALL_TEST").map(PathBuf::from) {
        let name = t.file_name().unwrap_or_default().to_string_lossy().into_owned();
        return Ok(Place { dir: t.join("Kinetica"), fixed: false, base: format!(r"Software\KineticaTest\{name}\"), link: t.join("Kinetica Terminal.lnk"), test: true });
    }
    let dir = var("LOCALAPPDATA")?.join(r"Programs\Kinetica");
    let link = var("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs\Kinetica Terminal.lnk");
    let here = me()?.parent().map(PathBuf::from).unwrap_or_default();
    let path = win::get(r"Environment", "Path").map(|p| p.0).unwrap_or_default();
    let fixed = !same(&here, &dir) && path.split(';').any(|p| !p.is_empty() && same(Path::new(p), &here));
    Ok(Place { dir: if fixed { here } else { dir }, fixed, base: String::new(), link, test: false })
}

const FILE: &str = "Kinetica.File";
const SCRIPT: &str = "Kinetica.Script";
const TERMINAL: &[(&str, &str)] = &[
    ("main.kin", include_str!("../../../terminal/main.kin")),
    ("grid.kin", include_str!("../../../terminal/grid.kin")),
    ("icons.kin", include_str!("../../../terminal/icons.kin")),
    ("keys.kin", include_str!("../../../terminal/keys.kin")),
    ("look.kin", include_str!("../../../terminal/look.kin")),
];

pub fn installed() -> bool {
    win::get(&format!(r"Software\Classes\{SCRIPT}\DefaultIcon"), "").is_some()
}

pub fn install() -> Done<()> {
    let p = place()?;
    make(&p.dir)?;
    let kin = p.dir.join("kin.exe");
    replace(&me()?, &kin)?;
    println!("OK kin.exe        {}", p.dir.display());

    let terminal = terminal(&p)?;
    println!("OK the terminal   {}", terminal.display());

    let classes = format!(r"{}Software\Classes", p.base);
    let exe = kin.display();
    let set = |key: &str, value: &str| win::set(&format!(r"{classes}\{key}"), "", value, false);
    // Icon 1 is the logo, icon 2 has the sign for "run".
    set(FILE, "Kinetica code")?;
    set(&format!(r"{FILE}\DefaultIcon"), &format!("\"{exe}\",0"))?;
    set(&format!(r"{FILE}\shell"), "open")?;
    set(&format!(r"{FILE}\shell\open\command"), &format!("\"{exe}\" code --window \"%1\""))?;
    set(&format!(r"{FILE}\shell\run"), "Run")?;
    set(&format!(r"{FILE}\shell\run\command"), &format!("\"{exe}\" open \"%1\" %*"))?;
    set(SCRIPT, "Kinetica script")?;
    set(&format!(r"{SCRIPT}\DefaultIcon"), &format!("\"{exe}\",1"))?;
    set(&format!(r"{SCRIPT}\shell"), "open")?;
    set(&format!(r"{SCRIPT}\shell\open\command"), &format!("\"{exe}\" open \"%1\" %*"))?;
    set(&format!(r"{SCRIPT}\shell\edit"), "Edit")?;
    set(&format!(r"{SCRIPT}\shell\edit\command"), &format!("\"{exe}\" code --window \"%1\""))?;
    set(".kin", FILE)?;
    set(".kinx", SCRIPT)?;
    println!("OK icons          .kin opens the code, .kinx runs");

    if !p.fixed {
        let key = format!("{}Environment", p.base);
        // The kind of the value stays: most have %NAMES% in them.
        let (old, expand) = win::get(&key, "Path").unwrap_or((String::new(), true));
        let dir = p.dir.display().to_string();
        if !old.split(';').any(|x| x.trim_end_matches('\\').eq_ignore_ascii_case(&dir)) {
            let new = if old.is_empty() { dir } else { format!("{};{dir}", old.trim_end_matches(';')) };
            win::set(&key, "Path", &new, expand)?;
        }
    }
    println!("OK the command    `kin` works in every new terminal");
    if shortcut(&p.link, &terminal) {
        println!("OK the Start menu Kinetica Terminal");
    } else {
        println!("the Start menu could not be changed; the terminal can do it in its settings");
    }
    if !p.test {
        win::tell();
    }
    println!("`kin install off` takes all of this back.");
    Ok(())
}

pub fn remove() -> Done<()> {
    let p = place()?;
    let classes = format!(r"{}Software\Classes", p.base);
    for (ext, kind) in [(".kin", FILE), (".kinx", SCRIPT)] {
        win::delete(&format!(r"{classes}\{kind}"));
        // Another program may have the files by now.
        if win::get(&format!(r"{classes}\{ext}"), "").is_some_and(|v| v.0 == kind) {
            win::delete(&format!(r"{classes}\{ext}"));
        }
    }
    let _ = std::fs::remove_file(&p.link);
    if !p.fixed {
        let key = format!("{}Environment", p.base);
        if let Some((old, expand)) = win::get(&key, "Path") {
            let dir = p.dir.display().to_string();
            let new: Vec<&str> = old.split(';').filter(|x| !x.trim_end_matches('\\').eq_ignore_ascii_case(&dir)).collect();
            if new.len() != old.split(';').count() {
                win::set(&key, "Path", &new.join(";"), expand)?;
            }
        }
        for f in ["terminal.exe", "terminal.old", "kin.old", "kin.exe"] {
            let _ = std::fs::remove_file(p.dir.join(f));
        }
        let _ = std::fs::remove_dir(&p.dir);
    }
    if !p.test {
        win::tell();
    }
    println!("OK Windows no longer knows Kinetica");
    if !p.fixed && p.dir.exists() {
        println!("A program there still runs; delete this folder later: {}", p.dir.display());
    }
    Ok(())
}

/// The terminal is written in Kinetica, so this program can make it.
fn terminal(p: &Place) -> Done<PathBuf> {
    // In a folder with the source of Kinetica it is there already.
    if p.fixed && let Some(t) = p.dir.parent().map(|d| d.join(r"terminal\terminal.exe")).filter(|t| t.exists()) {
        return Ok(t);
    }
    let d = std::env::temp_dir().join(format!("kin-terminal-{}", std::process::id()));
    make(&d)?;
    let work = || {
        for (n, t) in TERMINAL {
            write(&d.join(n), t)?;
        }
        println!("   making the terminal...");
        let out = d.join("terminal.exe");
        let o = std::process::Command::new(me()?).arg("build").arg(d.join("main.kin")).arg("-o").arg(&out).output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(format!("the terminal cannot be made: {}", String::from_utf8_lossy(&o.stderr)));
        }
        let to = p.dir.join("terminal.exe");
        replace(&out, &to)?;
        Ok(to)
    };
    let r = work();
    let _ = std::fs::remove_dir_all(&d);
    r
}

/// Windows writes shortcuts only through an object of its own, so PowerShell does it.
fn shortcut(link: &Path, exe: &Path) -> bool {
    let q = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    let s = format!(
        "$s = (New-Object -ComObject WScript.Shell).CreateShortcut({}); $s.TargetPath = {}; $s.WorkingDirectory = {}; $s.Description = 'Kinetica Terminal'; $s.Save()",
        q(link),
        q(exe),
        q(&home)
    );
    let ok = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &s]).output();
    ok.is_ok_and(|o| o.status.success()) && link.exists()
}

/// `kin.exe` was opened with a double click by somebody who does not have it yet.
pub fn offer() {
    use std::io::{IsTerminal, Write};
    if installed() || !std::io::stdin().is_terminal() || !win::own_console() {
        return;
    }
    print!("Install Kinetica {VERSION}? It adds the command `kin`, icons for .kin files and a terminal. [y/n] ");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
    if matches!(s.trim().to_lowercase().as_str(), "y" | "yes" | "t" | "tak")
        && let Err(e) = install()
    {
        println!("{e}");
    }
}

mod win {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    pub const READ_ONLY: u32 = 1;
    pub const HIDDEN: u32 = 2;
    pub const SYSTEM: u32 = 4;
    pub const NORMAL: u32 = 0x80;
    const USER: isize = 0x8000_0001u32 as i32 as isize;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(key: isize, sub: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut u8, len: *mut u32) -> i32;
        fn RegSetKeyValueW(key: isize, sub: *const u16, name: *const u16, kind: u32, data: *const u8, len: u32) -> i32;
        fn RegDeleteTreeW(key: isize, sub: *const u16) -> i32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, a: usize, b: usize);
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendMessageTimeoutW(window: isize, msg: u32, w: usize, l: *const u16, flags: u32, ms: u32, out: *mut usize) -> isize;
    }
    unsafe extern "system" {
        fn SetFileAttributesW(p: *const u16, a: u32) -> i32;
        fn GetConsoleProcessList(ids: *mut u32, n: u32) -> u32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    pub fn attributes(p: &Path, a: u32) {
        let p: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
        unsafe { SetFileAttributesW(p.as_ptr(), a) };
    }
    /// Whether this program is alone in its console, so it was not started from a terminal.
    pub fn own_console() -> bool {
        let mut ids = [0; 4];
        unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 4) == 1 }
    }
    /// A text of this user, and whether %NAMES% in it stand for other values.
    pub fn get(key: &str, name: &str) -> Option<(String, bool)> {
        let (key, name) = (wide(key), wide(name));
        let (mut kind, mut len) = (0, 0);
        // Texts only, as they were written.
        const HOW: u32 = 0x2 | 0x4 | 0x1000_0000;
        unsafe {
            if RegGetValueW(USER, key.as_ptr(), name.as_ptr(), HOW, &mut kind, std::ptr::null_mut(), &mut len) != 0 {
                return None;
            }
            let mut b = vec![0u16; len as usize / 2 + 1];
            len = b.len() as u32 * 2;
            if RegGetValueW(USER, key.as_ptr(), name.as_ptr(), HOW, &mut kind, b.as_mut_ptr().cast(), &mut len) != 0 {
                return None;
            }
            let n = b.iter().position(|c| *c == 0).unwrap_or(b.len());
            Some((String::from_utf16_lossy(&b[..n]), kind == 2))
        }
    }
    pub fn set(key: &str, name: &str, value: &str, expand: bool) -> Result<(), String> {
        let (k, n, v) = (wide(key), wide(name), wide(value));
        let r = unsafe { RegSetKeyValueW(USER, k.as_ptr(), n.as_ptr(), if expand { 2 } else { 1 }, v.as_ptr().cast(), v.len() as u32 * 2) };
        if r == 0 { Ok(()) } else { Err(format!("Windows refused to change {key}: error {r}")) }
    }
    pub fn delete(key: &str) {
        unsafe { RegDeleteTreeW(USER, wide(key).as_ptr()) };
    }
    /// Icons and PATH are read again by programs that already run.
    pub fn tell() {
        let what = wide("Environment");
        let mut out = 0;
        unsafe {
            SHChangeNotify(0x0800_0000, 0, 0, 0);
            SendMessageTimeoutW(0xffff, 0x1a, 0, what.as_ptr(), 2, 2000, &mut out);
        }
    }
}
