use std::sync::OnceLock;

use argon2::password_hash::rand_core::OsRng as ArgonOsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::error::AppError;

pub const MIN_PASSWORD_LEN: usize = 10;
pub const MAX_PASSWORD_LEN: usize = 128;
pub const MAX_NAME_LEN: usize = 200;
pub const MAX_TITLE_LEN: usize = 300;
pub const MAX_CODE_LEN: usize = 32;
pub const MAX_TEXT_BODY_LEN: usize = 16_000;
pub const MAX_EXTERNAL_SOURCE_LEN: usize = 32;
pub const MAX_EXTERNAL_ID_LEN: usize = 128;
pub const MAX_EXTERNAL_URL_LEN: usize = 2048;

static DUMMY_ARGON2_HASH: OnceLock<String> = OnceLock::new();

fn dummy_argon2_hash() -> &'static str {
    DUMMY_ARGON2_HASH
        .get_or_init(|| {
            hash_password("central-duck-dummy-timing-guard")
                .expect("failed to initialize dummy argon2 hash")
        })
        .as_str()
}

/// Executa verificação Argon2id contra um hash dummy para equalizar o tempo de resposta
/// quando o e-mail informado no login não existe (mitigação de timing side-channel).
pub fn verify_dummy_password(password: &str) {
    let _ = verify_password(password, dummy_argon2_hash());
}

pub fn validate_text_len(value: &str, max_chars: usize, label: &str) -> Result<(), AppError> {
    if value.chars().count() > max_chars {
        return Err(AppError::BadRequest(format!(
            "{label} excede o limite de {max_chars} caracteres."
        )));
    }
    Ok(())
}

pub fn sanitize_optional_hex_color(raw: Option<String>) -> Result<Option<String>, AppError> {
    let Some(val) = raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let valid = val.len() == 7
        && val.starts_with('#')
        && val[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if !valid {
        return Err(AppError::BadRequest(
            "Cor da disciplina inválida. Use o formato hexadecimal #RRGGBB.".to_string(),
        ));
    }
    Ok(Some(val.to_uppercase()))
}

pub fn sanitize_external_source(raw: Option<String>) -> Result<Option<String>, AppError> {
    let Some(val) = raw.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if val.len() > MAX_EXTERNAL_SOURCE_LEN
        || !val
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    {
        return Err(AppError::BadRequest(
            "Origem externa inválida (use apenas letras minúsculas, números, '_' ou '-')."
                .to_string(),
        ));
    }
    Ok(Some(val))
}

pub fn sanitize_external_id(raw: Option<String>) -> Result<Option<String>, AppError> {
    let Some(val) = raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if val.chars().count() > MAX_EXTERNAL_ID_LEN || val.chars().any(char::is_control) {
        return Err(AppError::BadRequest(
            "Identificador externo inválido.".to_string(),
        ));
    }
    Ok(Some(val))
}

pub fn sanitize_external_url(raw: Option<String>) -> Result<Option<String>, AppError> {
    let Some(val) = raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if val.len() > MAX_EXTERNAL_URL_LEN
        || val.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(AppError::BadRequest(
            "URL externa inválida ou longa demais.".to_string(),
        ));
    }
    let Some(rest) = val.strip_prefix("https://") else {
        return Err(AppError::BadRequest(
            "A URL externa deve usar HTTPS (https://).".to_string(),
        ));
    };
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || !host.contains('.') || host.starts_with('.') || host.ends_with('.') {
        return Err(AppError::BadRequest(
            "URL externa inválida.".to_string(),
        ));
    }
    Ok(Some(val))
}

pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

pub fn validate_email(email: &str) -> Result<String, AppError> {
    let normalized = normalize_email(email);
    if normalized.is_empty() || normalized.len() > 254 || normalized.contains(char::is_whitespace) {
        return Err(AppError::BadRequest("E-mail inválido.".to_string()));
    }

    let Some((local, domain)) = normalized.split_once('@') else {
        return Err(AppError::BadRequest("E-mail inválido.".to_string()));
    };

    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
    {
        return Err(AppError::BadRequest("E-mail inválido.".to_string()));
    }

    Ok(normalized)
}

