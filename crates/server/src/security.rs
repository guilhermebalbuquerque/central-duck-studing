use argon2::password_hash::rand_core::OsRng as ArgonOsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::error::AppError;

pub const MIN_PASSWORD_LEN: usize = 10;
pub const MAX_PASSWORD_LEN: usize = 128;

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
}
