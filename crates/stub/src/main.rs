//! Start of every built program: finds the code that `kin build` added to this
//! file, connects it to the runtime and runs it.

unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut u8;
    fn AttachConsole(id: u32) -> i32;
}

fn main() {
    unsafe {
        // A program with a window has no console, but can write to the one it was started from.
        AttachConsole(u32::MAX);
        let base = GetModuleHandleW(std::ptr::null());
        let r16 = |o: usize| (base.add(o) as *const u16).read_unaligned() as usize;
        let r32 = |o: usize| (base.add(o) as *const u32).read_unaligned() as usize;
        let pe = r32(0x3c);
        let table = pe + 24 + r16(pe + 20);
        let sec = (0..r16(pe + 6)).map(|i| table + 40 * i).find(|h| std::slice::from_raw_parts(base.add(*h), 8) == b".kin\0\0\0\0");
        let Some(sec) = sec else {
            eprintln!("this file is a part of kin and does nothing by itself");
            std::process::exit(2);
        };
        let kin = r32(sec + 12);
        let f = |i: usize| r32(kin + 4 * i);
        let bytes = |at: usize, len: usize| std::slice::from_raw_parts(base.add(kin + at), len);
        kinrt::set_types(bytes(f(1), f(2)));
        let mut names = std::str::from_utf8_unchecked(bytes(f(3), f(4))).split('\n');
        kinrt::set_file(names.next().unwrap());
        kinrt::set_args(std::env::args().skip(1).collect());
        let syms = kinrt::symbols();
        let table = base.add(f(5)) as *mut usize;
        for (i, n) in names.filter(|n| !n.is_empty()).enumerate() {
            let a = match n {
                _ => kinrt::plain_symbol(n).or_else(|| syms.iter().find(|s| n.strip_prefix("rt_") == Some(s.0)).map(|s| s.2)).unwrap_or_else(|| {
                    eprintln!("damaged program: {n} is missing");
                    std::process::exit(2);
                }),
            };
            *table.add(i) = a;
        }
        kinrt::run_entry(base as usize + kin + f(0));
    }
}
