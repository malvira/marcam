//! Planning on every core, the moves the same as on one (Mar: "more cores").
//!
//! Nearly all of a finishing operation's time is spent asking a drop-cutter where the tool
//! rests (see `perf-assessment`), one question after another, each next question often chosen
//! by the answers before. The questions are mostly known ahead, though: the points of a pass,
//! the rows of a surface sampled, a region's levels. So an operation that can say what it will
//! likely ask:
//!
//! 1. asks it ahead, on every core ([`ahead`]): pieces of the work (passes, regions, rows)
//!    are planned on the side, each from where the one before it is expected to end, and every
//!    drop-cutter answer they get is kept with the planning budget it cost;
//! 2. then plans as it always did, on one thread, with those answers at hand: a question asked
//!    ahead is answered from them (its budget cost counted as if it were asked), any other is
//!    asked then.
//!
//! The answers are the drop-cutter's own (each query depends only on the index and its
//! arguments), and the budget is counted as on one thread, so the moves, the warnings and a
//! "too fine" refusal are the same whatever the number of threads; a guess ahead that was
//! wrong only costs the time of asking again. In the browser (one thread for now) nothing is
//! asked ahead.
//!
//! A query takes part by going through [`query`] with a key naming its index ([`new_id`]) and
//! its arguments.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

/// A query: the index's id and its arguments' bits.
pub type Key = [u64; 5];

/// Answers got asking a piece ahead: each query with its answer and its cost.
type Got = Vec<(Key, f64, u64)>;

/// A new index's id (no two the same in a process).
pub fn new_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The arguments of a query as a key.
#[inline]
pub fn key(id: u64, a: f64, b: f64, c: f64, d: f64) -> Key {
    [id, a.to_bits(), b.to_bits(), c.to_bits(), d.to_bits()]
}

/// A quick hash of a key (the keys are no one's input: no need to resist collisions).
#[derive(Default)]
pub struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    #[inline]
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    #[inline]
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
}

/// Answers asked ahead: each with the budget it cost.
pub type Answers = HashMap<Key, (f64, u64), BuildHasherDefault<KeyHasher>>;

const OFF: u8 = 0;
const AHEAD: u8 = 1;
const USING: u8 = 2;

