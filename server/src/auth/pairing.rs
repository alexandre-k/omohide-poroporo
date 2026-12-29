//! Signing in the album on an iPhone's home screen with a number.
//!
//! LINE's login always comes back to Safari, never to the saved album, which has its own cookies.
//! The iPhone copies Safari's login when the album is saved, so this is only needed where that
//! did not happen or the login has ended: Safari shows a number, and the saved album takes it.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use rand::Rng;

pub const VALID_FOR: Duration = Duration::from_secs(600);
/// Wrong numbers from anybody. With so few tries a guess hits one of a family's numbers about
/// once in ten thousand such windows.
const MAX_FAILURES: u32 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineProfile {
    pub user_id: String,
    pub display_name: String,
    pub picture_url: String,
}

#[derive(Default)]
struct Inner {
    /// By number.
    waiting: HashMap<String, (LineProfile, Instant)>,
    /// How many, and when the first of them happened.
    failures: Option<(u32, Instant)>,
}

/// In memory: there is a single server process, and after a restart a new number is one tap away.
#[derive(Default)]
pub struct Pairing(Mutex<Inner>);

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    WrongNumber,
    TooManyTries,
}

impl Pairing {
    /// A new number of six digits. The person's earlier one ends.
    pub fn number_for(&self, profile: LineProfile) -> String {
        let mut inner = self.0.lock().unwrap();
        inner
            .waiting
            .retain(|_, (p, since)| p.user_id != profile.user_id && since.elapsed() < VALID_FOR);
        loop {
            let number = format!("{:06}", rand::rng().random_range(0..1_000_000));
            if !inner.waiting.contains_key(&number) {
                inner
                    .waiting
                    .insert(number.clone(), (profile, Instant::now()));
                return number;
            }
        }
    }

    /// Each number works once.
    pub fn redeem(&self, number: &str) -> Result<LineProfile, Refused> {
        let mut inner = self.0.lock().unwrap();
        inner.failures = inner.failures.filter(|(_, at)| at.elapsed() < VALID_FOR);
        if inner.failures.is_some_and(|(n, _)| n >= MAX_FAILURES) {
            return Err(Refused::TooManyTries);
        }
        match inner.waiting.remove(number) {
            Some((profile, since)) if since.elapsed() < VALID_FOR => Ok(profile),
            _ => {
                let (count, since) = inner.failures.unwrap_or((0, Instant::now()));
                inner.failures = Some((count + 1, since));
                Err(Refused::WrongNumber)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(user_id: &str) -> LineProfile {
        LineProfile {
            user_id: user_id.into(),
            display_name: String::new(),
            picture_url: String::new(),
        }
    }

    #[test]
    fn a_number_works_once_and_only_the_newest() {
        let pairing = Pairing::default();
        let old = pairing.number_for(profile("U1"));
        let new = pairing.number_for(profile("U1"));
        let other = pairing.number_for(profile("U2"));
        assert_eq!(new.len(), 6);
        if old != new {
            assert_eq!(pairing.redeem(&old), Err(Refused::WrongNumber));
        }
        assert_eq!(pairing.redeem(&new), Ok(profile("U1")));
        assert_eq!(pairing.redeem(&new), Err(Refused::WrongNumber));
        assert_eq!(pairing.redeem(&other), Ok(profile("U2")));
    }

    #[test]
    fn guessing_ends_after_a_few_tries() {
        let pairing = Pairing::default();
        for _ in 0..MAX_FAILURES {
            assert_eq!(pairing.redeem("x"), Err(Refused::WrongNumber));
        }
        let number = pairing.number_for(profile("U1"));
        assert_eq!(pairing.redeem(&number), Err(Refused::TooManyTries));
    }
}
