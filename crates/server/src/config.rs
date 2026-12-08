use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub server_host: String,
    pub server_port: u16,
    pub session_ttl_days: i64,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let _ = dotenvy::dotenv();

        let database_url = env::var("DATABASE_URL")
            .map_err(|_| "Variável de ambiente DATABASE_URL não configurada.".to_string())?;
        if database_url.trim().is_empty() {
            return Err("Variável de ambiente DATABASE_URL está vazia.".to_string());
        }

        let server_host = env::var("SERVER_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());

        let server_port = resolve_port(env::var("PORT").ok(), env::var("SERVER_PORT").ok());

        let session_ttl_days = env::var("SESSION_TTL_DAYS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(30)
            .clamp(1, 365);

        Ok(Self {
            database_url,
            server_host,
            server_port,
            session_ttl_days,
        })
    }

    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.server_host, self.server_port)
    }
}

fn resolve_port(port_env: Option<String>, server_port_env: Option<String>) -> u16 {
    port_env
        .and_then(|v| v.trim().parse::<u16>().ok())
        .or_else(|| server_port_env.and_then(|v| v.trim().parse::<u16>().ok()))
        .unwrap_or(8080)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_takes_precedence_over_server_port() {
        assert_eq!(
            resolve_port(Some("10000".to_string()), Some("8080".to_string())),
            10000
        );
        assert_eq!(resolve_port(None, Some("9090".to_string())), 9090);
        assert_eq!(
            resolve_port(Some("".to_string()), Some("9090".to_string())),
            9090
        );
        assert_eq!(resolve_port(None, None), 8080);
    }
}
