use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(llvm)");
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let root = root.canonicalize().unwrap();
    let root = PathBuf::from(root.to_str().unwrap().trim_start_matches(r"\\?\"));

    // Made with `kin parts icons crates/kin/icon/icons.res`.
    let icons = root.join("crates/kin/icon/icons.res");
    println!("cargo::rerun-if-changed={}", icons.display());
    println!("cargo::rustc-link-arg-bins={}", icons.display());

    // LLVM is optional: without it `kin run` works and `kin build` says what is missing.
    let llvm = root.join("third_party/llvm");
    let config = llvm.join("bin/llvm-config.exe");
    println!("cargo::rerun-if-changed={}", config.display());
    if !Path::new(&config).exists() {
        return;
    }
    let o = Command::new(&config).args(["--libs", "--link-static", "x86", "passes", "irreader"]).output().unwrap();
    println!("cargo::rustc-link-search=native={}", llvm.join("lib").display());
    for l in String::from_utf8(o.stdout).unwrap().split_whitespace() {
        let name = Path::new(l).file_stem().unwrap().to_str().unwrap().trim_start_matches("-l");
        println!("cargo::rustc-link-lib=static={name}");
    }
    for l in ["psapi", "shell32", "ole32", "uuid", "advapi32", "ws2_32", "ntdll", "libcpmt"] {
        println!("cargo::rustc-link-lib={l}");
    }
    println!("cargo::rustc-cfg=llvm");
}
