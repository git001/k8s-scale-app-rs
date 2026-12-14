use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Duration;

use tokio::time::Instant;

const FIRST_DELAY: Duration = Duration::from_millis(100);
const LONGEST_DELAY: Duration = Duration::from_secs(2);

/// Growing delays with jitter, so that replicas do not retry in lockstep.
pub struct Backoff {
    end: Instant,
    delay: Duration,
}

impl Backoff {
    pub fn new(limit: Duration) -> Self {
        Backoff {
            end: Instant::now() + limit,
            delay: FIRST_DELAY,
        }
    }

    /// False: the time is up. The last delay ends at the limit.
    pub async fn wait(&mut self) -> bool {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        let jitter = 0.5 + (random() % 1000) as f64 / 2000.0;
        tokio::time::sleep(self.delay.mul_f64(jitter).min(left)).await;
        self.delay = (self.delay * 2).min(LONGEST_DELAY);
        true
    }
}

/// The standard library seeds its hash keys randomly, which is enough for
/// jitter and for telling holders apart.
pub fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}
