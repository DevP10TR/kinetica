use std::path::{Path, PathBuf};
use std::process::Command;

include!("icon/res.rs");

fn main() {
    println!("cargo::rustc-check-cfg=cfg(llvm)");
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let root = root.canonicalize().unwrap();
    let root = PathBuf::from(root.to_str().unwrap().trim_start_matches(r"\\?\"));

    add_icons(&[root.join("crates/kin/icon/kinetica.ico"), root.join("crates/kin/icon/script.ico")]);

    // The program that every built executable starts from.
    for d in ["crates/stub", "crates/runtime", "library/kin.library"] {
        println!("cargo::rerun-if-changed={}", root.join(d).display());
    }
    let dir = root.join("target/stub");
    let ok = Command::new(std::env::var("CARGO").unwrap())
        .args(["build", "--release", "-p", "kin-stub", "--target-dir"])
        .arg(&dir)
        .current_dir(&root)
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status()
        .unwrap();
    assert!(ok.success(), "cannot build the stub");
    println!("cargo::rustc-env=KIN_STUB={}", dir.join("release/kin-stub.exe").display());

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