thread_local! {
    static MODE: Cell<u8> = const { Cell::new(OFF) };
    /// (asking ahead) the answers got
    static GOT: RefCell<Vec<(Key, f64, u64)>> = const { RefCell::new(Vec::new()) };
    /// (asking ahead) the budget all the threads asking ahead share
    static SHARED: RefCell<Option<std::sync::Arc<Shared>>> = const { RefCell::new(None) };
    /// (using) the answers asked ahead
    static ANSWERS: RefCell<Option<std::rc::Rc<Answers>>> = const { RefCell::new(None) };
    /// (using) questions answered from them, and asked then
    static COUNTS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

/// The budget the pieces asked ahead share: no more than the operation has left in all (past
/// it the operation is refused anyway: the asking ahead stops).
struct Shared {
    used: AtomicU64,
    limit: u64,
}

/// Ask the query `f` (the drop-cutter's own answer to `key`), through the answers asked ahead.
#[inline]
pub fn query(key: impl FnOnce() -> Key, f: impl FnOnce() -> f64) -> f64 {
    let mode = MODE.with(|m| m.get());
    if mode == OFF || crate::budget::over() {
        return f();
    }
    let k = key();
    if mode == USING {
        let hit = ANSWERS.with(|a| a.borrow().as_ref().and_then(|a| a.get(&k).copied()));
        return match hit {
            Some((v, cost)) => {
                crate::budget::spend(cost);
                COUNTS.with(|c| c.set((c.get().0 + 1, c.get().1)));
                v
            }
            None => {
                COUNTS.with(|c| c.set((c.get().0, c.get().1 + 1)));
                f()
            }
        };
    }
    let before = crate::budget::used();
    let v = f();
    let cost = crate::budget::used() - before;
    GOT.with(|g| g.borrow_mut().push((k, v, cost)));
    let past = SHARED.with(|s| {
        s.borrow().as_ref().is_some_and(|s| {
            s.used
                .fetch_add(cost, Ordering::Relaxed)
                .saturating_add(cost)
                > s.limit
        })
    });
    if past {
        crate::budget::halt();
    }
    v
}

/// The threads planning may use (1 in the browser).
pub fn threads() -> usize {
    #[cfg(not(target_arch = "wasm32"))]
    {
        rayon::current_num_threads()
    }
    #[cfg(target_arch = "wasm32")]
    {
        1
    }
}

/// Whether asking ahead is worth starting: more than one thread, and not already within work
/// asked ahead or using answers (no nesting).
pub fn can() -> bool {
    threads() > 1 && MODE.with(|m| m.get()) == OFF
}

/// Plan `pieces` ahead, each with `each` on any thread (its moves thrown away: only the
/// answers it got are kept), and return what each returned (None: not asked, past the budget)
/// and the answers. Nothing is asked unless [`can`].
pub fn ahead<T: Sync, R: Send>(
    pieces: &[T],
    each: impl Fn(&T) -> R + Sync,
) -> (Vec<Option<R>>, Answers) {
    let mut answers = Answers::default();
    if !can() || pieces.is_empty() {
        return (Vec::new(), answers);
    }
    let shared = std::sync::Arc::new(Shared {
        used: AtomicU64::new(0),
        limit: crate::budget::left(),
    });
    let one = |t: &T| {
        // (past the budget shared: the pieces left are not asked)
        if shared.used.load(Ordering::Relaxed) > shared.limit {
            return (None, Vec::new());
        }
        let aside = crate::budget::set_aside();
        let mode = MODE.with(|m| m.replace(AHEAD));
        let had = GOT.with(|g| std::mem::take(&mut *g.borrow_mut()));
        let was = SHARED.with(|s| s.replace(Some(shared.clone())));
        let r = each(t);
        let got = GOT.with(|g| std::mem::replace(&mut *g.borrow_mut(), had));
        SHARED.with(|s| *s.borrow_mut() = was);
        MODE.with(|m| m.set(mode));
        crate::budget::put_back(aside);
        (Some(r), got)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let all: Vec<(Option<R>, Got)> = {
        use rayon::prelude::*;
        pieces.par_iter().map(one).collect()
    };
    #[cfg(target_arch = "wasm32")]
    let all: Vec<(Option<R>, Got)> = pieces.iter().map(one).collect();
    let n: usize = all.iter().map(|p| p.1.len()).sum();
    answers.reserve(n);
    let mut out = Vec::with_capacity(all.len());
    for (r, got) in all {
        for (k, v, c) in got {
            answers.insert(k, (v, c));
        }
        out.push(r);
    }
    (out, answers)
}

/// Run `f` (on this thread) with `answers` at hand.
pub fn using<R>(answers: Answers, f: impl FnOnce() -> R) -> R {
    if answers.is_empty() || MODE.with(|m| m.get()) != OFF {
        return f();
    }
    let was = ANSWERS.with(|a| a.replace(Some(std::rc::Rc::new(answers))));
    MODE.with(|m| m.set(USING));
    // (put back however `f` ends)
    struct Back(Option<std::rc::Rc<Answers>>);
    impl Drop for Back {
        fn drop(&mut self) {
            MODE.with(|m| m.set(OFF));
            ANSWERS.with(|a| *a.borrow_mut() = self.0.take());
        }
    }
    let _back = Back(was);
    f()
}

/// Questions answered from answers asked ahead, and asked then, on this thread so far (and
/// set back to none): how well the guesses ahead did.
pub fn counts() -> (u64, u64) {
    COUNTS.with(|c| c.replace((0, 0)))
}

/// Run `f` on `n` threads (natively; tests and measurements).
#[cfg(not(target_arch = "wasm32"))]
pub fn on_threads<R: Send>(n: usize, f: impl FnOnce() -> R + Send) -> R {
    rayon::ThreadPoolBuilder::new()
        .num_threads(n.max(1))
        .build()
        .expect("a thread pool")
        .install(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(x: f64) -> f64 {
        query(
            || key(7, x, 0.0, 0.0, 0.0),
            || {
                crate::budget::spend(10);
                x * x
            },
        )
    }

    #[test]
    fn answers_asked_ahead_are_used_and_counted_as_asked() {
        on_threads(3, || {
            let xs: Vec<f64> = (0..100).map(|i| i as f64).collect();
            let (r, answers) = ahead(&xs, |&x| sq(x));
            assert_eq!(r.len(), 100);
            assert_eq!(answers.len(), 100);
            let _g = crate::budget::Guard::start(1_000_000);
            let got: Vec<f64> = using(answers, || {
                xs.iter().chain(&[1000.0]).map(|&x| sq(x)).collect()
            });
            assert_eq!(got[5], 25.0);
            assert_eq!(got[100], 1e6);
            assert_eq!(counts(), (100, 1));
            assert_eq!(crate::budget::used(), 1010);
        });
    }

    #[test]
    fn past_the_budget_asking_ahead_stops() {
        on_threads(3, || {
            let _g = crate::budget::Guard::start(200);
            let xs: Vec<f64> = (0..1000).map(|i| i as f64).collect();
            let (_, answers) = ahead(&xs, |&x| sq(x));
            assert!(answers.len() < 1000, "{}", answers.len());
            // (this thread's own count untouched)
            assert_eq!(crate::budget::used(), 0);
        });
    }
}
