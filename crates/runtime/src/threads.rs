//! `parallel(f, list, ...)`: calls `f` for every element on all processor cores.
//!
//! Reference counts are not atomic, so nothing that two threads can see may be
//! counted. Arguments are frozen first: their counts become negative, like those
//! of literals, so every thread reads them and nobody frees or changes them in
//! place (changing makes a copy). Results are made independent of frozen objects
//! before the calling thread gets them.

use crate::*;
use std::cell::Cell;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Condvar};

const FROZEN: i64 = i64::MIN / 2;

type Work = extern "C" fn(P, i64, P);
struct Job {
    f: Work,
    args: usize,
    list: usize,
    out: usize,
    n: usize,
    step: usize,
    ret: i64,
    next: AtomicUsize,
    done: Mutex<usize>,
    end: Condvar,
}
static JOBS: Mutex<Vec<Arc<Job>>> = Mutex::new(vec![]);
static WAKE: Condvar = Condvar::new();
static WORKERS: AtomicUsize = AtomicUsize::new(0);
thread_local!(static INSIDE: Cell<bool> = const { Cell::new(false) });

impl Job {
    fn work(&self) {
        INSIDE.set(true);
        loop {
            let a = self.next.fetch_add(self.step, Relaxed);
            if a >= self.n {
                break;
            }
            let b = (a + self.step).min(self.n);
            for i in a..b {
                unsafe {
                    let out = (self.out as P).add(i);
                    (self.f)(self.args as P, read(self.list as P, i), out);
                    if self.ret >= 0 && is_heap(self.ret as usize) {
                        *out = own(*out, self.ret as usize);
                    }
                }
            }
            let mut d = self.done.lock().unwrap();
            *d += b - a;
            if *d == self.n {
                self.end.notify_all();
            }
        }
        INSIDE.set(false);
    }
}

/// Calls `f` for every object that `p` holds directly and stores what it returns.
unsafe fn each_ref(p: P, t: usize, f: &mut dyn FnMut(i64, usize) -> i64) {
    unsafe {
        match desc(t as i64) {
            Desc::List(e) if is_heap(*e) => items_mut(p).iter_mut().for_each(|v| *v = f(*v, *e)),
            Desc::Struct(_, fs) => {
                for (i, x) in fs.iter().enumerate().filter(|x| is_heap(x.1.1)) {
                    *p.add(1 + i) = f(*p.add(1 + i), x.1);
                }
            }
            Desc::Enum(_, vs) => {
                for (i, x) in super::case(p, vs).0.1.iter().enumerate().filter(|x| is_heap(x.1.1)) {
                    *p.add(2 + i) = f(*p.add(2 + i), x.1);
                }
            }
            Desc::Map(..) => map::each_ref(p, t as i64, f),
            Desc::Fn => {
                for (i, x) in super::captured(p).iter().enumerate().filter(|x| is_heap(*x.1)) {
                    *p.add(3 + i) = f(*p.add(3 + i), *x);
                }
            }
            Desc::Opt(e) if boxed(*e) && is_heap(*e) => *p.add(1) = f(*p.add(1), *e),
            Desc::Opt(e) if !boxed(*e) => each_ref(p, *e, f),
            _ => {}
        }
    }
}

/// Freezes everything that can be reached from `p`; `saved` gets the old counts.
pub unsafe fn freeze(p: P, t: usize, saved: &mut Vec<(P, i64)>) {
    let mut todo = vec![(p, t)];
    while let Some((p, t)) = todo.pop() {
        unsafe {
            if !is_heap(t) || p.is_null() || *p < 0 {
                continue;
            }
            saved.push((p, *p));
            *p = FROZEN;
            each_ref(p, t, &mut |v, t| {
                todo.push((v as P, t));
                v
            });
        }
    }
}

/// A copy that shares nothing with `p`, so that another thread can have it.
pub unsafe fn copy(p: P, t: usize) -> P {
    let mut saved = vec![];
    unsafe {
        freeze(p, t, &mut saved);
        let c = own(p as i64, t) as P;
        for (p, n) in saved {
            *p = n;
        }
        c
    }
}

/// A copy of a function that every thread may call at any time: like a literal, it is never counted.
pub unsafe fn forever(f: P) -> P {
    let t = unsafe { &*TYPES.load(Relaxed) }.iter().position(|d| matches!(d, Desc::Fn)).unwrap_or(0);
    unsafe {
        let f = copy(f, t);
        let mut all = vec![];
        freeze(f, t, &mut all);
        all.iter().for_each(|(p, _)| **p = i64::MIN);
        if COUNT_OBJECTS.load(Relaxed) {
            LIVE_OBJECTS.fetch_sub(all.len() as u64, Relaxed);
        }
        f
    }
}

