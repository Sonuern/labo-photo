use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Instant en millisecondes depuis l'epoch Unix (sérialisable, testable).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnixMillis(pub i64);

impl UnixMillis {
    pub fn now() -> Self {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        UnixMillis(ms)
    }
    pub fn secs(s: u64) -> i64 {
        s as i64 * 1000
    }
    pub fn plus_secs(self, s: u64) -> Self {
        UnixMillis(self.0 + Self::secs(s))
    }
    /// Secondes écoulées entre `self` et `later` (0 si négatif).
    pub fn secs_until(self, later: UnixMillis) -> f32 {
        ((later.0 - self.0).max(0)) as f32 / 1000.0
    }
}
