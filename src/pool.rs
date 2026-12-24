//! Work shared among threads, its results taken in order.
use std::{collections::HashMap, sync::{Condvar, Mutex}};

pub fn workers() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).min(16)
}

struct State<T> {
    next: usize,             // the job to be given out
    taken: usize,            // the result to be taken
    ready: HashMap<usize, T>,
    stopped: bool,
}

/// make(i) for 0..count in several threads, take(i, result) here, in order. No more than `ahead` results wait at a time. take()'s Err ends it all.
pub fn ordered<T: Send, E>(count: usize, ahead: usize, make: impl Fn(usize) -> T + Sync, mut take: impl FnMut(usize, T) -> Result<(), E>) -> Result<(), E> {
    let state = Mutex::new(State { next: 0, taken: 0, ready: HashMap::new(), stopped: false });
    let change = Condvar::new();
    struct Ended<'a, T>(&'a Mutex<State<T>>, &'a Condvar); // (a thread that panics must not leave the others waiting)
    impl<T> Drop for Ended<'_, T> {
        fn drop(&mut self) {
            if std::thread::panicking() {
                self.0.lock().unwrap_or_else(|e| e.into_inner()).stopped = true;
                self.1.notify_all();
            }
        }
    }
    std::thread::scope(|scope| {
        for _ in 0..workers().min(count) {
            scope.spawn(|| {
                let _ended = Ended(&state, &change);
                loop {
                    let mut s = state.lock().unwrap();
                    while !s.stopped && s.next < count && s.next >= s.taken + ahead {
                        s = change.wait(s).unwrap();
                    }
                    if s.stopped || s.next >= count {
                        return;
                    }
                    let i = s.next;
                    s.next += 1;
                    drop(s);
                    let r = make(i);
                    state.lock().unwrap().ready.insert(i, r);
                    change.notify_all();
                }
            });
        }
        for i in 0..count {
            let mut s = state.lock().unwrap();
            let r = loop {
                if let Some(r) = s.ready.remove(&i) {
                    break r;
                }
                if s.stopped {
                    panic!("a worker failed");
                }
                s = change.wait(s).unwrap();
            };
            s.taken = i + 1;
            drop(s);
            change.notify_all();
            if let Err(e) = take(i, r) {
                state.lock().unwrap().stopped = true;
                change.notify_all();
                return Err(e);
            }
        }
        Ok(())
    })
}

/// the same with every result kept
pub fn map<T: Send>(count: usize, make: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out = Vec::with_capacity(count);
    let _ = ordered::<T, ()>(count, usize::MAX / 2, make, |_, r| {
        out.push(r);
        Ok(())
    });
    out
}
