include!("../kin/icon/res.rs");

fn main() {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    add_icons(&[root.join("../kin/icon/kinetica.ico")]);
}
