//! The threads a physics step runs on (rapier's `parallel` feature): a small pool of a
//! world's own, so that a step of a big fight, with many corpses falling at once, shares its
//! contacts and constraints between a few processor cores.
//!
//! Results do not depend on the number of threads: rapier collects what each worker found and
//! puts it in the order one thread gives [observed: test
//! `a_heap_of_corpses_falls_the_same_on_any_number_of_threads`; also docs/design/frame-rate-audit.md,
//! "The ragdoll solver in the 50-a-side battle", lead 1].
//!
//! Two worlds never share a pool while both live: rapier's workers wait for each other inside
//! a step, so two steps in one pool, each holding threads the other waits for, stopped for
//! ever [observed: this crate's own tests, stepping 16 worlds at once in one pool]. A dropped
//! world's pool is kept for the next one.

use std::sync::{Arc, Mutex, OnceLock};

/// The most threads a step takes [design: the renderer, sound and the game's own tasks need
/// the rest].
const MOST: usize = 4;

/// Pools of [`usual`] threads whose worlds are gone.
static FREE: Mutex<Vec<Arc<rayon::ThreadPool>>> = Mutex::new(Vec::new());

/// One world's threads; given back when the world is dropped.
pub(crate) struct Workers(Option<Arc<rayon::ThreadPool>>);

impl Workers {
    /// Those of a new world. Without any (the system gave no threads) the step runs in
    /// rayon's own pool.
    pub(crate) fn new() -> Workers {
        let free = FREE.lock().unwrap_or_else(|e| e.into_inner()).pop();
        if free.is_some() { Workers(free) } else { Workers::of(usual()) }
    }

    /// `n` threads.
    pub(crate) fn of(n: usize) -> Workers {
        let made = rayon::ThreadPoolBuilder::new().num_threads(n).thread_name(|i| format!("physics {i}")).build();
        Workers(made.map(Arc::new).inspect_err(|e| tracing::warn!("physics: no worker threads of its own: {e}")).ok())
    }

    pub(crate) fn pool(&self) -> Option<Arc<rayon::ThreadPool>> {
        self.0.clone()
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        if let Some(p) = self.0.take().filter(|p| p.current_num_threads() == usual()) {
            FREE.lock().unwrap_or_else(|e| e.into_inner()).push(p);
        }
    }
}

/// How many threads a world gets; `NVF_PHYS_THREADS=<n>` sets it for a measurement.
fn usual() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| {
        let asked = std::env::var("NVF_PHYS_THREADS").ok().and_then(|v| v.trim().parse().ok()).filter(|n| (1..=64).contains(n));
        asked.unwrap_or_else(|| threads(std::thread::available_parallelism().map_or(1, |n| n.get())))
    })
}

/// How many of a machine's `logical` processors a step takes: half of them, at most [`MOST`].
fn threads(logical: usize) -> usize {
    (logical / 2).clamp(1, MOST)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_leaves_the_rest_of_the_processor_to_the_game() {
        assert_eq!([1, 2, 4, 6, 8, 16, 32].map(threads), [1, 1, 2, 3, 4, 4, 4]);
    }

    #[test]
    fn two_living_worlds_have_threads_of_their_own() {
        let (a, b) = (Workers::new(), Workers::new());
        assert!(!Arc::ptr_eq(&a.pool().unwrap(), &b.pool().unwrap()));
    }
}
