//! Results of recent searches, so checking the same item again costs no request.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a result is shown again (EE2).
const LIFETIME: Duration = Duration::from_secs(5 * 60);

/// Results by request, in memory only.
pub struct Recent<T> {
    results: RefCell<HashMap<String, (Instant, T)>>,
}

impl<T: Clone> Recent<T> {
    pub fn new() -> Self {
        Self {
            results: RefCell::default(),
        }
    }

    pub fn get(&self, request: &str, now: Instant) -> Option<T> {
        let results = self.results.borrow();
        let (at, result) = results.get(request)?;
        fresh(*at, now).then(|| result.clone())
    }

    /// Replaces a kept result, which stays as old as it was.
    pub fn update(&self, request: &str, result: T) {
        if let Some((_, kept)) = self.results.borrow_mut().get_mut(request) {
            *kept = result;
        }
    }

    /// Keeps a result, and drops the old ones.
    pub fn keep(&self, request: String, result: T, now: Instant) {
        let mut results = self.results.borrow_mut();
        results.retain(|_, (at, _)| fresh(*at, now));
        results.insert(request, (now, result));
    }
}

fn fresh(at: Instant, now: Instant) -> bool {
    now.duration_since(at) < LIFETIME
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_last_five_minutes() {
        let recent = Recent::new();
        let start = Instant::now();
        recent.keep("a".into(), 1, start);
        assert_eq!(recent.get("a", start + Duration::from_secs(299)), Some(1));
        assert_eq!(recent.get("b", start), None);
        recent.update("a", 3);
        assert_eq!(recent.get("a", start), Some(3));
        let later = start + LIFETIME;
        assert_eq!(recent.get("a", later), None);
        recent.keep("b".into(), 2, later);
        assert_eq!(recent.results.borrow().len(), 1, "old results are dropped");
    }
}