/// Constants that are lists, maps or structs, by number.
type Consts = std::sync::RwLock<Vec<usize>>;
static CONSTS: Consts = Consts::new(vec![]);
/// Those of the compiler, which stay.
static OWN_CONSTS: Consts = Consts::new(vec![]);
fn consts(i: i64) -> (&'static Consts, usize) {
    if i < crate::OWN { (&CONSTS, i as usize) } else { (&OWN_CONSTS, (i - crate::OWN) as usize) }
}
pub fn forget_consts() {
    CONSTS.write().unwrap().clear();
}
pub extern "C" fn const_get(i: i64) -> P {
    let (all, i) = consts(i);
    all.read().unwrap().get(i).map_or(std::ptr::null_mut(), |p| *p as P)
}
/// Keeps `p` for the rest of the program. Like literals, it is never counted.
pub extern "C" fn const_set(i: i64, p: P, t: i64) -> P {
    let (all, i) = consts(i);
    let mut v = all.write().unwrap();
    if v.len() <= i {
        v.resize(i + 1, 0);
    }
    if v[i] != 0 {
        // Another thread was faster.
        release(p, t);
        return v[i] as P;
    }
    let mut all = vec![];
    unsafe { freeze(p, t as usize, &mut all) };
    for (o, _) in &all {
        unsafe { **o = i64::MIN };
    }
    if COUNT_OBJECTS.load(Relaxed) {
        LIVE_OBJECTS.fetch_sub(all.len() as u64, Relaxed);
    }
    v[i] = p as usize;
    p
}

/// The same value without any frozen object in it. `v` is owned by this thread.
pub unsafe fn own(v: i64, t: usize) -> i64 {
    let mut p = v as P;
    unsafe {
        if p.is_null() || *p < FROZEN {
            return v;
        }
        if *p == FROZEN {
            p = shallow(p, t);
        }
        each_ref(p, t, &mut |v, t| own(v, t));
    }
    p as i64
}
/// A new object with the same content. References in it are counted.
unsafe fn shallow(p: P, t: usize) -> P {
    unsafe {
        match desc(t as i64) {
            Desc::Str => mk_str(st(p)),
            Desc::Opt(e) if !boxed(*e) => shallow(p, *e),
            Desc::Opt(e) => {
                if is_heap(*e) {
                    retain(*p.add(1));
                }
                some(*p.add(1))
            }
            _ => clone(p, t as i64),
        }
    }
}

fn worker() {
    prepare_thread();
    loop {
        let job = {
            let mut q = JOBS.lock().unwrap();
            loop {
                q.retain(|j| j.next.load(Relaxed) < j.n);
                if let Some(j) = q.last() {
                    break j.clone();
                }
                q = WAKE.wait(q).unwrap();
            }
        };
        job.work();
    }
}

/// `args` holds pairs of value and type; the first is the list. `ret` is the
/// result type of `f`, or -1.
pub extern "C" fn parallel(f: Work, args: P, count: i64, elem: i64, ret: i64) -> P {
    unsafe {
        let list = *args as P;
        let n = *list.add(1) as usize;
        let mut out = vec![0i64; n];
        let cores = std::thread::available_parallelism().map_or(1, |c| c.get());
        if n < 2 || cores < 2 || INSIDE.get() {
            for (i, o) in out.iter_mut().enumerate() {
                f(args, read(list, i), o);
            }
        } else {
            let mut saved = vec![];
            for i in 0..count as usize {
                freeze(*args.add(2 * i) as P, *args.add(2 * i + 1) as usize, &mut saved);
            }
            while WORKERS.load(Relaxed) < cores - 1 {
                WORKERS.fetch_add(1, Relaxed);
                if std::thread::Builder::new().stack_size(STACK).spawn(worker).is_err() {
                    fail("R07", 0, "cannot start a thread");
                }
            }
            let job = Arc::new(Job {
                f,
                args: args as usize,
                list: list as usize,
                out: out.as_mut_ptr() as usize,
                n,
                step: (n / (cores * 8)).max(1),
                ret,
                next: AtomicUsize::new(0),
                done: Mutex::new(0),
                end: Condvar::new(),
            });
            JOBS.lock().unwrap().push(job.clone());
            WAKE.notify_all();
            job.work();
            let mut d = job.done.lock().unwrap();
            while *d < n {
                d = job.end.wait(d).unwrap();
            }
            for (p, rc) in saved {
                *p = rc;
            }
        }
        let _ = elem;
        if ret < 0 {
            return std::ptr::null_mut();
        }
        if matches!(desc(ret), Desc::Bool) {
            let b: Vec<u8> = out.iter().map(|x| *x as u8).collect();
            return mk_list_raw(b.as_ptr(), n, 1);
        }
        mk_list(&out)
    }
}
