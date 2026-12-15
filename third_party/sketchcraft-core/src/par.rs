//! Work split over threads, everywhere the engine runs. On a computer it is `std::thread::scope` and
//! `std::thread::Builder`. In a browser tab (WebAssembly, the /try page) there are no threads, so each piece of work
//! runs in turn, right where it is handed out: the same results, one core.

#[cfg(not(target_arch = "wasm32"))]
pub use std::thread::scope;

/// This program's process id, for names of temporary files; in a browser there is one engine per tab, so 1.
pub fn process_id() -> u32 {
    #[cfg(target_arch = "wasm32")]
    return 1;
    #[cfg(not(target_arch = "wasm32"))]
    std::process::id()
}

/// Run `f` on a thread with a big stack (deep recursion), and wait for it.
#[cfg(not(target_arch = "wasm32"))]
pub fn with_big_stack<T: Send + 'static>(stack: usize, f: impl FnOnce() -> T + Send + 'static) -> std::io::Result<std::thread::Result<T>> {
    Ok(std::thread::Builder::new().stack_size(stack).spawn(f)?.join())
}

/// Run `job` in the background (on a computer), or now (in a browser).
#[cfg(not(target_arch = "wasm32"))]
pub fn background(job: impl FnOnce() + Send + 'static) -> Option<std::thread::JoinHandle<()>> {
    Some(std::thread::spawn(job))
}

/// Let go of `value` (a big model, say) on another thread, so the caller doesn't wait for it. At most one such thread runs at
/// a time: a new one waits for the last to finish first, so a burst of calls can't pile up threads, or models waiting to be
/// freed. A thread that can't start lets go of `value` right here.
#[cfg(not(target_arch = "wasm32"))]
pub fn drop_later<T: Send + 'static>(value: T) {
    use std::sync::Mutex;
    static LAST: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = last.take() {
        let _ = h.join();
    }
    *last = std::thread::Builder::new().spawn(move || drop(value)).ok();
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::marker::PhantomData;

    /// Like `std::thread::Scope`: `spawn` runs the work at once.
    pub struct Scope<'scope, 'env: 'scope> {
        _p: PhantomData<(&'scope mut &'scope (), &'env mut &'env ())>,
    }

    /// Like `std::thread::ScopedJoinHandle`: the work is already done.
    pub struct Handle<T>(T);

    impl<T> Handle<T> {
        pub fn join(self) -> std::thread::Result<T> {
            Ok(self.0)
        }
    }

    impl<'scope, 'env> Scope<'scope, 'env> {
        pub fn spawn<F, T>(&'scope self, f: F) -> Handle<T>
        where
            F: FnOnce() -> T + Send + 'scope,
            T: Send + 'scope,
        {
            Handle(f())
        }
    }

    pub fn scope<'env, F, T>(f: F) -> T
    where
        F: for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> T,
    {
        let s = Scope { _p: PhantomData };
        f(&s)
    }

    pub fn with_big_stack<T: Send + 'static>(_stack: usize, f: impl FnOnce() -> T + Send + 'static) -> std::io::Result<std::thread::Result<T>> {
        Ok(Ok(f()))
    }

    pub fn background(job: impl FnOnce() + Send + 'static) -> Option<std::thread::JoinHandle<()>> {
        job();
        None
    }

    pub fn drop_later<T: Send + 'static>(value: T) {
        drop(value);
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::{background, drop_later, scope, with_big_stack};

