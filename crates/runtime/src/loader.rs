//! Ready machine code that is a part of the file: the compiler, and the library in Kinetica
//! (folder `library`), whose functions take the place of those here.

use crate::Symbol;
use std::sync::OnceLock;

/// Made with `kin parts library library/all.kin library/kin.library`.
const LIBRARY: &[u8] = include_bytes!("../../../library/kin.library");

unsafe extern "system" {
    fn VirtualAlloc(at: *mut u8, size: usize, how: u32, access: u32) -> *mut u8;
    fn VirtualProtect(at: *mut u8, size: usize, access: u32, old: *mut u32) -> i32;
}

/// Puts the code into memory and gives the address of its start,
/// its types and the first line of its names.
pub fn load<'a>(seed: &'a [u8], known: &dyn Fn(&str) -> Option<usize>) -> Option<(usize, &'a [u8], &'a str)> {
    let f = |i: usize| Some(u32::from_le_bytes(seed.get(4 * i..4 * i + 4)?.try_into().ok()?) as usize);
    let (entry, types, names, data, imports) = (f(0)?, seed.get(f(1)?..f(1)? + f(2)?)?, seed.get(f(3)?..f(3)? + f(4)?)?, f(5)?, f(6)?);
    let mut table = vec![];
    for n in std::str::from_utf8(names).ok()?.split('\n').skip(1).filter(|n| !n.is_empty()) {
        table.push(crate::plain_symbol(n).or_else(|| known(n.strip_prefix("rt_")?))?);
    }
    if table.len() != imports || data < seed.len() {
        return None;
    }
    let base = unsafe {
        let base = VirtualAlloc(std::ptr::null_mut(), data + 8 * imports.max(1), 0x3000, 0x04);
        if base.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(seed.as_ptr(), base, seed.len());
        std::ptr::copy_nonoverlapping(table.as_ptr(), base.add(data).cast(), table.len());
        let mut old = 0;
        // From now on the code can run, but nothing can change it.
        if VirtualProtect(base, data, 0x20, &mut old) == 0 {
            return None;
        }
        base as usize
    };
    Some((base + entry, types, std::str::from_utf8(names).ok()?.split('\n').next()?))
}

/// The functions of the library, which is loaded at the first question.
pub fn library() -> &'static [Symbol] {
    static ALL: OnceLock<Vec<Symbol>> = OnceLock::new();
    ALL.get_or_init(|| {
        if LIBRARY.is_empty() {
            return vec![];
        }
        let own = crate::own_symbols();
        let (start, types, names) = load(LIBRARY, &|n| own.iter().find(|s| s.0 == n).map(|s| s.2)).expect("the library in this file is damaged");
        crate::set_library_types(types);
        let names: Vec<(&str, &str)> = names.split('\t').filter_map(|n| n.split_once(' ')).collect();
        let mut table = vec![0usize; names.len()];
        let fill: extern "C" fn(i64, *mut usize) = unsafe { std::mem::transmute(start) };
        fill(crate::modern(), table.as_mut_ptr());
        names.iter().zip(table).map(|(n, a)| (n.0, n.1, a)).collect()
    })
}
/// The address of one of them, for the runtime itself.
pub fn function(name: &str) -> usize {
    library().iter().find(|s| s.0 == name).unwrap_or_else(|| panic!("the library has no {name}")).2
}
/// `lib!(map_new() -> P)` calls a function of the library.
#[macro_export]
macro_rules! lib {
    ($n:ident($($a:expr => $t:ty),*) -> $r:ty) => {{
        static AT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let f = *AT.get_or_init(|| $crate::loader::function(stringify!($n)));
        let f: extern "C" fn($($t),*) -> $r = unsafe { std::mem::transmute(f) };
        f($($a),*)
    }};
}
