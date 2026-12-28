//! Room for code that calls itself for each level of a syntax tree. The threads that answer requests have too
//! little of it for generated files, above all in a debug build.

use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::LazyLock;

/// Only what is used of it takes up memory.
const STACK_BYTES: usize = 256 * 1024 * 1024;

/// `None` if the system refuses such threads
static THREADS: LazyLock<Option<ThreadPool>> = LazyLock::new(|| {
    let threads = ThreadPoolBuilder::new().stack_size(STACK_BYTES).thread_name(|i| format!("parse-{i}"));
    threads.build().ok()
});

/// Runs `work`, and what it does in parallel, on threads with a large stack.
pub(crate) fn on_deep_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    match &*THREADS {
        Some(threads) => threads.install(work),
        None => work(),
    }
}
