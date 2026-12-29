//! Maps keep the order in which keys were added.
//! Object: { rc, len, table }.

use crate::*;

#[repr(C)]
struct Entry {
    /// 0 marks a removed entry.
    hash: u64,
    k: i64,
    v: i64,
}
struct Table {
    e: Vec<Entry>,
    /// 0 is empty, `n + 1` points at entry `n`. The size is a power of two.
    idx: Vec<u32>,
    /// The entry used last, for the common `m[k] = (m.get(k) ?? 0) + 1`.
    last: usize,
}

unsafe fn table<'a>(p: P) -> &'a mut Table {
    unsafe { &mut *(*p.add(2) as *mut Table) }
}
fn parts(t: i64) -> (usize, usize) {
    match desc(t) {
        Desc::Map(k, v) => (*k, *v),
        _ => unreachable!("not a map"),
    }
}
fn mix(h: u64) -> u64 {
    let r = (h ^ 0x9E37_79B9_7F4A_7C15) as u128 * 0xD6E8_FEB8_6659_FD93;
    (r as u64 ^ (r >> 64) as u64) | 1 << 63
}
fn hash(k: i64, text: bool) -> u64 {
    if !text {
        return mix(k as u64);
    }
    let b = unsafe { st(k as P) }.as_bytes();
    let mut h = b.len() as u64;
    let mut c = b.chunks_exact(8);
    for w in &mut c {
        h = mix(h ^ u64::from_le_bytes(w.try_into().unwrap()));
    }
    let mut last = [0; 8];
    last[..c.remainder().len()].copy_from_slice(c.remainder());
    mix(h ^ u64::from_le_bytes(last))
}
impl Table {
    fn find(&self, h: u64, k: i64, text: bool) -> Option<usize> {
        if self.idx.is_empty() {
            return None;
        }
        let mask = self.idx.len() - 1;
        let mut i = h as usize & mask;
        loop {
            let n = self.idx[i] as usize;
            if n == 0 {
                return None;
            }
            let e = &self.e[n - 1];
            if e.hash == h && (e.k == k || text && unsafe { st(e.k as P) == st(k as P) }) {
                return Some(n - 1);
            }
            i = (i + 1) & mask;
        }
    }
    fn link(&mut self, n: usize) {
        let mask = self.idx.len() - 1;
        let mut i = self.e[n].hash as usize & mask;
        while self.idx[i] != 0 {
            i = (i + 1) & mask;
        }
        self.idx[i] = n as u32 + 1;
    }
    fn add(&mut self, h: u64, k: i64) -> usize {
        if (self.e.len() + 1) * 4 > self.idx.len() * 3 {
            self.e.retain(|e| e.hash != 0);
            self.last = 0;
            let size = ((self.e.len() + 1) * 2).next_power_of_two().max(8);
            if size > u32::MAX as usize {
                fail("R07", 0, "out of memory");
            }
            self.idx.clear();
            self.idx.resize(size, 0);
            (0..self.e.len()).for_each(|n| self.link(n));
        }
        self.e.push(Entry { hash: h, k, v: 0 });
        self.link(self.e.len() - 1);
        self.e.len() - 1
    }
}

