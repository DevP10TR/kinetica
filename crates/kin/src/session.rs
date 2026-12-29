//! One PowerShell that stays: its variables, functions and modules live as long as the shell.
//! It shares our console; lines and answers go through a pipe.

use std::fs::File;
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::process::{Child, Command, Stdio};

#[derive(Default)]
pub struct Session(Option<(Child, BufReader<File>)>);

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn encode(b: &[u8]) -> String {
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}
fn decode(s: &str) -> Vec<u8> {
    let (mut v, mut n, mut bits) = (vec![], 0u32, 0);
    for x in s.bytes().filter_map(|b| LETTERS.iter().position(|l| *l == b)) {
        n = n << 6 | x as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            v.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    v
}

impl Session {
    fn start() -> Option<(Child, BufReader<File>)> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let name = format!("kin-{}-{}-{time:x}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let mut c = Command::new("powershell.exe");
        c.args(["-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", "Invoke-Expression $env:KIN_PS"]);
        c.env("KIN_PS", include_str!("session.ps1").replace("@NAME@", &name));
        if !std::io::stdin().is_terminal() {
            // The next lines in there are for us.
            c.stdin(Stdio::null());
        }
        let mut p = c.spawn().map_err(|e| println!("cannot start PowerShell: {e}")).ok()?;
        for _ in 0..3000 {
            if let Ok(f) = File::options().read(true).write(true).open(format!(r"\\.\pipe\{name}")) {
                return Some((p, BufReader::new(f)));
            }
            if !matches!(p.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = p.kill();
        println!("cannot talk to PowerShell");
        None
    }

    pub fn on(&self) -> bool {
        self.0.is_some()
    }

    /// Runs a line and takes over the folder and the variables of the system that it leaves.
    /// With `only_if`, runs it when PowerShell knows a command of that name; none when it does not. Gives the exit code.
    pub fn run(&mut self, line: &str, only_if: &str) -> Option<i32> {
        if self.0.is_none() {
            self.0 = Self::start();
        }
        let Some((_, pipe)) = &mut self.0 else { return Some(1) };
        let mut m = [crate::system::here(), line.replace('\0', ""), only_if.into()].join("\0");
        for (n, v) in std::env::vars_os() {
            m += &format!("\0{}={}", n.to_string_lossy(), v.to_string_lossy());
        }
        let mut answer = String::new();
        let sent = pipe.get_mut().write_all(format!("{}\n", encode(m.as_bytes())).as_bytes());
        if sent.is_err() || !pipe.read_line(&mut answer).is_ok_and(|n| n > 0) {
            // `exit` or ctrl+c ended it; the next line starts a new one.
            if let Some((mut p, _)) = self.0.take() {
                let _ = p.kill();
                let _ = p.wait();
            }
            println!("PowerShell has ended; its variables are gone");
            return Some(1);
        }
        let answer = decode(&answer);
        let answer = String::from_utf8_lossy(&answer);
        let mut a = answer.split('\0');
        let known = a.next().and_then(|s| s.parse().ok());
        crate::system::adopt(a.next().unwrap_or(""), a);
        known
    }
}

#[test]
fn letters_go_there_and_back() {
    for t in ["", "a", "ab", "abc", "zażółć\0gęślą"] {
        assert_eq!(decode(&encode(t.as_bytes())), t.as_bytes());
    }
    assert_eq!(encode(b"hello"), "aGVsbG8=");
}