pub fn validate_password(password: &str) -> Result<(), AppError> {
    let char_count = password.chars().count();
    if char_count < MIN_PASSWORD_LEN {
        return Err(AppError::BadRequest(format!(
            "A senha deve ter pelo menos {MIN_PASSWORD_LEN} caracteres."
        )));
    }
    if password.len() > MAX_PASSWORD_LEN {
        return Err(AppError::BadRequest(
            "A senha excede o tamanho máximo permitido.".to_string(),
        ));
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut ArgonOsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(format!("argon2 hash failed: {e}")))?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, password_hash: &str) -> Result<bool, AppError> {
    let parsed = PasswordHash::new(password_hash)
        .map_err(|e| AppError::Internal(format!("invalid stored password hash: {e}")))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

/// Generates a 256-bit cryptographically random token and its SHA-256 hex digest.
/// Only the SHA-256 digest should be stored in the database.
pub fn generate_session_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let raw_token = hex::encode(bytes);
    let token_hash = hash_session_token(&raw_token);
    (raw_token, token_hash)
}

pub fn hash_session_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    hex::encode(digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_hashes_and_verifies_passwords() {
        let hash = hash_password("minha-senha-segura-123").expect("hash ok");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("minha-senha-segura-123", &hash).expect("verify ok"));
        assert!(!verify_password("senha-errada-1234", &hash).expect("verify ok"));
    }

    #[test]
    fn session_token_and_sha256_hash_are_distinct_and_deterministic() {
        let (raw, hash) = generate_session_token();
        assert_eq!(raw.len(), 64);
        assert_eq!(hash.len(), 64);
        assert_ne!(raw, hash);
        assert_eq!(hash_session_token(&raw), hash);
    }

    #[test]
    fn email_and_password_validation_rules() {
        assert_eq!(
            validate_email("  Aluno@Exemplo.COM ").unwrap(),
            "aluno@exemplo.com"
        );
        assert!(validate_email("invalido").is_err());
        assert!(validate_email("a@b").is_err());
        assert!(validate_email("a@.com").is_err());

        assert!(validate_password("curta").is_err());
        assert!(validate_password("senha-forte-123").is_ok());
    }

    #[test]
    fn external_fields_and_hex_color_validation_reject_unsafe_inputs() {
        assert_eq!(
            sanitize_external_source(Some(" Moodle ".to_string())).unwrap(),
            Some("moodle".to_string())
        );
        assert!(sanitize_external_source(Some("moodle;drop".to_string())).is_err());
        assert!(sanitize_external_source(Some("a".repeat(40))).is_err());

        assert_eq!(
            sanitize_external_id(Some(" cmid:48291 ".to_string())).unwrap(),
            Some("cmid:48291".to_string())
        );
        assert!(sanitize_external_id(Some("bad\nid".to_string())).is_err());

        assert_eq!(
            sanitize_external_url(Some("https://moodle.exemplo.edu.br/mod/assign/view.php?id=42".to_string())).unwrap(),
            Some("https://moodle.exemplo.edu.br/mod/assign/view.php?id=42".to_string())
        );
        assert!(sanitize_external_url(Some("http://moodle.exemplo.edu.br/mod/assign/view.php?id=42".to_string())).is_err());
        assert!(sanitize_external_url(Some("javascript:alert(1)".to_string())).is_err());
        assert!(sanitize_external_url(Some("file:///C:/Windows/System32".to_string())).is_err());
        assert!(sanitize_external_url(Some("https://moodle.exemplo.edu.br/a\nb".to_string())).is_err());

        assert_eq!(
            sanitize_optional_hex_color(Some("#3b82f6".to_string())).unwrap(),
            Some("#3B82F6".to_string())
        );
        assert!(sanitize_optional_hex_color(Some("red".to_string())).is_err());
        assert!(sanitize_optional_hex_color(Some("#12345".to_string())).is_err());
    }
}