pub extern "C" fn map_new() -> P {
    unsafe {
        let p = new_obj(3);
        *p.add(1) = 0;
        *p.add(2) = Box::into_raw(Box::new(Table { e: vec![], idx: vec![], last: 0 })) as i64;
        p
    }
}
impl Table {
    /// `find` that starts with the entry used last. Only for a map that one
    /// thread owns, because it remembers the result.
    fn near(&mut self, h: u64, k: i64, text: bool) -> Option<usize> {
        if let Some(e) = self.e.get(self.last)
            && e.k == k
            && e.hash == h
        {
            return Some(self.last);
        }
        let r = self.find(h, k, text);
        self.last = r.unwrap_or(self.last);
        r
    }
}
/// Address of the value of `k`, or null.
#[inline]
fn lookup(p: P, k: i64, text: bool) -> P {
    let m = unsafe { table(p) };
    let h = hash(k, text);
    let n = if unsafe { *p } > 0 { m.near(h, k, text) } else { m.find(h, k, text) };
    n.map_or(std::ptr::null_mut(), |n| &raw mut m.e[n].v)
}
pub extern "C" fn map_find(p: P, k: i64) -> P {
    lookup(p, k, false)
}
pub extern "C" fn map_find_str(p: P, k: i64) -> P {
    lookup(p, k, true)
}
/// `map_slot` for keys that are not text.
pub extern "C" fn map_put(p: P, k: i64) -> P {
    let (m, h) = (unsafe { table(p) }, hash(k, false));
    let n = m.near(h, k, false).unwrap_or_else(|| {
        unsafe { *p.add(1) += 1 };
        m.add(h, k)
    });
    &mut m.e[n].v
}
/// Address of the value of `k`, added as zero if it is missing.
pub extern "C" fn map_slot(p: P, k: i64, t: i64) -> P {
    let text = is_heap(parts(t).0);
    let (m, h) = (unsafe { table(p) }, hash(k, text));
    let n = m.near(h, k, text).unwrap_or_else(|| unsafe {
        if text {
            retain(k);
        }
        *p.add(1) += 1;
        m.add(h, k)
    });
    &mut m.e[n].v
}
/// Address of the value of `k`, which must exist.
pub extern "C" fn map_at(p: P, k: i64, t: i64, pos: i64) -> P {
    let kt = parts(t).0;
    let m = unsafe { table(p) };
    match m.find(hash(k, is_heap(kt)), k, is_heap(kt)) {
        Some(n) => &mut m.e[n].v,
        None => {
            let mut s = String::new();
            fmt(k, kt as i64, true, &mut s);
            fail("R08", pos, &format!("the map has no key {s}"))
        }
    }
}
/// `T?` around a value that is already owned.
unsafe fn optional(v: i64, t: usize) -> P {
    if boxed(t) { some(v) } else { v as P }
}
pub extern "C" fn map_get(p: P, k: i64, t: i64) -> P {
    let (kt, vt) = parts(t);
    let m = unsafe { table(p) };
    m.find(hash(k, is_heap(kt)), k, is_heap(kt)).map_or(std::ptr::null_mut(), |n| unsafe {
        if is_heap(vt) {
            retain(m.e[n].v);
        }
        optional(m.e[n].v, vt)
    })
}
pub extern "C" fn map_has(p: P, k: i64, t: i64) -> i64 {
    let text = is_heap(parts(t).0);
    unsafe { table(p) }.find(hash(k, text), k, text).is_some() as i64
}
pub extern "C" fn map_remove(p: P, k: i64, t: i64) -> P {
    let (kt, vt) = parts(t);
    let m = unsafe { table(p) };
    let Some(n) = m.find(hash(k, is_heap(kt)), k, is_heap(kt)) else { return std::ptr::null_mut() };
    let e = &mut m.e[n];
    e.hash = 0;
    unsafe {
        if is_heap(kt) {
            release(e.k as P, kt as i64);
        }
        *p.add(1) -= 1;
        optional(e.v, vt)
    }
}
/// Keys and values in their order.
pub unsafe fn pairs(p: P) -> Vec<(i64, i64)> {
    unsafe { table(p) }.e.iter().filter(|e| e.hash != 0).map(|e| (e.k, e.v)).collect()
}
/// References held by the entries, with their types.
unsafe fn refs(p: P, t: i64) -> impl Iterator<Item = (i64, usize)> {
    let (kt, vt) = parts(t);
    let live = unsafe { table(p) }.e.iter().filter(|e| e.hash != 0);
    live.flat_map(move |e| [(e.k, kt), (e.v, vt)]).filter(|x| is_heap(x.1))
}
pub unsafe fn children(p: P, t: i64) -> Vec<(P, usize)> {
    unsafe { refs(p, t) }.map(|(v, t)| (v as P, t)).collect()
}
pub extern "C" fn map_clear(p: P, t: i64) {
    unsafe {
        let old = children(p, t);
        let m = table(p);
        m.e.clear();
        m.idx.clear();
        m.last = 0;
        *p.add(1) = 0;
        old.into_iter().for_each(|(v, t)| release(v, t as i64));
    }
}
pub unsafe fn free_table(p: P) {
    unsafe {
        drop(Box::from_raw(*p.add(2) as *mut Table));
        free_obj(p, 3);
    }
}
/// A copy that shares keys and values.
pub unsafe fn copy(p: P, t: i64) -> P {
    unsafe {
        refs(p, t).for_each(|x| retain(x.0));
        let n = map_new();
        let (from, to) = (table(p), table(n));
        to.e.reserve(from.e.len());
        for e in from.e.iter().filter(|e| e.hash != 0) {
            let i = to.add(e.hash, e.k);
            to.e[i].v = e.v;
        }
        *n.add(1) = *p.add(1);
        n
    }
}
fn column(p: P, t: usize, get: impl Fn(&Entry) -> i64) -> P {
    unsafe {
        let v: Vec<i64> = table(p).e.iter().filter(|e| e.hash != 0).map(get).collect();
        if is_heap(t) {
            v.iter().for_each(|x| retain(*x));
        }
        if matches!(desc(t as i64), Desc::Bool) {
            let b: Vec<u8> = v.iter().map(|x| *x as u8).collect();
            return mk_list_raw(b.as_ptr(), b.len(), 1);
        }
        mk_list(&v)
    }
}
pub extern "C" fn map_keys(p: P, t: i64) -> P {
    column(p, parts(t).0, |e| e.k)
}
pub extern "C" fn map_values(p: P, t: i64) -> P {
    column(p, parts(t).1, |e| e.v)
}
/// The first entry at or after `i`, or -1.
pub extern "C" fn map_next(p: P, i: i64) -> i64 {
    let e = unsafe { &table(p).e };
    (i as usize..e.len()).find(|n| e[*n].hash != 0).map_or(-1, |n| n as i64)
}
/// Address of an entry: the key is at 8, the value at 16.
pub extern "C" fn map_entry(p: P, i: i64) -> P {
    unsafe { &raw mut table(p).e[i as usize] as P }
}
pub unsafe fn same(p: P, q: P, t: i64) -> bool {
    let (kt, vt) = parts(t);
    unsafe {
        let (a, b) = (table(p), table(q));
        *p.add(1) == *q.add(1)
            && a.e.iter().filter(|e| e.hash != 0).all(|e| b.find(e.hash, e.k, is_heap(kt)).is_some_and(|n| eq(e.v, b.e[n].v, vt as i64) != 0))
    }
}
pub unsafe fn show(p: P, t: i64, out: &mut String) {
    let (kt, vt) = parts(t);
    out.push('{');
    for (i, e) in unsafe { table(p) }.e.iter().filter(|e| e.hash != 0).enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        fmt(e.k, kt as i64, true, out);
        out.push_str(": ");
        fmt(e.v, vt as i64, true, out);
    }
    out.push('}');
}
/// Replaces every reference held by the map.
pub unsafe fn each_ref(p: P, t: i64, f: &mut dyn FnMut(i64, usize) -> i64) {
    let (kt, vt) = parts(t);
    for e in unsafe { table(p) }.e.iter_mut().filter(|e| e.hash != 0) {
        if is_heap(kt) {
            e.k = f(e.k, kt);
        }
        if is_heap(vt) {
            e.v = f(e.v, vt);
        }
    }
}
