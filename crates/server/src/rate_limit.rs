use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::AppError;

const MAX_TRACKED_KEYS: usize = 4096;

#[derive(Clone)]
pub struct AuthRateLimiter {
    inner: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
    max_attempts: usize,
    window: Duration,
    max_keys: usize,
}

impl AuthRateLimiter {
    pub fn new(max_attempts: usize, window: Duration) -> Self {
        Self::with_capacity(max_attempts, window, MAX_TRACKED_KEYS)
    }

    pub fn with_capacity(max_attempts: usize, window: Duration, max_keys: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            max_attempts,
            window,
            max_keys: max_keys.max(1),
        }
    }

    #[cfg(test)]
    pub fn check_and_record(&self, key: &str) -> Result<(), AppError> {
        self.check_and_record_many(&[key])
    }

    /// Verifica e registra múltiplas chaves atomicamente (ex.: `email:...` e `ip:...`),
    /// impedindo bypass por spoofing de IP ou password spraying.
    pub fn check_and_record_many(&self, keys: &[&str]) -> Result<(), AppError> {
        let now = Instant::now();
        let mut map = self
            .inner
            .lock()
            .map_err(|_| AppError::Internal("rate limiter mutex poisoned".to_string()))?;

        if map.len() >= self.max_keys {
            map.retain(|_, timestamps| {
                timestamps.retain(|ts| now.saturating_duration_since(*ts) < self.window);
                !timestamps.is_empty()
            });
        }

        // Se ainda estiver no teto (ex.: flood com milhares de chaves únicas), remove as mais antigas.
        while map.len() + keys.len() > self.max_keys {
            let oldest_key = map
                .iter()
                .min_by_key(|(_, ts)| ts.last().copied().unwrap_or(now))
                .map(|(k, _)| k.clone());
            match oldest_key {
                Some(k) => {
                    map.remove(&k);
                }
                None => break,
            }
        }

        for &key in keys {
            if let Some(entries) = map.get_mut(key) {
                entries.retain(|ts| now.saturating_duration_since(*ts) < self.window);
                if entries.len() >= self.max_attempts {
                    return Err(AppError::TooManyRequests(
                        "Muitas tentativas de autenticação. Aguarde alguns minutos e tente novamente."
                            .to_string(),
                    ));
                }
            }
        }

        for &key in keys {
            let entries = map.entry(key.to_string()).or_default();
            entries.retain(|ts| now.saturating_duration_since(*ts) < self.window);
            entries.push(now);
        }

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

    #[test]
    fn dual_key_rate_limiter_blocks_spoofed_ip_attacks_against_same_email() {
        let limiter = AuthRateLimiter::new(3, Duration::from_secs(60));
        for i in 0..3 {
            let ip_key = format!("ip:198.51.100.{i}");
            assert!(limiter
                .check_and_record_many(&["email:vitima@exemplo.com", &ip_key])
                .is_ok());
        }

        // Mesmo forjando um 4º IP diferente, a chave do e-mail bloqueia imediatamente.
        assert!(matches!(
            limiter.check_and_record_many(&["email:vitima@exemplo.com", "ip:203.0.113.99"]),
            Err(AppError::TooManyRequests(_))
        ));
    }

    #[test]
    fn rate_limiter_enforces_hard_memory_cap_under_key_flood() {
        let limiter = AuthRateLimiter::with_capacity(5, Duration::from_secs(60), 4);
        for i in 0..20 {
            let key = format!("ip:10.0.0.{i}");
            assert!(limiter.check_and_record(&key).is_ok());
        }
        let guard = limiter.inner.lock().unwrap();
        assert!(guard.len() <= 4);
    }
}
