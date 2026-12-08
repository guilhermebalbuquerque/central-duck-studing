use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use shared::dto::{CreateTaskRequest, UpdateTaskRequest};
use shared::models::Task;
use sqlx::Row;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::AppError;
use crate::routes::{row_to_task, str_to_task_status, task_kind_to_str, task_status_to_str};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct TaskQuery {
    pub subject_id: Option<Uuid>,
    pub status: Option<String>,
}

async fn verify_task_links(
    state: &AppState,
    user_id: Uuid,
    subject_id: Option<Uuid>,
    assessment_id: Option<Uuid>,
) -> Result<(), AppError> {
    if let Some(sid) = subject_id {
        let exists = sqlx::query("SELECT 1 FROM subjects WHERE id = $1 AND user_id = $2")
            .bind(sid)
            .bind(user_id)
            .fetch_optional(&state.db)
            .await?;
        if exists.is_none() {
            return Err(AppError::NotFound("Disciplina não encontrada".to_string()));
        }
    }

    if let Some(aid) = assessment_id {
        let row =
            sqlx::query("SELECT subject_id FROM assessments WHERE id = $1 AND user_id = $2")
                .bind(aid)
                .bind(user_id)
                .fetch_optional(&state.db)
                .await?
                .ok_or_else(|| AppError::NotFound("Avaliação não encontrada".to_string()))?;

        if let Some(sid) = subject_id {
            let assessment_subject_id: Uuid = row.try_get("subject_id")?;
            if assessment_subject_id != sid {
                return Err(AppError::BadRequest(
                    "A avaliação selecionada não pertence à disciplina informada".to_string(),
                ));
            }
        }
    }

    Ok(())
}

pub async fn list_tasks(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<TaskQuery>,
) -> Result<Json<Vec<Task>>, AppError> {
    let status_filter = match query.status.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let parsed = str_to_task_status(raw.trim())?;
            Some(task_status_to_str(parsed).to_string())
        }
        _ => None,
    };

    let rows = sqlx::query(
        r#"
        SELECT id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost
        FROM tasks
        WHERE user_id = $1
          AND ($2::uuid IS NULL OR subject_id = $2)
          AND ($3::text IS NULL OR status = $3)
        ORDER BY due_at ASC NULLS LAST, created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(query.subject_id)
    .bind(status_filter)
    .fetch_all(&state.db)
    .await?;

    let tasks = rows
        .iter()
        .map(row_to_task)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Json(tasks))
}

pub async fn create_task(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateTaskRequest>,
) -> Result<(StatusCode, Json<Task>), AppError> {
    let title = payload.title.trim().to_string();
    if title.is_empty() {
        return Err(AppError::BadRequest(
            "O título da tarefa não pode ficar vazio".to_string(),
        ));
    }

    verify_task_links(
        &state,
        auth.user_id,
        payload.subject_id,
        payload.assessment_id,
    )
    .await?;

    let id = Uuid::new_v4();
    let description = payload
        .description
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let effort = payload.effort.clamp(1, 5) as i16;
    let manual_boost = payload.manual_boost.clamp(-10, 10);

    let row = sqlx::query(
        r#"
        INSERT INTO tasks
            (id, user_id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost)
        VALUES
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(payload.subject_id)
    .bind(payload.assessment_id)
    .bind(&title)
    .bind(&description)
    .bind(task_kind_to_str(payload.kind))
    .bind(task_status_to_str(payload.status))
    .bind(payload.due_at)
    .bind(effort)
    .bind(manual_boost)
    .fetch_one(&state.db)
    .await?;

    Ok((StatusCode::CREATED, Json(row_to_task(&row)?)))
}

pub async fn update_task(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateTaskRequest>,
) -> Result<Json<Task>, AppError> {
    let existing_row = sqlx::query(
        r#"
        SELECT id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost
        FROM tasks
        WHERE id = $1 AND user_id = $2
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Tarefa não encontrada".to_string()))?;

    let mut task = row_to_task(&existing_row)?;

    if let Some(subject_id) = payload.subject_id {
        task.subject_id = subject_id;
    }
    if let Some(assessment_id) = payload.assessment_id {
        task.assessment_id = assessment_id;
    }
    if let Some(title) = payload.title {
        let trimmed = title.trim().to_string();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest(
                "O título da tarefa não pode ficar vazio".to_string(),
            ));
        }
        task.title = trimmed;
    }
    if let Some(description) = payload.description {
        task.description = description
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
    if let Some(kind) = payload.kind {
        task.kind = kind;
    }
    if let Some(status) = payload.status {
        task.status = status;
    }
    if let Some(due_at) = payload.due_at {
        task.due_at = due_at;
    }
    if let Some(effort) = payload.effort {
        task.effort = effort.clamp(1, 5);
    }
    if let Some(manual_boost) = payload.manual_boost {
        task.manual_boost = manual_boost.clamp(-10, 10);
    }

    verify_task_links(&state, auth.user_id, task.subject_id, task.assessment_id).await?;

    let updated = sqlx::query(
        r#"
        UPDATE tasks
        SET subject_id = $3,
            assessment_id = $4,
            title = $5,
            description = $6,
            kind = $7,
            status = $8,
            due_at = $9,
            effort = $10,
            manual_boost = $11
        WHERE id = $1 AND user_id = $2
        RETURNING id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(task.subject_id)
    .bind(task.assessment_id)
    .bind(&task.title)
    .bind(&task.description)
    .bind(task_kind_to_str(task.kind))
    .bind(task_status_to_str(task.status))
    .bind(task.due_at)
    .bind(task.effort as i16)
    .bind(task.manual_boost)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Tarefa não encontrada".to_string()))?;

    Ok(Json(row_to_task(&updated)?))
}

pub async fn delete_task(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let result = sqlx::query("DELETE FROM tasks WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(&state.db)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Tarefa não encontrada".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}
