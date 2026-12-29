//! The invite code is what stands between a stranger with a LINE account and the family's
//! names, so each account gets a limited number of wrong guesses.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

const MAX_FAILURES: u32 = 10;
const WINDOW: Duration = Duration::from_secs(3600);

/// Failures per LINE user id, and when the first of them happened. Kept in memory: there is a
/// single server process, and a restart only forgives a few guesses.
#[derive(Default)]
pub struct JoinLimiter(Mutex<HashMap<String, (u32, Instant)>>);

impl JoinLimiter {
    pub fn is_blocked(&self, line_user_id: &str) -> bool {
        self.0
            .lock()
            .unwrap()
            .get(line_user_id)
            .is_some_and(|(count, since)| *count >= MAX_FAILURES && since.elapsed() < WINDOW)
    }

    pub fn record_failure(&self, line_user_id: &str) {
        let mut failures = self.0.lock().unwrap();
        failures.retain(|_, (_, since)| since.elapsed() < WINDOW);
        failures
            .entry(line_user_id.to_string())
            .or_insert((0, Instant::now()))
            .0 += 1;
    }
}
