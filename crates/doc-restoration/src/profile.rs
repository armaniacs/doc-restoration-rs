//! Feature-gated stage timing profiler (`--features profile`).
//!
//! When the `profile` feature is disabled this module is not compiled and
//! [`crate::profile_scope!`] expands to its expression with no runtime work.

use std::cell::RefCell;
use std::time::{Duration, Instant};

/// One completed timed scope.
#[derive(Clone, Debug)]
pub struct StageRecord {
    pub name: &'static str,
    pub elapsed: Duration,
}

/// Active timing scope; records its duration on drop.
pub struct Scope {
    name: &'static str,
    start: Instant,
}

impl Drop for Scope {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        TIMINGS.with(|timings| {
            timings.borrow_mut().push(StageRecord {
                name: self.name,
                elapsed,
            });
        });
    }
}

thread_local! {
    static TIMINGS: RefCell<Vec<StageRecord>> = const { RefCell::new(Vec::new()) };
}

/// Starts timing a named stage on the current thread.
#[inline]
pub fn scope(name: &'static str) -> Scope {
    Scope {
        name,
        start: Instant::now(),
    }
}

/// Drains and returns all stage records collected on the current thread since
/// the previous call.
pub fn take() -> Vec<StageRecord> {
    TIMINGS.with(|timings| std::mem::take(&mut *timings.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_records_named_durations_and_take_drains() {
        let _ = take();
        {
            let _outer = scope("outer");
            {
                let _inner = scope("inner");
            }
        }
        let records = take();
        let names: Vec<&str> = records.iter().map(|r| r.name).collect();
        assert_eq!(names, vec!["inner", "outer"]);
        assert!(take().is_empty(), "second take must be empty");
    }
}
