//! A small linker: puts one object file into the stub executable as two new
//! sections, so that building needs no other tools.
//!
//! `.kin`  (read, execute): header, code, constants, type table, import names
//! `.kind` (read, write):   import table, filled by the stub at start

const STUB: &[u8] = include_bytes!(env!("KIN_STUB"));

fn u16_(b: &[u8], i: usize) -> usize {
    u16::from_le_bytes(b[i..i + 2].try_into().unwrap()) as usize
}
fn u32_(b: &[u8], i: usize) -> usize {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize
}
fn put32(b: &mut [u8], i: usize, v: usize) {
    b[i..i + 4].copy_from_slice(&(v as u32).to_le_bytes());
}

/// Code with its constants, types and names at `code_rva`, the address of its import table and
/// how many entries that has. It works at every address, as long as the table stays that far from it.
pub fn image(obj: &[u8], types: &[u8], file: &str, code_rva: usize, align: usize) -> Result<(Vec<u8>, usize, usize), String> {
    // ---- read the object ----
    let (n, symtab, nsym) = (u16_(obj, 2), u32_(obj, 8), u32_(obj, 12));
    let strtab = symtab + nsym * 18;
    let cstr = |b: &[u8]| String::from_utf8_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).into_owned();
    let mut out = vec![0u8; 32];
    let mut place: Vec<Option<usize>> = vec![];
    for i in 0..n {
        let h = 20 + 40 * i;
        let (size, raw, flags) = (u32_(obj, h + 16), u32_(obj, h + 20), u32_(obj, h + 36));
        let name = cstr(&obj[h..h + 8]);
        let keep = flags & 0x0200_0000 == 0 && flags & 0x800 == 0 && size > 0 && name != ".pdata" && name != ".xdata" && !name.starts_with(".debug") && !name.starts_with('/');
        if !keep {
            place.push(None);
            continue;
        }
        if flags & 0x8000_0000 != 0 {
            return Err(format!("section {name} is writable"));
        }
        out.resize(out.len().next_multiple_of(64), 0xcc);
        place.push(Some(out.len()));
        out.extend(&obj[raw..raw + size]);
    }
    let sym = |i: usize| -> (String, usize, usize) {
        let s = symtab + 18 * i;
        let name = if u32_(obj, s) == 0 { cstr(&obj[strtab + u32_(obj, s + 4)..]) } else { cstr(&obj[s..s + 8]) };
        (name, u32_(obj, s + 8), u16_(obj, s + 12))
    };

    // ---- apply relocations ----
    enum Fix {
        Code(usize),
        /// Entry of the import table.
        Import(usize),
    }
    let mut imports: Vec<String> = vec![];
    let mut thunks: Vec<(String, usize)> = vec![];
    let mut fixes: Vec<(usize, usize, Fix)> = vec![];
    let mut entry = None;
    let mut i = 0;
    while i < nsym {
        let (name, value, sec) = sym(i);
        if name == "kin_entry" && sec > 0 {
            entry = place[sec - 1].map(|p| p + value);
        }
        i += 1 + obj[symtab + 18 * i + 17] as usize;
    }
    for i in 0..n {
        let Some(at) = place[i] else { continue };
        let h = 20 + 40 * i;
        let (rel, mut count) = (u32_(obj, h + 24), u16_(obj, h + 32));
        let mut first = 0;
        if u32_(obj, h + 36) & 0x0100_0000 != 0 {
            // More than 65535 relocations: the first one holds the count.
            count = u32_(obj, rel);
            first = 1;
        }
        for r in first..count {
            let r = rel + 10 * r;
            let (name, value, sec) = sym(u32_(obj, r + 4));
            let where_ = at + u32_(obj, r);
            let kind = u16_(obj, r + 8);
            let extra = match kind {
                4..=9 => 4 + kind - 4,
                k => return Err(format!("unsupported relocation {k} to {name}")),
            };
            let target = if sec > 0 && sec < 0xfff0 {
                Fix::Code(place[sec - 1].ok_or(format!("{name} was dropped"))? + value)
            } else if let Some(s) = name.strip_prefix("__imp_") {
                Fix::Import(import(&mut imports, s))
            } else {
                // A plain call, such as memcpy: jump through the import table.
                let a = match thunks.iter().find(|t| t.0 == name) {
                    Some(t) => t.1,
                    None => {
                        out.resize(out.len().next_multiple_of(8), 0xcc);
                        let a = out.len();
                        out.extend([0xff, 0x25, 0, 0, 0, 0]);
                        fixes.push((a + 2, 4, Fix::Import(import(&mut imports, &name))));
                        thunks.push((name, a));
                        a
                    }
                };
                Fix::Code(a)
            };
            fixes.push((where_, extra, target));
        }
    }
    fn import(v: &mut Vec<String>, s: &str) -> usize {
        v.iter().position(|x| x == s).unwrap_or_else(|| {
            v.push(s.into());
            v.len() - 1
        })
    }

    // ---- data for the stub ----
    out.resize(out.len().next_multiple_of(16), 0);
    let types_at = out.len();
    out.extend(types);
    let names_at = out.len();
    let names = format!("{file}\n{}", imports.join("\n"));
    out.extend(names.as_bytes());
    let data_rva = (code_rva + out.len()).next_multiple_of(align);
    for (at, extra, t) in fixes {
        let to = match t {
            Fix::Code(o) => code_rva + o,
            Fix::Import(i) => data_rva + 8 * i,
        };
        let add = u32_(&out, at) as i32 as i64;
        let v = to as i64 + add - (code_rva + at + extra) as i64;
        out[at..at + 4].copy_from_slice(&i32::try_from(v).map_err(|_| "program is too large")?.to_le_bytes());
    }
    let entry = entry.ok_or("no entry point")?;
    for (i, v) in [entry, types_at, types.len(), names_at, names.len(), data_rva, imports.len()].into_iter().enumerate() {
        put32(&mut out, 4 * i, v);
    }
    Ok((out, data_rva, imports.len()))
}

