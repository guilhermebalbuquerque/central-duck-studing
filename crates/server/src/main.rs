mod auth;
mod config;
mod error;
mod rate_limit;
mod routes;
mod security;
mod state;

use std::net::SocketAddr;
use std::time::Duration;

use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::rate_limit::AuthRateLimiter;
use crate::state::AppState;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,server=debug")),
        )
        .init();

    let config = match Config::from_env() {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::error!("{err}");
            std::process::exit(1);
        }
    };

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(30))
        .connect(&config.database_url)
        .await
        .expect("Falha ao conectar ao PostgreSQL");

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("Falha ao executar migrations no PostgreSQL");

    let state = AppState {
        db: pool,
        auth_limiter: AuthRateLimiter::new(10, Duration::from_secs(15 * 60)),
        session_ttl_days: config.session_ttl_days,
        allow_registration: config.allow_registration,
    };

    let app = routes::build_router(state);
    let addr: SocketAddr = config
        .bind_addr()
        .parse()
        .expect("Endereço SERVER_HOST:PORT/SERVER_PORT inválido");

    tracing::info!("Servidor central-duck-studing rodando em http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Falha ao abrir porta TCP");

    axum::serve(listener, app)
        .await
        .expect("Erro no servidor HTTP");
}
