// Included by the build scripts of `kin` and the stub: gives an .exe its icons,
// number 1, 2 and so on, as a resource file, which the linker of Windows takes directly.
fn add_icons(icons: &[std::path::PathBuf]) {
    icons.iter().for_each(|i| println!("cargo::rerun-if-changed={}", i.display()));
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let mut out = vec![];
    let mut add = |kind: u16, id: u16, data: &[u8]| {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(32u32.to_le_bytes());
        for v in [0xffff, kind, 0xffff, id, 0, 0, if kind == 0 { 0 } else { 0x1010 }, 0, 0, 0, 0, 0u16] {
            out.extend(v.to_le_bytes());
        }
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    };
    add(0, 0, &[]);
    let mut id = 0;
    for (k, ico) in icons.iter().enumerate() {
        let b = std::fs::read(ico).unwrap();
        let n = u16::from_le_bytes([b[4], b[5]]) as usize;
        let mut group = b[..6].to_vec();
        for i in 0..n {
            let e = &b[6 + 16 * i..22 + 16 * i];
            let u = |k: usize| u32::from_le_bytes(e[k..k + 4].try_into().unwrap()) as usize;
            id += 1;
            add(3, id, &b[u(12)..u(12) + u(8)]);
            group.extend(&e[..12]);
            group.extend(id.to_le_bytes());
        }
        add(14, k as u16 + 1, &group);
    }
    let to = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("icon.res");
    std::fs::write(&to, out).unwrap();
    println!("cargo::rustc-link-arg-bins={}", to.display());
}