/// `windowed` programs start without a console.
pub fn link(obj: &[u8], types: &[u8], file: &str, windowed: bool) -> Result<Vec<u8>, String> {
    let mut exe = STUB.to_vec();
    let pe = u32_(&exe, 0x3c);
    let nsec = u16_(&exe, pe + 6);
    let opt = pe + 24;
    if windowed {
        exe[opt + 68] = 2;
    }
    let table = opt + u16_(&exe, pe + 20);
    let (sect_align, file_align) = (u32_(&exe, opt + 32), u32_(&exe, opt + 36));
    let headers = u32_(&exe, opt + 60);
    if table + 40 * (nsec + 2) > headers {
        return Err("no room for new sections in the stub".into());
    }
    let last = table + 40 * (nsec - 1);
    let code_rva = (u32_(&exe, last + 12) + u32_(&exe, last + 8)).next_multiple_of(sect_align);

    let (out, data_rva, imports) = image(obj, types, file, code_rva, sect_align)?;

    // ---- write the executable ----
    let data = vec![0u8; (imports * 8).max(8)];
    for (k, (name, bytes, rva, flags)) in [(b".kin\0\0\0\0", &out, code_rva, 0x6000_0020u32), (b".kind\0\0\0", &data, data_rva, 0xC000_0040)].into_iter().enumerate() {
        let raw = exe.len().next_multiple_of(file_align);
        exe.resize(raw, 0);
        exe.extend(bytes);
        exe.resize(exe.len().next_multiple_of(file_align), 0);
        let h = table + 40 * (nsec + k);
        let raw_size = exe.len() - raw;
        exe[h..h + 40].fill(0);
        exe[h..h + 8].copy_from_slice(name);
        put32(&mut exe, h + 8, bytes.len());
        put32(&mut exe, h + 12, rva);
        put32(&mut exe, h + 16, raw_size);
        put32(&mut exe, h + 20, raw);
        put32(&mut exe, h + 36, flags as usize);
    }
    exe[pe + 6..pe + 8].copy_from_slice(&(nsec as u16 + 2).to_le_bytes());
    put32(&mut exe, opt + 56, (data_rva + data.len()).next_multiple_of(sect_align));
    Ok(exe)
}
