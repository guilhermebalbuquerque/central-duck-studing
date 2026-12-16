use axum::extract::{FromRequestParts, Path, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::{Duration, Utc};
use shared::dto::{AuthResponse, LoginRequest, RegisterRequest, SessionInfo, UserInfo};
use sqlx::Row;
use uuid::Uuid;

use crate::error::AppError;
use crate::security::{
    generate_session_token, hash_password, hash_session_token, normalize_email, validate_email,
    validate_password, verify_dummy_password, verify_password, MAX_PASSWORD_LEN,
};
use crate::state::AppState;

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub email: String,
    pub display_name: Option<String>,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("Token de autenticação ausente".to_string()))?;

        let raw_token = auth_header
            .strip_prefix("Bearer ")
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| {
                AppError::Unauthorized("Formato de autorização inválido".to_string())
            })?;

        let token_hash = hash_session_token(raw_token);

        let row = sqlx::query(
            r#"
            SELECT s.id AS session_id, s.user_id, u.email, u.display_name
            FROM sessions s
            INNER JOIN users u ON u.id = s.user_id
            WHERE s.token_hash = $1
              AND s.revoked_at IS NULL
              AND s.expires_at > NOW()
            "#,
        )
        .bind(token_hash)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::Unauthorized("Sessão inválida ou expirada".to_string()))?;

        let session_id: Uuid = row.try_get("session_id")?;
        let user_id: Uuid = row.try_get("user_id")?;
        let email: String = row.try_get("email")?;
        let display_name: Option<String> = row.try_get("display_name")?;

        sqlx::query("UPDATE sessions SET last_used_at = NOW() WHERE id = $1 AND user_id = $2")
            .bind(session_id)
            .bind(user_id)
            .execute(&state.db)
            .await?;

        Ok(Self {
            user_id,
            session_id,
            email,
            display_name,
        })
    }
}

fn extract_client_ip(headers: &HeaderMap) -> String {
    // Em provedores com proxy reverso (Render/Cloudflare), `cf-connecting-ip` / `true-client-ip`
    // ou o ÚLTIMO hop de `x-forwarded-for` representa o IP real observado pelo proxy (e não o
    // primeiro valor forjável enviado pelo cliente).
    if let Some(trusted) = headers
        .get("cf-connecting-ip")
        .or_else(|| headers.get("true-client-ip"))
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return trusted.chars().take(64).collect();
    }

    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').map(str::trim).find(|s| !s.is_empty()))
        .unwrap_or("direct")
        .chars()
        .take(64)
        .collect()
}

fn rate_limit_keys(headers: &HeaderMap, email: &str) -> (String, String) {
    let client_ip = extract_client_ip(headers);
    let normalized_email: String = normalize_email(email).chars().take(254).collect();
    (
        format!("email:{normalized_email}"),
        format!("ip:{client_ip}"),
    )
}

