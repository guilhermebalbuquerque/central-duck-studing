use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use shared::dto::{CreateSemesterRequest, UpdateSemesterRequest};
use shared::models::Semester;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::AppError;
use crate::routes::row_to_semester;
use crate::security::{validate_text_len, MAX_NAME_LEN};
use crate::state::AppState;

pub async fn list_semesters(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<Semester>>, AppError> {
    let rows = sqlx::query(
        r#"
        SELECT id, name, starts_on, ends_on, is_active
        FROM semesters
        WHERE user_id = $1
        ORDER BY is_active DESC, starts_on DESC NULLS LAST, created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let semesters = rows
        .iter()
        .map(row_to_semester)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Json(semesters))
}

pub async fn create_semester(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSemesterRequest>,
) -> Result<(StatusCode, Json<Semester>), AppError> {
    let name = payload.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest(
            "O nome do semestre não pode ficar vazio".to_string(),
        ));
    }
    validate_text_len(&name, MAX_NAME_LEN, "O nome do semestre")?;
    if let (Some(starts_on), Some(ends_on)) = (payload.starts_on, payload.ends_on) {
        if ends_on < starts_on {
            return Err(AppError::BadRequest(
                "A data de término do semestre não pode ser anterior à data de início".to_string(),
            ));
        }
    }

    let id = Uuid::new_v4();
    let mut tx = state.db.begin().await?;

    if payload.is_active {
        sqlx::query(
            "UPDATE semesters SET is_active = FALSE WHERE user_id = $1 AND is_active = TRUE",
        )
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;
    }

    let row = sqlx::query(
        r#"
        INSERT INTO semesters (id, user_id, name, starts_on, ends_on, is_active)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, name, starts_on, ends_on, is_active
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&name)
    .bind(payload.starts_on)
    .bind(payload.ends_on)
    .bind(payload.is_active)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(row_to_semester(&row)?)))
}

pub async fn update_semester(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateSemesterRequest>,
) -> Result<Json<Semester>, AppError> {
    let existing_row = sqlx::query(
        r#"
        SELECT id, name, starts_on, ends_on, is_active
        FROM semesters
        WHERE id = $1 AND user_id = $2
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Semestre não encontrado".to_string()))?;

    let mut semester = row_to_semester(&existing_row)?;

    if let Some(name) = payload.name {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest(
                "O nome do semestre não pode ficar vazio".to_string(),
            ));
        }
        validate_text_len(&trimmed, MAX_NAME_LEN, "O nome do semestre")?;
        semester.name = trimmed;
    }
    if let Some(starts_on) = payload.starts_on {
        semester.starts_on = starts_on;
    }
    if let Some(ends_on) = payload.ends_on {
        semester.ends_on = ends_on;
    }
    if let Some(is_active) = payload.is_active {
        semester.is_active = is_active;
    }
    if let (Some(starts_on), Some(ends_on)) = (semester.starts_on, semester.ends_on) {
        if ends_on < starts_on {
            return Err(AppError::BadRequest(
                "A data de término do semestre não pode ser anterior à data de início".to_string(),
            ));
        }
    }

    let mut tx = state.db.begin().await?;
    if semester.is_active {
        sqlx::query(
            "UPDATE semesters SET is_active = FALSE WHERE user_id = $1 AND id <> $2 AND is_active = TRUE",
        )
        .bind(auth.user_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }

    let updated = sqlx::query(
        r#"
        UPDATE semesters
        SET name = $3, starts_on = $4, ends_on = $5, is_active = $6
        WHERE id = $1 AND user_id = $2
        RETURNING id, name, starts_on, ends_on, is_active
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&semester.name)
    .bind(semester.starts_on)
    .bind(semester.ends_on)
    .bind(semester.is_active)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Semestre não encontrado".to_string()))?;

    tx.commit().await?;

    Ok(Json(row_to_semester(&updated)?))
}

pub async fn delete_semester(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let result = sqlx::query("DELETE FROM semesters WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(&state.db)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Semestre não encontrado".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}
