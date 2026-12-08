use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::AppError;

#[derive(Clone)]
pub struct AuthRateLimiter {
    inner: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
    max_attempts: usize,
    window: Duration,
}

impl AuthRateLimiter {
    pub fn new(max_attempts: usize, window: Duration) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            max_attempts,
            window,
        }
    }

    pub fn check_and_record(&self, key: &str) -> Result<(), AppError> {
        let now = Instant::now();
        let mut map = self
            .inner
            .lock()
            .map_err(|_| AppError::Internal("rate limiter mutex poisoned".to_string()))?;

        if map.len() > 1024 {
            map.retain(|_, timestamps| {
                timestamps.retain(|ts| now.saturating_duration_since(*ts) < self.window);
                !timestamps.is_empty()
            });
        }

        let entries = map.entry(key.to_string()).or_default();
        entries.retain(|ts| now.saturating_duration_since(*ts) < self.window);

        if entries.len() >= self.max_attempts {
            return Err(AppError::TooManyRequests(
                "Muitas tentativas de autenticação. Aguarde alguns minutos e tente novamente."
                    .to_string(),
            ));
        }

        entries.push(now);
        Ok(())
    }
}

impl Default for AuthRateLimiter {
    fn default() -> Self {
        Self::new(10, Duration::from_secs(15 * 60))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_blocks_after_max_attempts_and_isolates_keys() {
        let limiter = AuthRateLimiter::new(3, Duration::from_secs(60));
        assert!(limiter.check_and_record("ip1:a@b.com").is_ok());
        assert!(limiter.check_and_record("ip1:a@b.com").is_ok());
        assert!(limiter.check_and_record("ip1:a@b.com").is_ok());
        assert!(matches!(
            limiter.check_and_record("ip1:a@b.com"),
            Err(AppError::TooManyRequests(_))
        ));

        // Different key stays unaffected
        assert!(limiter.check_and_record("ip2:other@b.com").is_ok());
    }
}