// ---- data-parallel helpers (#31) ----------------------------------------------------------------------------------
//
// Every heavy loop of the engine that can use more than one core goes through `map_chunks` / `map` / `join`. The rules
// that keep a model, its ids, its undo and its saved file the same whatever the thread count:
//
//  * the work is cut into chunks whose size the *caller* picks (never the thread count), so what each chunk computes
//    is the same on 1 thread or 16;
//  * the results come back in chunk order, and the caller merges them in that order, on its own thread, the way the
//    single-threaded loop would have: nothing a worker does touches the model or hands out an id;
//  * a worker that unwinds because the command's time limit passed (see `deadline`) makes the caller unwind the same
//    way; any other panic is re-raised on the caller.
//
// On a computer the threads are `std::thread::scope` ones, the calling thread works too, and chunks are taken from one
// counter (so a slow chunk does not hold up the rest). In a browser (WebAssembly) there are none: the chunks run in order.

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, OnceLock};

    thread_local! {
        /// Set by `with_threads` (tests, a benchmark), and to 1 inside a worker (no threads inside threads).
        static OVERRIDE: Cell<Option<usize>> = const { Cell::new(None) };
        /// How many threads `join` may use at once (a recursive split can go on below the first level, unlike a chunked loop).
        static JOIN_LIMIT: Cell<Option<usize>> = const { Cell::new(None) };
    }

    /// Threads started by `join` and still running, in this process: with the limit, never more threads than cores.
    static EXTRA: AtomicUsize = AtomicUsize::new(0);

    /// A stack for the threads: the recursive work (the boolean's tree) runs deep.
    const WORKER_STACK: usize = 256 << 20;

    static CONFIGURED: OnceLock<usize> = OnceLock::new();

    fn configured() -> usize {
        *CONFIGURED.get_or_init(|| {
            let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
            match std::env::var("SKETCHCRAFT_THREADS").ok().and_then(|s| s.trim().parse::<usize>().ok()) {
                Some(n) if n >= 1 => n.min(64),
                // 0 or unset: every core (capped: past 16 the merge, not the work, is what is left)
                _ => cores.min(16),
            }
        })
    }

    pub fn threads() -> usize {
        OVERRIDE.with(Cell::get).unwrap_or_else(configured).max(1)
    }

    pub fn with_threads<T>(n: usize, f: impl FnOnce() -> T) -> T {
        struct Back(Option<usize>);
        impl Drop for Back {
            fn drop(&mut self) {
                OVERRIDE.with(|c| c.set(self.0));
            }
        }
        struct Back2(Option<usize>);
        impl Drop for Back2 {
            fn drop(&mut self) {
                JOIN_LIMIT.with(|c| c.set(self.0));
            }
        }
        let _b = Back(OVERRIDE.with(|c| c.replace(Some(n.max(1)))));
        let _b2 = Back2(JOIN_LIMIT.with(|c| c.replace(Some(n.max(1)))));
        f()
    }

    pub fn map_chunks<T: Sync, R: Send>(items: &[T], chunk: usize, f: &(impl Fn(usize, &[T]) -> R + Sync)) -> Vec<R> {
        let chunk = chunk.max(1);
        let n = items.len().div_ceil(chunk);
        let workers = threads().min(n);
        if workers <= 1 {
            return (0..n).map(|c| f(c * chunk, &items[c * chunk..((c + 1) * chunk).min(items.len())])).collect();
        }
        let slots: Vec<Mutex<Option<R>>> = (0..n).map(|_| Mutex::new(None)).collect();
        let next = AtomicUsize::new(0);
        let limit = crate::deadline::current();
        let run = || loop {
            let c = next.fetch_add(1, Ordering::Relaxed);
            if c >= n {
                break;
            }
            let r = f(c * chunk, &items[c * chunk..((c + 1) * chunk).min(items.len())]);
            *slots[c].lock().unwrap() = Some(r);
        };
        let panics: Vec<Box<dyn std::any::Any + Send>> = std::thread::scope(|s| {
            let hs: Vec<_> = (1..workers)
                .map(|_| {
                    std::thread::Builder::new()
                        .stack_size(WORKER_STACK)
                        .spawn_scoped(s, || {
                            OVERRIDE.with(|c| c.set(Some(1)));
                            JOIN_LIMIT.with(|c| c.set(Some(1)));
                            // None: the time limit passed (reported below, after the join)
                            crate::deadline::in_worker(limit, run);
                        })
                        .expect("couldn't start a worker thread")
                })
                .collect();
            // the calling thread works too (inside the closure so nested calls stay sequential), and its own unwind is caught so the
            // workers are always joined
            let mine = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                with_threads(1, run);
            }));
            let mut ps = Vec::new();
            if let Err(p) = mine {
                ps.push(p);
            }
            for h in hs {
                if let Err(p) = h.join() {
                    ps.push(p);
                }
            }
            ps
        });
        if let Some(p) = panics.into_iter().next() {
            std::panic::resume_unwind(p);
        }
        let out: Vec<Option<R>> = slots.into_iter().map(|m| m.into_inner().unwrap()).collect();
        if out.iter().any(|o| o.is_none()) {
            // a worker stopped at the time limit
            crate::deadline::poll_now();
            panic!("a worker stopped without finishing its chunk");
        }
        out.into_iter().map(|o| o.unwrap()).collect()
    }

    /// Run `a` here and `b` on another thread when there is a core to spare (at most `threads()` threads in all, however
    /// deep the splitting goes); else one after the other. Same results either way.
    pub fn join<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B + Send) -> (A, B) {
        let cap = JOIN_LIMIT.with(Cell::get).unwrap_or_else(threads).saturating_sub(1);
        if cap == 0 || EXTRA.fetch_add(1, Ordering::AcqRel) >= cap {
            if cap != 0 {
                EXTRA.fetch_sub(1, Ordering::AcqRel);
            }
            return (a(), b());
        }
        struct Release;
        impl Drop for Release {
            fn drop(&mut self) {
                EXTRA.fetch_sub(1, Ordering::AcqRel);
            }
        }
        let _release = Release;
        let limit = crate::deadline::current();
        let (over, join_cap) = (OVERRIDE.with(Cell::get), cap + 1);
        let _ = over;
        std::thread::scope(|s| {
            let started = std::thread::Builder::new().stack_size(WORKER_STACK).spawn_scoped(s, move || {
                OVERRIDE.with(|c| c.set(Some(1)));
                JOIN_LIMIT.with(|c| c.set(Some(join_cap)));
                crate::deadline::in_worker(limit, b)
            });
            let hb = match started {
                Ok(h) => h,
                Err(_) => panic!("couldn't start a worker thread"),
            };
            let ra = std::panic::catch_unwind(std::panic::AssertUnwindSafe(a));
            let rb = hb.join();
            match (ra, rb) {
                (Ok(x), Ok(Some(y))) => (x, y),
                (Err(p), _) | (_, Err(p)) => std::panic::resume_unwind(p),
                (_, Ok(None)) => {
                    crate::deadline::poll_now();
                    panic!("a worker stopped without finishing");
                }
            }
        })
    }
}