fn sanitize_device_name(device_name: &str) -> String {
    let trimmed = device_name.trim();
    if trimmed.is_empty() {
        "Dispositivo desconhecido".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<AuthResponse>), AppError> {
    if !state.allow_registration {
        return Err(AppError::Forbidden(
            "O cadastro de novas contas está desabilitado nesta instância.".to_string(),
        ));
    }

    let (email_key, ip_key) = rate_limit_keys(&headers, &payload.email);
    state
        .auth_limiter
        .check_and_record_many(&[&email_key, &ip_key])?;

    let email = validate_email(&payload.email)?;
    validate_password(&payload.password)?;

    let password_plain = payload.password;
    let password_hash = tokio::task::spawn_blocking(move || hash_password(&password_plain))
        .await
        .map_err(|e| AppError::Internal(format!("blocking join error: {e}")))??;

    let display_name = payload
        .display_name
        .map(|s| s.trim().chars().take(120).collect::<String>())
        .filter(|s| !s.is_empty());
    let device_name = sanitize_device_name(&payload.device_name);

    let user_id = Uuid::new_v4();
    let session_id = Uuid::new_v4();
    let (raw_token, token_hash) = generate_session_token();
    let expires_at = Utc::now() + Duration::days(state.session_ttl_days);

    let mut tx = state.db.begin().await?;

    let insert_user = sqlx::query(
        r#"
        INSERT INTO users (id, email, password_hash, display_name)
        VALUES ($1, $2, $3, $4)
        "#,
    )
    .bind(user_id)
    .bind(&email)
    .bind(&password_hash)
    .bind(&display_name)
    .execute(&mut *tx)
    .await;

    if let Err(err) = insert_user {
        if let sqlx::Error::Database(db_err) = &err {
            if db_err.code().as_deref() == Some("23505") {
                return Err(AppError::Conflict(
                    "Já existe uma conta cadastrada com este e-mail".to_string(),
                ));
            }
        }
        return Err(AppError::from(err));
    }

    sqlx::query(
        r#"
        INSERT INTO sessions (id, user_id, token_hash, device_name, expires_at)
        VALUES ($1, $2, $3, $4, $5)
        "#,
    )
    .bind(session_id)
    .bind(user_id)
    .bind(&token_hash)
    .bind(&device_name)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(AuthResponse {
            token: raw_token,
            expires_at,
            user: UserInfo {
                id: user_id,
                email,
                display_name,
            },
        }),
    ))
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<AuthResponse>, AppError> {
    let email = normalize_email(&payload.email);
    let (email_key, ip_key) = rate_limit_keys(&headers, &email);
    state
        .auth_limiter
        .check_and_record_many(&[&email_key, &ip_key])?;

    if payload.password.is_empty() || payload.password.len() > MAX_PASSWORD_LEN {
        return Err(AppError::Unauthorized(
            "E-mail ou senha inválidos".to_string(),
        ));
    }

    let row = sqlx::query(
        r#"
        SELECT id, email, password_hash, display_name
        FROM users
        WHERE email = $1
        "#,
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await?;

    let Some(user_row) = row else {
        // Equaliza o tempo de resposta com um hash Argon2id real para evitar enumeração de e-mail.
        let password_plain = payload.password;
        let _ = tokio::task::spawn_blocking(move || verify_dummy_password(&password_plain)).await;
        return Err(AppError::Unauthorized(
            "E-mail ou senha inválidos".to_string(),
        ));
    };

    let stored_hash: String = user_row.try_get("password_hash")?;
    let password_plain = payload.password;
    let valid = tokio::task::spawn_blocking(move || verify_password(&password_plain, &stored_hash))
        .await
        .map_err(|e| AppError::Internal(format!("blocking join error: {e}")))??;

    if !valid {
        return Err(AppError::Unauthorized(
            "E-mail ou senha inválidos".to_string(),
        ));
    }

    let user_id: Uuid = user_row.try_get("id")?;
    let user_email: String = user_row.try_get("email")?;
    let display_name: Option<String> = user_row.try_get("display_name")?;

    let session_id = Uuid::new_v4();
    let (raw_token, token_hash) = generate_session_token();
    let expires_at = Utc::now() + Duration::days(state.session_ttl_days);
    let device_name = sanitize_device_name(&payload.device_name);

    sqlx::query(
        r#"
        INSERT INTO sessions (id, user_id, token_hash, device_name, expires_at)
        VALUES ($1, $2, $3, $4, $5)
        "#,
    )
    .bind(session_id)
    .bind(user_id)
    .bind(&token_hash)
    .bind(&device_name)
    .bind(expires_at)
    .execute(&state.db)
    .await?;

    Ok(Json(AuthResponse {
        token: raw_token,
        expires_at,
        user: UserInfo {
            id: user_id,
            email: user_email,
            display_name,
        },
    }))
}

pub async fn logout(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<StatusCode, AppError> {
    sqlx::query("UPDATE sessions SET revoked_at = NOW() WHERE id = $1 AND user_id = $2")
        .bind(auth.session_id)
        .bind(auth.user_id)
        .execute(&state.db)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn me(auth: AuthUser) -> Json<UserInfo> {
    Json(UserInfo {
        id: auth.user_id,
        email: auth.email,
        display_name: auth.display_name,
    })
}

pub async fn list_sessions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SessionInfo>>, AppError> {
    let rows = sqlx::query(
        r#"
        SELECT id, device_name, created_at, last_used_at, expires_at
        FROM sessions
        WHERE user_id = $1
          AND revoked_at IS NULL
          AND expires_at > NOW()
        ORDER BY last_used_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let mut sessions = Vec::with_capacity(rows.len());
    for row in rows {
        let id: Uuid = row.try_get("id")?;
        sessions.push(SessionInfo {
            id,
            device_name: row.try_get("device_name")?,
            created_at: row.try_get("created_at")?,
            last_used_at: row.try_get("last_used_at")?,
            expires_at: row.try_get("expires_at")?,
            is_current: id == auth.session_id,
        });
    }

    Ok(Json(sessions))
}

pub async fn revoke_session(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let result = sqlx::query(
        r#"
        UPDATE sessions
        SET revoked_at = NOW()
        WHERE id = $1
          AND user_id = $2
          AND revoked_at IS NULL
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .execute(&state.db)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Sessão não encontrada".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn extract_client_ip_uses_last_forwarded_hop_or_trusted_header() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.2.3.4, 198.51.100.77"),
        );
        assert_eq!(extract_client_ip(&headers), "198.51.100.77");

        headers.insert("cf-connecting-ip", HeaderValue::from_static("203.0.113.55"));
        assert_eq!(extract_client_ip(&headers), "203.0.113.55");
    }
}
