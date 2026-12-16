use std::collections::HashSet;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use shared::dto::{
    BulkImportTasksRequest, BulkImportTasksResponse, CreateTaskRequest, UpdateTaskRequest,
};
use shared::models::{Task, TaskStatus};
use shared::moodle_import::normalize_for_match;
use sqlx::Row;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::AppError;
use crate::routes::{row_to_task, str_to_task_status, task_kind_to_str, task_status_to_str};
use crate::security::{
    sanitize_external_id, sanitize_external_source, sanitize_external_url, validate_text_len,
    MAX_TEXT_BODY_LEN, MAX_TITLE_LEN,
};
use crate::state::AppState;

const TASK_SELECT_COLS: &str = "id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost, external_source, external_id, external_url";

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

    let sql = format!(
        "SELECT {TASK_SELECT_COLS} FROM tasks \
         WHERE user_id = $1 \
           AND ($2::uuid IS NULL OR subject_id = $2) \
           AND ($3::text IS NULL OR status = $3) \
         ORDER BY due_at ASC NULLS LAST, created_at DESC"
    );

    let rows = sqlx::query(&sql)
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
    validate_text_len(&title, MAX_TITLE_LEN, "O título da tarefa")?;

    let description = payload
        .description
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(desc) = &description {
        validate_text_len(desc, MAX_TEXT_BODY_LEN, "A descrição da tarefa")?;
    }

    let external_source = sanitize_external_source(payload.external_source)?;
    let external_id = sanitize_external_id(payload.external_id)?;
    let external_url = sanitize_external_url(payload.external_url)?;

    verify_task_links(
        &state,
        auth.user_id,
        payload.subject_id,
        payload.assessment_id,
    )
    .await?;

    let id = Uuid::new_v4();
    let effort = payload.effort.clamp(1, 5) as i16;
    let manual_boost = payload.manual_boost.clamp(-10, 10);

    let sql = format!(
        "INSERT INTO tasks \
            (id, user_id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost, external_source, external_id, external_url) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) \
         RETURNING {TASK_SELECT_COLS}"
    );

    let row = sqlx::query(&sql)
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
        .bind(&external_source)
        .bind(&external_id)
        .bind(&external_url)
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
    let select_sql =
        format!("SELECT {TASK_SELECT_COLS} FROM tasks WHERE id = $1 AND user_id = $2");
    let existing_row = sqlx::query(&select_sql)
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
        validate_text_len(&trimmed, MAX_TITLE_LEN, "O título da tarefa")?;
        task.title = trimmed;
    }
    if let Some(description) = payload.description {
        let cleaned = description
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(desc) = &cleaned {
            validate_text_len(desc, MAX_TEXT_BODY_LEN, "A descrição da tarefa")?;
        }
        task.description = cleaned;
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

    let update_sql = format!(
        "UPDATE tasks \
         SET subject_id = $3, \
             assessment_id = $4, \
             title = $5, \
             description = $6, \
             kind = $7, \
             status = $8, \
             due_at = $9, \
             effort = $10, \
             manual_boost = $11 \
         WHERE id = $1 AND user_id = $2 \
         RETURNING {TASK_SELECT_COLS}"
    );

    let updated = sqlx::query(&update_sql)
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

const MAX_BULK_IMPORT_ITEMS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
struct SanitizedImportItem {
    subject_id: Option<Uuid>,
    title: String,
    description: Option<String>,
    status: TaskStatus,
    due_at: Option<DateTime<Utc>>,
    external_source: Option<String>,
    external_id: Option<String>,
    external_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MergedTaskUpdate {
    subject_id: Option<Uuid>,
    title: String,
    description: Option<String>,
    status: TaskStatus,
    due_at: Option<DateTime<Utc>>,
    external_source: Option<String>,
    external_id: Option<String>,
    external_url: Option<String>,
}

/// Compara dois prazos em granularidade de minuto (`timestamp().div_euclid(60)`)
/// para evitar falsos diffs quando o Moodle envia `:59` e o cliente normaliza para `:00`.
fn due_at_differs(a: Option<DateTime<Utc>>, b: Option<DateTime<Utc>>) -> bool {
    match (a, b) {
        (Some(lhs), Some(rhs)) => lhs.timestamp().div_euclid(60) != rhs.timestamp().div_euclid(60),
        (None, None) => false,
        _ => true,
    }
}

/// Calcula o merge idempotente de uma tarefa existente com um item importado.
/// Retorna `None` quando não há nenhuma alteração efetiva a persistir.
fn compute_bulk_import_update(
    existing: &Task,
    incoming: &SanitizedImportItem,
) -> Option<MergedTaskUpdate> {
    let mut next_subject_id = existing.subject_id;
    let mut next_title = existing.title.clone();
    let mut next_description = existing.description.clone();
    let mut next_status = existing.status;
    let mut next_due_at = existing.due_at;
    let mut next_ext_source = existing.external_source.clone();
    let mut next_ext_id = existing.external_id.clone();
    let mut next_ext_url = existing.external_url.clone();
    let mut changed = false;

    if next_subject_id.is_none() && incoming.subject_id.is_some() {
        next_subject_id = incoming.subject_id;
        changed = true;
    }
    if next_title != incoming.title {
        next_title = incoming.title.clone();
        changed = true;
    }
    if next_description.is_none() && incoming.description.is_some() {
        next_description = incoming.description.clone();
        changed = true;
    }
    if incoming.due_at.is_some() && due_at_differs(next_due_at, incoming.due_at) {
        next_due_at = incoming.due_at;
        changed = true;
    }
    if incoming.status == TaskStatus::Done && next_status != TaskStatus::Done {
        next_status = TaskStatus::Done;
        changed = true;
    }
    if next_ext_source.is_none() && incoming.external_source.is_some() {
        next_ext_source = incoming.external_source.clone();
        changed = true;
    }
    if next_ext_id.is_none() && incoming.external_id.is_some() {
        next_ext_id = incoming.external_id.clone();
        changed = true;
    }
    if incoming.external_url.is_some() && next_ext_url != incoming.external_url {
        next_ext_url = incoming.external_url.clone();
        changed = true;
    }

    if !changed {
        return None;
    }

    Some(MergedTaskUpdate {
        subject_id: next_subject_id,
        title: next_title,
        description: next_description,
        status: next_status,
        due_at: next_due_at,
        external_source: next_ext_source,
        external_id: next_ext_id,
        external_url: next_ext_url,
    })
}

pub async fn bulk_import_tasks(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<BulkImportTasksRequest>,
) -> Result<(StatusCode, Json<BulkImportTasksResponse>), AppError> {
    if payload.items.is_empty() {
        return Err(AppError::BadRequest(
            "Selecione pelo menos uma tarefa para importar".to_string(),
        ));
    }
    if payload.items.len() > MAX_BULK_IMPORT_ITEMS {
        return Err(AppError::BadRequest(format!(
            "É possível importar no máximo {MAX_BULK_IMPORT_ITEMS} tarefas por vez"
        )));
    }

    let mut tx = state.db.begin().await?;

    // Carrega disciplinas do usuário para validar ownership em O(1) dentro da transação.
    let valid_subject_rows = sqlx::query("SELECT id FROM subjects WHERE user_id = $1")
        .bind(auth.user_id)
        .fetch_all(&mut *tx)
        .await?;
    let mut valid_subjects: HashSet<Uuid> = HashSet::with_capacity(valid_subject_rows.len());
    for row in valid_subject_rows {
        valid_subjects.insert(row.try_get("id")?);
    }

    // Carrega tarefas existentes do usuário para deduplicação e upsert idempotente no servidor.
    let select_existing_sql = format!("SELECT {TASK_SELECT_COLS} FROM tasks WHERE user_id = $1");
    let existing_rows = sqlx::query(&select_existing_sql)
        .bind(auth.user_id)
        .fetch_all(&mut *tx)
        .await?;
    let mut existing_tasks: Vec<Task> = existing_rows
        .iter()
        .map(row_to_task)
        .collect::<Result<Vec<_>, _>>()?;

    let mut created = Vec::new();
    let mut updated = Vec::new();
    let mut skipped_duplicates = 0usize;

    let insert_sql = format!(
        "INSERT INTO tasks \
            (id, user_id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost, external_source, external_id, external_url) \
         VALUES \
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) \
         RETURNING {TASK_SELECT_COLS}"
    );
    let update_sql = format!(
        "UPDATE tasks \
         SET subject_id = $3, \
             title = $4, \
             description = $5, \
             status = $6, \
             due_at = $7, \
             external_source = $8, \
             external_id = $9, \
             external_url = $10 \
         WHERE id = $1 AND user_id = $2 \
         RETURNING {TASK_SELECT_COLS}"
    );

    for item in payload.items {
        let title = item.title.trim().to_string();
        if title.is_empty() {
            return Err(AppError::BadRequest(
                "O título da tarefa não pode ficar vazio".to_string(),
            ));
        }
        validate_text_len(&title, MAX_TITLE_LEN, "O título da tarefa")?;

        let description = item
            .description
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(desc) = &description {
            validate_text_len(desc, MAX_TEXT_BODY_LEN, "A descrição da tarefa")?;
        }

        let external_source = sanitize_external_source(item.external_source)?;
        let external_id = sanitize_external_id(item.external_id)?;
        let external_url = sanitize_external_url(item.external_url)?;

        if let Some(sid) = item.subject_id {
            if !valid_subjects.contains(&sid) {
                return Err(AppError::NotFound("Disciplina não encontrada".to_string()));
            }
        }

        if let Some(aid) = item.assessment_id {
            let row =
                sqlx::query("SELECT subject_id FROM assessments WHERE id = $1 AND user_id = $2")
                    .bind(aid)
                    .bind(auth.user_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| AppError::NotFound("Avaliação não encontrada".to_string()))?;

            if let Some(sid) = item.subject_id {
                let assessment_subject_id: Uuid = row.try_get("subject_id")?;
                if assessment_subject_id != sid {
                    return Err(AppError::BadRequest(
                        "A avaliação selecionada não pertence à disciplina informada".to_string(),
                    ));
                }
            }
        }

        let title_norm = normalize_for_match(&title);

        // 1. Correspondência exata por (external_source, external_id)
        let mut matched_idx = match (&external_source, &external_id) {
            (Some(src), Some(eid)) => existing_tasks.iter().position(|ex| {
                ex.external_source.as_deref() == Some(src.as_str())
                    && ex.external_id.as_deref() == Some(eid.as_str())
            }),
            _ => None,
        };

        // 2. Fallback por título normalizado + disciplina compatível
        if matched_idx.is_none() {
            matched_idx = existing_tasks.iter().position(|ex| {
                normalize_for_match(&ex.title) == title_norm
                    && match (item.subject_id, ex.subject_id) {
                        (Some(a), Some(b)) => a == b,
                        _ => true,
                    }
            });
        }

        if let Some(idx) = matched_idx {
            if !payload.update_existing {
                skipped_duplicates += 1;
                continue;
            }

            let ex = &existing_tasks[idx];
            let incoming = SanitizedImportItem {
                subject_id: item.subject_id,
                title,
                description,
                status: item.status,
                due_at: item.due_at,
                external_source,
                external_id,
                external_url,
            };

            let Some(merged) = compute_bulk_import_update(ex, &incoming) else {
                skipped_duplicates += 1;
                continue;
            };

            let row = sqlx::query(&update_sql)
                .bind(ex.id)
                .bind(auth.user_id)
                .bind(merged.subject_id)
                .bind(&merged.title)
                .bind(&merged.description)
                .bind(task_status_to_str(merged.status))
                .bind(merged.due_at)
                .bind(&merged.external_source)
                .bind(&merged.external_id)
                .bind(&merged.external_url)
                .fetch_one(&mut *tx)
                .await?;

            let updated_task = row_to_task(&row)?;
            existing_tasks[idx] = updated_task.clone();
            updated.push(updated_task);
            continue;
        }

        let id = Uuid::new_v4();
        let effort = item.effort.clamp(1, 5) as i16;
        let manual_boost = item.manual_boost.clamp(-10, 10);

        let row = sqlx::query(&insert_sql)
            .bind(id)
            .bind(auth.user_id)
            .bind(item.subject_id)
            .bind(item.assessment_id)
            .bind(&title)
            .bind(&description)
            .bind(task_kind_to_str(item.kind))
            .bind(task_status_to_str(item.status))
            .bind(item.due_at)
            .bind(effort)
            .bind(manual_boost)
            .bind(&external_source)
            .bind(&external_id)
            .bind(&external_url)
            .fetch_one(&mut *tx)
            .await?;

        let inserted = row_to_task(&row)?;
        existing_tasks.push(inserted.clone());
        created.push(inserted);
    }

    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(BulkImportTasksResponse {
            created,
            updated,
            skipped_duplicates,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use shared::models::TaskKind;

    fn utc(year: i32, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(year, month, day, hour, min, sec)
            .single()
            .expect("valid UTC datetime")
    }

    fn sample_task(subject_id: Option<Uuid>, due_at: Option<DateTime<Utc>>) -> Task {
        Task {
            id: Uuid::new_v4(),
            subject_id,
            assessment_id: None,
            title: "Entrega AC1 - Algoritmos".to_string(),
            description: Some("Enunciado inicial".to_string()),
            kind: TaskKind::Delivery,
            status: TaskStatus::Todo,
            due_at,
            effort: 3,
            manual_boost: 0,
            external_source: Some("moodle".to_string()),
            external_id: Some("assign-42".to_string()),
            external_url: Some("https://moodle.example.edu/mod/assign/view.php?id=42".to_string()),
        }
    }

    fn incoming_from_task(task: &Task) -> SanitizedImportItem {
        SanitizedImportItem {
            subject_id: task.subject_id,
            title: task.title.clone(),
            description: task.description.clone(),
            status: task.status,
            due_at: task.due_at,
            external_source: task.external_source.clone(),
            external_id: task.external_id.clone(),
            external_url: task.external_url.clone(),
        }
    }

    #[test]
    fn due_at_differs_ignores_subminute_seconds_and_detects_minute_changes() {
        let m_00 = utc(2026, 12, 20, 23, 59, 0);
        let m_59 = utc(2026, 12, 20, 23, 59, 59);
        let m_30 = utc(2026, 12, 20, 23, 59, 30);
        let prev_min = utc(2026, 12, 20, 23, 58, 59);
        let next_min = utc(2026, 12, 21, 0, 0, 0);

        assert!(!due_at_differs(None, None));
        assert!(due_at_differs(None, Some(m_00)));
        assert!(due_at_differs(Some(m_00), None));

        // Mesmo minuto: :59 vs :00 nunca dispara diff falso
        assert!(!due_at_differs(Some(m_59), Some(m_00)));
        assert!(!due_at_differs(Some(m_00), Some(m_59)));
        assert!(!due_at_differs(Some(m_00), Some(m_30)));
        assert!(!due_at_differs(Some(m_59), Some(m_59)));

        // Fronteiras entre minutos adjacentes devem disparar diff
        assert!(due_at_differs(Some(prev_min), Some(m_00)));
        assert!(due_at_differs(Some(m_59), Some(next_min)));

        // Garante comportamento correto de div_euclid(60) também em timestamps negativos
        let pre_epoch_00 = DateTime::<Utc>::from_timestamp(-60, 0).expect("valid timestamp");
        let pre_epoch_59 = DateTime::<Utc>::from_timestamp(-1, 0).expect("valid timestamp");
        let pre_epoch_prev = DateTime::<Utc>::from_timestamp(-61, 0).expect("valid timestamp");
        assert!(!due_at_differs(Some(pre_epoch_00), Some(pre_epoch_59)));
        assert!(due_at_differs(Some(pre_epoch_prev), Some(pre_epoch_00)));
    }

    #[test]
    fn compute_update_returns_none_for_idempotent_or_same_minute_item() {
        let subject_id = Some(Uuid::new_v4());
        let existing = sample_task(subject_id, Some(utc(2026, 12, 20, 23, 59, 59)));

        // Exatamente igual -> no-op
        let exact = incoming_from_task(&existing);
        assert_eq!(compute_bulk_import_update(&existing, &exact), None);

        // Mesmo minuto (:59 existente vs :00 recebido) -> no-op
        let mut rounded = incoming_from_task(&existing);
        rounded.due_at = Some(utc(2026, 12, 20, 23, 59, 0));
        assert_eq!(compute_bulk_import_update(&existing, &rounded), None);

        // Direção oposta (:00 existente vs :59 recebido) -> no-op
        let mut existing_zero = existing.clone();
        existing_zero.due_at = Some(utc(2026, 12, 20, 23, 59, 0));
        let mut incoming_59 = incoming_from_task(&existing_zero);
        incoming_59.due_at = Some(utc(2026, 12, 20, 23, 59, 59));
        assert_eq!(
            compute_bulk_import_update(&existing_zero, &incoming_59),
            None
        );
    }

    #[test]
    fn compute_update_fills_missing_due_at_and_updates_changed_due_at() {
        let subject_id = Some(Uuid::new_v4());
        let new_due = utc(2026, 12, 22, 23, 59, 0);

        // Preenche due_at ausente (None -> Some)
        let existing_missing = sample_task(subject_id, None);
        let mut incoming = incoming_from_task(&existing_missing);
        incoming.due_at = Some(new_due);

        let filled = compute_bulk_import_update(&existing_missing, &incoming)
            .expect("should fill missing due_at");
        assert_eq!(filled.due_at, Some(new_due));
        assert_eq!(filled.status, TaskStatus::Todo);

        // Atualiza due_at alterado em >= 1 minuto (Some(old) -> Some(new))
        let existing_old = sample_task(subject_id, Some(utc(2026, 12, 22, 23, 58, 59)));
        let updated = compute_bulk_import_update(&existing_old, &incoming)
            .expect("should update changed due_at");
        assert_eq!(updated.due_at, Some(new_due));
    }

    #[test]
    fn compute_update_preserves_existing_due_at_when_incoming_is_none() {
        let subject_id = Some(Uuid::new_v4());
        let original_due = utc(2026, 12, 25, 18, 0, 0);
        let existing = sample_task(subject_id, Some(original_due));

        // Incoming sem prazo e sem outras mudanças -> no-op (não apaga prazo)
        let mut incoming = incoming_from_task(&existing);
        incoming.due_at = None;
        assert_eq!(compute_bulk_import_update(&existing, &incoming), None);

        // Mesmo quando outro campo muda, o due_at existente permanece intacto
        incoming.status = TaskStatus::Done;
        let merged = compute_bulk_import_update(&existing, &incoming)
            .expect("status promotion should trigger update");
        assert_eq!(merged.status, TaskStatus::Done);
        assert_eq!(merged.due_at, Some(original_due));
    }

    #[test]
    fn compute_update_promotes_to_done_without_regressing_status() {
        let subject_id = Some(Uuid::new_v4());
        let due = Some(utc(2026, 12, 20, 23, 59, 0));

        // Todo -> Done
        let todo_task = sample_task(subject_id, due);
        let mut incoming_done = incoming_from_task(&todo_task);
        incoming_done.status = TaskStatus::Done;
        let promoted_from_todo = compute_bulk_import_update(&todo_task, &incoming_done)
            .expect("Todo -> Done must update");
        assert_eq!(promoted_from_todo.status, TaskStatus::Done);

        // InProgress -> Done
        let mut in_progress_task = sample_task(subject_id, due);
        in_progress_task.status = TaskStatus::InProgress;
        let promoted_from_in_progress =
            compute_bulk_import_update(&in_progress_task, &incoming_done)
                .expect("InProgress -> Done must update");
        assert_eq!(promoted_from_in_progress.status, TaskStatus::Done);

        // Done não regride para Todo nem para InProgress
        let mut done_task = sample_task(subject_id, due);
        done_task.status = TaskStatus::Done;
        let mut incoming_todo = incoming_from_task(&done_task);
        incoming_todo.status = TaskStatus::Todo;
        assert_eq!(compute_bulk_import_update(&done_task, &incoming_todo), None);

        let mut incoming_in_progress = incoming_from_task(&done_task);
        incoming_in_progress.status = TaskStatus::InProgress;
        assert_eq!(
            compute_bulk_import_update(&done_task, &incoming_in_progress),
            None
        );

        // InProgress não regride para Todo
        let mut incoming_todo_for_ip = incoming_from_task(&in_progress_task);
        incoming_todo_for_ip.status = TaskStatus::Todo;
        assert_eq!(
            compute_bulk_import_update(&in_progress_task, &incoming_todo_for_ip),
            None
        );
    }

    #[test]
    fn compute_update_backfills_missing_metadata_without_overwriting_existing() {
        let existing_legacy = Task {
            id: Uuid::new_v4(),
            subject_id: None,
            assessment_id: None,
            title: "Lista 01".to_string(),
            description: None,
            kind: TaskKind::Delivery,
            status: TaskStatus::Todo,
            due_at: None,
            effort: 2,
            manual_boost: 0,
            external_source: None,
            external_id: None,
            external_url: None,
        };

        let subject_a = Uuid::new_v4();
        let incoming = SanitizedImportItem {
            subject_id: Some(subject_a),
            title: "Lista 01 - Atualizada".to_string(),
            description: Some("Resolver exercícios 1 a 5".to_string()),
            status: TaskStatus::Todo,
            due_at: Some(utc(2026, 12, 28, 23, 59, 0)),
            external_source: Some("moodle".to_string()),
            external_id: Some("assign-99".to_string()),
            external_url: Some("https://moodle.example.edu/mod/assign/view.php?id=99".to_string()),
        };

        let backfilled = compute_bulk_import_update(&existing_legacy, &incoming)
            .expect("should backfill all missing fields");
        assert_eq!(backfilled.subject_id, Some(subject_a));
        assert_eq!(backfilled.title, "Lista 01 - Atualizada");
        assert_eq!(
            backfilled.description.as_deref(),
            Some("Resolver exercícios 1 a 5")
        );
        assert_eq!(backfilled.due_at, incoming.due_at);
        assert_eq!(backfilled.external_source.as_deref(), Some("moodle"));
        assert_eq!(backfilled.external_id.as_deref(), Some("assign-99"));
        assert_eq!(
            backfilled.external_url.as_deref(),
            Some("https://moodle.example.edu/mod/assign/view.php?id=99")
        );

        // Campos já preenchidos (subject_id, description, external_source, external_id)
        // não são sobrescritos; external_url pode ser atualizado quando informado e preservado se None.
        let subject_b = Uuid::new_v4();
        let existing_populated = sample_task(Some(subject_a), Some(utc(2026, 12, 28, 23, 59, 0)));
        let incoming_different_meta = SanitizedImportItem {
            subject_id: Some(subject_b),
            title: existing_populated.title.clone(),
            description: Some("Outra descrição que não deve sobrescrever".to_string()),
            status: TaskStatus::Todo,
            due_at: existing_populated.due_at,
            external_source: Some("canvas".to_string()),
            external_id: Some("other-id".to_string()),
            external_url: None,
        };
        assert_eq!(
            compute_bulk_import_update(&existing_populated, &incoming_different_meta),
            None
        );

        // external_url alterado atualiza preservando demais metadados
        let mut incoming_new_url = incoming_different_meta;
        incoming_new_url.external_url =
            Some("https://moodle.example.edu/mod/assign/view.php?id=42&action=view".to_string());
        let url_updated = compute_bulk_import_update(&existing_populated, &incoming_new_url)
            .expect("changed external_url should update");
        assert_eq!(url_updated.subject_id, Some(subject_a));
        assert_eq!(url_updated.description, existing_populated.description);
        assert_eq!(
            url_updated.external_source,
            existing_populated.external_source
        );
        assert_eq!(url_updated.external_id, existing_populated.external_id);
        assert_eq!(url_updated.external_url, incoming_new_url.external_url);
    }

    #[test]
    fn bulk_import_limit_constant_remains_100() {
        assert_eq!(MAX_BULK_IMPORT_ITEMS, 100);
    }
}
