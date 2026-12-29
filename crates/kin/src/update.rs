//! `kin update`: the newest release from GitHub in the place of this program. `kin update back`
//! returns to the one before. Nothing asks the internet before a person writes this command.
use crate::setup::{me, replace, renew};
use std::path::{Path, PathBuf};
use std::process::Command;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const LIST: &str = "https://api.github.com/repos/DevP10TR/kinetica/releases?per_page=20";
const FILES: &str = "https://github.com/DevP10TR/kinetica/releases/download";
const MOST: usize = 400 << 20;

type Done<T> = Result<T, String>;

fn get(url: &str) -> Done<Vec<u8>> {
    let mut out = vec![];
    let status = kinrt::http::ask("GET", url, &["Accept: */*"], &[], &mut |_, b| {
        out.extend_from_slice(b);
        out.len() <= MOST
    })
    .map_err(|e| format!("{url}: {e}"))?;
    if status != 200 {
        return Err(format!("{url}: the server answers {status}"));
    }
    if out.len() > MOST { Err(format!("{url}: too large")) } else { Ok(out) }
}
fn text(url: &str) -> Done<String> {
    Ok(String::from_utf8_lossy(&get(url)?).into_owned())
}

/// 0.10.2 is newer than 0.9.0. Names of other forms are no versions.
fn number(v: &str) -> Option<[u32; 3]> {
    let p: Vec<u32> = v.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    p.try_into().ok()
}
/// The newest version among the names `"tag_name":"v0.2.0"` of the list.
fn newest(list: &str) -> Option<String> {
    list.split("\"tag_name\"").skip(1).filter_map(|p| p.trim_start().strip_prefix(':')?.trim_start().strip_prefix("\"v")?.split('"').next()).filter(|v| number(v).is_some()).max_by_key(|v| number(v)).map(String::from)
}

/// The sum that proves that a file came whole; Windows counts it.
pub fn sum(data: &[u8]) -> Done<String> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptHash(kind: usize, key: *const u8, key_len: u32, data: *const u8, len: u32, out: *mut u8, out_len: u32) -> i32;
    }
    const SHA256: usize = 0x41;
    let mut out = [0u8; 32];
    let r = unsafe { BCryptHash(SHA256, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) };
    if r != 0 { Err(format!("Windows cannot count SHA-256: {r:#x}")) } else { Ok(out.iter().map(|b| format!("{b:02x}")).collect()) }
}

fn version_of(exe: &Path) -> Option<String> {
    let o = Command::new(exe).arg("version").output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).trim().strip_prefix("kin ")?.to_string())
}
fn before(exe: &Path) -> PathBuf {
    exe.with_extension("before")
}

pub fn update(args: &[String]) -> Done<()> {
    match args.first().map(|s| s.as_str()) {
        None => forward(),
        Some("back") => back(),
        Some(_) => Err("kin update   or   kin update back".into()),
    }
}

fn forward() -> Done<()> {
    // The tests have a server of their own, on this computer.
    let (list, files) = match std::env::var("KIN_UPDATE_TEST") {
        Ok(u) if u.starts_with("http://127.0.0.1:") => (format!("{u}/list"), u),
        _ => (LIST.into(), FILES.into()),
    };
    let new = newest(&text(&list)?).ok_or("there is no release yet")?;
    if number(&new) <= number(VERSION) {
        println!("Kinetica {VERSION} is the newest");
        return Ok(());
    }
    println!("Downloading Kinetica {new}...");
    let sums = text(&format!("{files}/v{new}/SHA256SUMS.txt"))?;
    let should = sums.lines().find_map(|l| l.strip_suffix("kin.exe").map(str::trim)).filter(|s| s.len() == 64).ok_or("the release has no sum for kin.exe")?;
    let data = get(&format!("{files}/v{new}/kin.exe"))?;
    if !sum(&data)?.eq_ignore_ascii_case(should) {
        return Err("the file is damaged: its SHA-256 is not the one of the release. Nothing was changed".into());
    }
    let exe = me()?;
    let part = exe.with_file_name(format!("kin-{}.exe", std::process::id()));
    std::fs::write(&part, &data).map_err(|e| format!("cannot write {}: {e}", part.display()))?;
    let r = (|| {
        if version_of(&part).as_deref() != Some(&new) {
            return Err("the new program does not start here. Nothing was changed".to_string());
        }
        std::fs::copy(&exe, before(&exe)).map_err(|e| format!("cannot keep the present version: {e}"))?;
        replace(&part, &exe)
    })();
    let _ = std::fs::remove_file(&part);
    r?;
    renew(&exe)?;
    println!("Updated Kinetica {VERSION} to {new}\nUndo: kin update back");
    Ok(())
}

fn back() -> Done<()> {
    let exe = me()?;
    let old = before(&exe);
    if !old.exists() {
        return Err("there is no version from before".into());
    }
    let part = exe.with_file_name(format!("kin-{}.exe", std::process::id()));
    std::fs::rename(&old, &part).map_err(|e| format!("cannot read {}: {e}", old.display()))?;
    let v = version_of(&part);
    let r = if v.is_none() { Err("the version from before does not start".to_string()) } else { replace(&part, &exe) };
    if r.is_err() {
        let _ = std::fs::rename(&part, &old);
        return r;
    }
    let _ = std::fs::remove_file(&part);
    renew(&exe)?;
    println!("Kinetica {} is back", v.unwrap_or_default());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_and_sums() {
        let l = r#"[{"tag_name":"v0.9.0"},{"tag_name": "v0.10.1"},{"tag_name":"nightly"},{"tag_name":"v0.10.0"}]"#;
        assert_eq!(super::newest(l).as_deref(), Some("0.10.1"));
        assert_eq!(super::newest("[]"), None);
        assert_eq!(super::sum(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
