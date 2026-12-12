use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub server_host: String,
    pub server_port: u16,
    pub session_ttl_days: i64,
    pub allow_registration: bool,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let _ = dotenvy::dotenv();

        let raw_database_url = env::var("DATABASE_URL")
            .map_err(|_| "Variável de ambiente DATABASE_URL não configurada.".to_string())?;
        let database_url = sanitize_database_url(&raw_database_url)?;

        let server_host = env::var("SERVER_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());

        let server_port = resolve_port(env::var("PORT").ok(), env::var("SERVER_PORT").ok());

        let session_ttl_days = env::var("SESSION_TTL_DAYS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(30)
            .clamp(1, 365);

        let allow_registration = parse_bool_env(env::var("ALLOW_REGISTRATION").ok(), true);

        Ok(Self {
            database_url,
            server_host,
            server_port,
            session_ttl_days,
            allow_registration,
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

fn sanitize_database_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| {
            trimmed
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
        })
        .unwrap_or(trimmed)
        .trim();

    if unquoted.is_empty() {
        return Err("Variável de ambiente DATABASE_URL está vazia.".to_string());
    }

    if !(unquoted.starts_with("postgres://") || unquoted.starts_with("postgresql://")) {
        return Err(
            "DATABASE_URL inválida: deve começar com 'postgresql://' ou 'postgres://' (sem 'DATABASE_URL=', sem 'psql' e sem aspas)."
                .to_string(),
        );
    }

    Ok(unquoted.to_string())
}

fn parse_bool_env(raw: Option<String>, default: bool) -> bool {
    match raw.as_deref().map(|s| s.trim().to_ascii_lowercase()) {
        Some(v) if matches!(v.as_str(), "false" | "0" | "no" | "off") => false,
        Some(v) if matches!(v.as_str(), "true" | "1" | "yes" | "on") => true,
        _ => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_allow_registration_defaults_true_and_accepts_false_flags() {
        assert!(parse_bool_env(None, true));
        assert!(parse_bool_env(Some("".to_string()), true));
        assert!(parse_bool_env(Some("true".to_string()), false));
        assert!(parse_bool_env(Some("1".to_string()), false));
        assert!(!parse_bool_env(Some("false".to_string()), true));
        assert!(!parse_bool_env(Some("FALSE".to_string()), true));
        assert!(!parse_bool_env(Some("0".to_string()), true));
        assert!(!parse_bool_env(Some("no".to_string()), true));
        assert!(!parse_bool_env(Some("off".to_string()), true));
    }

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

    #[test]
    fn sanitize_database_url_handles_quotes_and_rejects_malformed_values() {
        let valid = "postgresql://user:pass@ep-demo.neon.tech/neondb?sslmode=require";
        assert_eq!(sanitize_database_url(valid).unwrap(), valid);
        assert_eq!(
            sanitize_database_url(&format!("  '{valid}'  ")).unwrap(),
            valid
        );
        assert_eq!(
            sanitize_database_url(&format!("\"{valid}\"")).unwrap(),
            valid
        );
        assert!(sanitize_database_url("postgres://u:p@localhost/db").is_ok());

        // Reproduz erros comuns no Render que causavam Configuration(RelativeUrlWithoutBase)
        assert!(sanitize_database_url("").is_err());
        assert!(sanitize_database_url("   ").is_err());
        assert!(sanitize_database_url(&format!("DATABASE_URL={valid}")).is_err());
        assert!(sanitize_database_url(&format!("psql '{valid}'")).is_err());
    }
}
