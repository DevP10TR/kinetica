//! `t = bg work(x)`: runs a function in the background, on a thread of its own.
//!
//! Counts are not atomic, so two threads never share an object that is counted.
//! The task gets a copy of what it needs, its result is frozen, and each `wait`
//! gives a copy of that.

use crate::threads::{self, copy, freeze};
use crate::*;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar};

type Work = extern "C" fn(P, P);
pub struct Task {
    /// The result and the counts that its objects had before they were frozen.
    end: Mutex<Option<(i64, Vec<(usize, i64)>)>>,
    ready: Condvar,
    ret: i64,
}
impl Drop for Task {
    fn drop(&mut self) {
        if let Some((v, saved)) = self.end.get_mut().ok().and_then(|e| e.take())
            && !saved.is_empty()
        {
            saved.iter().for_each(|(p, n)| unsafe { *(*p as P) = *n });
            release(v as P, self.ret);
        }
    }
}

type Job = Box<dyn FnOnce() + Send>;
/// Threads that have nothing to do. Starting one is slow, and its memory stays with it.
static IDLE: Mutex<Vec<Sender<Job>>> = Mutex::new(vec![]);
fn on_thread(job: Job) {
    let mut job = job;
    while let Some(t) = { IDLE.lock().unwrap().pop() } {
        match t.send(job) {
            Ok(_) => return,
            Err(e) => job = e.0,
        }
    }
    let (tx, rx) = channel::<Job>();
    let start = move || {
        prepare_thread();
        job();
        loop {
            IDLE.lock().unwrap().push(tx.clone());
            match rx.recv() {
                Ok(j) => j(),
                Err(_) => return,
            }
        }
    };
    if std::thread::Builder::new().stack_size(STACK).spawn(start).is_err() {
        fail("R07", 0, "cannot start a thread");
    }
}

/// `f` calls the closure `c` and stores the result; `ret` is its type, or -1.
pub extern "C" fn task_start(f: Work, c: P, t: i64, ret: i64) -> P {
    let c = unsafe { copy(c, t as usize) } as usize;
    let task = Arc::new(Task { end: Mutex::new(None), ready: Condvar::new(), ret });
    let (mine, run) = (task.clone(), MY_RUN.get());
    on_thread(Box::new(move || {
        MY_RUN.set(run);
        let mut out = 0i64;
        f(c as P, &mut out);
        release(c as P, t);
        let mut saved = vec![];
        if ret >= 0 && is_heap(ret as usize) {
            unsafe { freeze(out as P, ret as usize, &mut saved) };
        }
        *mine.end.lock().unwrap() = Some((out, saved.into_iter().map(|(p, n)| (p as usize, n)).collect()));
        mine.ready.notify_all();
    }));
    make(task)
}
fn make(t: Arc<Task>) -> P {
    unsafe {
        let p = new_obj(2);
        *p.add(1) = Arc::into_raw(t) as i64;
        p
    }
}
unsafe fn of<'a>(p: P) -> &'a Task {
    unsafe { &*(*p.add(1) as *const Task) }
}
pub unsafe fn again(p: P) -> P {
    unsafe {
        let t = *p.add(1) as *const Task;
        Arc::increment_strong_count(t);
        make(Arc::from_raw(t))
    }
}
pub unsafe fn forget(p: P) {
    unsafe {
        drop(Arc::from_raw(*p.add(1) as *const Task));
        free_obj(p, 2);
    }
}

pub extern "C" fn task_done(p: P) -> i64 {
    unsafe { of(p).end.lock().unwrap().is_some() as i64 }
}
pub extern "C" fn task_join(p: P) {
    unsafe {
        let t = of(p);
        let mut e = t.end.lock().unwrap();
        while e.is_none() {
            e = t.ready.wait(e).unwrap();
        }
    }
}
pub extern "C" fn task_wait(p: P) -> i64 {
    task_join(p);
    unsafe {
        let t = of(p);
        let v = t.end.lock().unwrap().as_ref().unwrap().0;
        if is_heap(t.ret as usize) { threads::own(v, t.ret as usize) } else { v }
    }
}
/// `f()?` outside of a function that can give `none`.
pub extern "C" fn none_failed(pos: i64) {
    let why = lib!(error() -> P);
    let why = unsafe { st(why) }.to_string();
    fail("R13", pos, &if why.is_empty() { "there is no value".to_string() } else { format!("there is no value: {why}") })
}
