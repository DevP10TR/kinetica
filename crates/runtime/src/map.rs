//! Maps are written in Kinetica: `library/maps.kin`. This is what the rest of the runtime does with them.

use crate::*;

pub fn parts(t: i64) -> (usize, usize) {
    match desc(t) {
        Desc::Map(k, v) => (*k, *v),
        _ => unreachable!("not a map"),
    }
}
pub fn map_new() -> P {
    lib!(map_new() -> P)
}
/// Address of the value of `k`, added as zero if it is missing.
pub fn map_slot(p: P, k: i64, t: i64) -> P {
    lib!(map_slot(p => P, k => i64, t => i64) -> P)
}
/// Its entries, in their order: a hash that is 0 when the entry is removed, the key, the value.
unsafe fn live<'a>(p: P) -> impl Iterator<Item = &'a mut [i64; 3]> {
    let (all, n) = unsafe { (*p.add(2) as *mut [i64; 3], *p.add(3) as usize) };
    (0..n).map(move |i| unsafe { &mut *all.add(i) }).filter(|e| e[0] != 0)
}
/// Keys and values in their order.
pub unsafe fn pairs(p: P) -> Vec<(i64, i64)> {
    unsafe { live(p) }.map(|e| (e[1], e[2])).collect()
}
pub unsafe fn children(p: P, t: i64) -> Vec<(P, usize)> {
    let (kt, vt) = parts(t);
    if !is_heap(kt) && !is_heap(vt) {
        return vec![];
    }
    unsafe { live(p) }.flat_map(|e| [(e[1] as P, kt), (e[2] as P, vt)]).filter(|x| is_heap(x.1)).collect()
}
pub unsafe fn free_table(p: P) {
    lib!(map_drop(p => P) -> ())
}
/// A copy that shares keys and values.
pub unsafe fn copy(p: P, t: i64) -> P {
    lib!(map_copy(p => P, t => i64) -> P)
}
pub unsafe fn same(p: P, q: P, t: i64) -> bool {
    let (kt, vt) = parts(t);
    let find = |k: i64| if is_heap(kt) { lib!(map_find_str(q => P, k => i64) -> P) } else { lib!(map_find(q => P, k => i64) -> P) };
    unsafe {
        *p.add(1) == *q.add(1)
            && live(p).all(|e| {
                let v = find(e[1]);
                !v.is_null() && eq(e[2], *v, vt as i64) != 0
            })
    }
}
pub unsafe fn show(p: P, t: i64, out: &mut String) {
    let (kt, vt) = parts(t);
    out.push('{');
    for (i, e) in unsafe { live(p) }.enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        fmt(e[1], kt as i64, true, out);
        out.push_str(": ");
        fmt(e[2], vt as i64, true, out);
    }
    out.push('}');
}
/// Replaces every reference held by the map.
pub unsafe fn each_ref(p: P, t: i64, f: &mut dyn FnMut(i64, usize) -> i64) {
    let (kt, vt) = parts(t);
    for e in unsafe { live(p) } {
        if is_heap(kt) {
            e[1] = f(e[1], kt);
        }
        if is_heap(vt) {
            e[2] = f(e[2], vt);
        }
    }
    // The key of the last entry used may have moved.
    unsafe { *p.add(6) = 0 };
}
