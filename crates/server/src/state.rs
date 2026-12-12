use sqlx::PgPool;

use crate::rate_limit::AuthRateLimiter;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub auth_limiter: AuthRateLimiter,
    pub session_ttl_days: i64,
    pub allow_registration: bool,
}