#[cfg(target_arch = "wasm32")]
mod native {
    pub fn threads() -> usize {
        1
    }
    pub fn with_threads<T>(_n: usize, f: impl FnOnce() -> T) -> T {
        f()
    }
    pub fn map_chunks<T: Sync, R: Send>(items: &[T], chunk: usize, f: &(impl Fn(usize, &[T]) -> R + Sync)) -> Vec<R> {
        let chunk = chunk.max(1);
        items.chunks(chunk).enumerate().map(|(c, s)| f(c * chunk, s)).collect()
    }
    pub fn join<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B + Send) -> (A, B) {
        (a(), b())
    }
}

/// How many threads heavy loops may use: `SKETCHCRAFT_THREADS` (1 = none, one thread does everything), else every core
/// (at most 16). Always 1 in a browser, and 1 inside a worker.
pub fn threads() -> usize {
    native::threads()
}

/// Run `f` with the thread count set to `n` on this thread (for a test or a benchmark that compares thread counts).
pub fn with_threads<T>(n: usize, f: impl FnOnce() -> T) -> T {
    native::with_threads(n, f)
}

/// Cut `items` into chunks of `chunk` (the last may be shorter), run `f(start index, chunk)` on each, possibly at the
/// same time, and return the results in chunk order. `f` must not touch shared state: it only reads and returns.
pub fn map_chunks<T: Sync, R: Send>(items: &[T], chunk: usize, f: impl Fn(usize, &[T]) -> R + Sync) -> Vec<R> {
    native::map_chunks(items, chunk, &f)
}

/// `map_chunks` for items that move: `items` is cut into chunks of `chunk` (in order), each handed over whole to `f`.
pub fn map_owned<T: Send, R: Send>(mut items: Vec<T>, chunk: usize, f: impl Fn(Vec<T>) -> R + Sync) -> Vec<R> {
    let chunk = chunk.max(1);
    let mut cells: Vec<std::sync::Mutex<Option<Vec<T>>>> = Vec::with_capacity(items.len().div_ceil(chunk));
    for start in (0..items.len()).step_by(chunk).rev() {
        cells.push(std::sync::Mutex::new(Some(items.split_off(start))));
    }
    cells.reverse();
    let ids: Vec<usize> = (0..cells.len()).collect();
    map(&ids, 1, |&i| f(cells[i].lock().unwrap().take().unwrap()))
}

/// `f` on every item, results in item order. Items are handed out in chunks of `chunk`.
pub fn map<T: Sync, R: Send>(items: &[T], chunk: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    map_chunks(items, chunk, |_, s| s.iter().map(&f).collect::<Vec<R>>()).into_iter().flatten().collect()
}

/// Run both at the same time (one after the other when there is one thread).
pub fn join<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B + Send) -> (A, B) {
    native::join(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_keeps_order_at_any_thread_count() {
        let v: Vec<u64> = (0..10_000).collect();
        let one = with_threads(1, || map(&v, 37, |x| x * x + 1));
        for n in [2, 4, 8] {
            assert_eq!(one, with_threads(n, || map(&v, 37, |x| x * x + 1)));
        }
    }

    #[test]
    fn chunks_are_the_same_whatever_the_threads() {
        let v: Vec<u32> = (0..1000).collect();
        let a = with_threads(1, || map_chunks(&v, 100, |s, c| (s, c.len())));
        let b = with_threads(6, || map_chunks(&v, 100, |s, c| (s, c.len())));
        assert_eq!(a, b);
        assert_eq!(a.len(), 10);
    }

    #[test]
    fn join_runs_both() {
        assert_eq!(with_threads(4, || join(|| 1 + 1, || "x".repeat(3))), (2, "xxx".to_string()));
    }

    #[test]
    #[should_panic(expected = "boom")]
    fn a_worker_panic_reaches_the_caller() {
        let v: Vec<u32> = (0..100).collect();
        with_threads(4, || map(&v, 5, |x| if *x == 77 { panic!("boom") } else { *x }));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod drop_later_tests {
    use std::sync::{atomic::{AtomicUsize, Ordering}, Arc};

    struct Counted(Arc<AtomicUsize>);
    impl Drop for Counted {
        fn drop(&mut self) {
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// A burst of let-go calls (a delta each) leaves nothing behind, and never has more than one dropper running: each call
    /// waits for the one before it, so by the last call all but the newest are done.
    #[test]
    fn a_burst_of_drops_is_all_dropped_one_at_a_time() {
        let done = Arc::new(AtomicUsize::new(0));
        for _ in 0..40 {
            super::drop_later(Counted(done.clone()));
        }
        assert!(done.load(Ordering::SeqCst) >= 39, "each call waited for the one before it");
        super::drop_later(Counted(done.clone()));
        super::drop_later(());
        assert_eq!(done.load(Ordering::SeqCst), 41);
    }
}
