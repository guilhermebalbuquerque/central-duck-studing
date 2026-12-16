use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use shared::dto::{
    CreateAssessmentRequest, SubjectAssessmentsResponse, UpdateAssessmentRequest,
    UpdateAssessmentScoreRequest,
};
use shared::grades::{calculate_subject_grades, SubjectGradeSummary};
use shared::models::Assessment;
use sqlx::Row;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::AppError;
use crate::routes::{assessment_kind_to_str, row_to_assessment, row_to_subject};
use crate::security::{validate_text_len, MAX_NAME_LEN, MAX_TEXT_BODY_LEN};
use crate::state::AppState;

fn validate_assessment_numbers(
    weight: f64,
    max_score: f64,
    score: Option<f64>,
) -> Result<(), AppError> {
    if weight < 0.0 || !weight.is_finite() {
        return Err(AppError::BadRequest(
            "O peso da avaliação deve ser maior ou igual a zero".to_string(),
        ));
    }
    if max_score <= 0.0 || !max_score.is_finite() {
        return Err(AppError::BadRequest(
            "A nota máxima deve ser maior que zero".to_string(),
        ));
    }
    if let Some(val) = score {
        if val < 0.0 || val > max_score || !val.is_finite() {
            return Err(AppError::BadRequest(format!(
                "A nota deve estar entre 0,0 e {max_score:.1}"
            )));
        }
    }
    Ok(())
}

pub async fn list_subject_assessments(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(subject_id): Path<Uuid>,
) -> Result<Json<SubjectAssessmentsResponse>, AppError> {
    let subject_row = sqlx::query(
        r#"
        SELECT id, semester_id, name, code, passing_grade, color_hex
        FROM subjects
        WHERE id = $1 AND user_id = $2
        "#,
    )
    .bind(subject_id)
    .bind(auth.user_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Disciplina não encontrada".to_string()))?;

    let subject = row_to_subject(&subject_row)?;
    let rows = sqlx::query(
        r#"
        SELECT id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order
        FROM assessments
        WHERE subject_id = $1 AND user_id = $2
        ORDER BY sort_order ASC, name ASC
        "#,
    )
    .bind(subject_id)
    .bind(auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let assessments = rows
        .iter()
        .map(row_to_assessment)
        .collect::<Result<Vec<_>, _>>()?;
    let grade_summary = calculate_subject_grades(&assessments, subject.passing_grade);

    Ok(Json(SubjectAssessmentsResponse {
        subject,
        assessments,
        grade_summary,
    }))
}

pub async fn create_assessment(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateAssessmentRequest>,
) -> Result<(StatusCode, Json<Assessment>), AppError> {
    let name = payload.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest(
            "O nome da avaliação não pode ficar vazio".to_string(),
        ));
    }
    validate_text_len(&name, MAX_NAME_LEN, "O nome da avaliação")?;
    validate_assessment_numbers(payload.weight, payload.max_score, payload.score)?;

    let subject_exists =
        sqlx::query("SELECT 1 FROM subjects WHERE id = $1 AND user_id = $2")
            .bind(payload.subject_id)
            .bind(auth.user_id)
            .fetch_optional(&state.db)
            .await?;
    if subject_exists.is_none() {
        return Err(AppError::NotFound("Disciplina não encontrada".to_string()));
    }

    if let Some(parent_id) = payload.parent_id {
        let parent_exists = sqlx::query(
            "SELECT 1 FROM assessments WHERE id = $1 AND subject_id = $2 AND user_id = $3",
        )
        .bind(parent_id)
        .bind(payload.subject_id)
        .bind(auth.user_id)
        .fetch_optional(&state.db)
        .await?;
        if parent_exists.is_none() {
            return Err(AppError::BadRequest(
                "Avaliação pai não encontrada nesta disciplina".to_string(),
            ));
        }
    }

    let id = Uuid::new_v4();
    let notes = payload
        .notes
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(n) = &notes {
        validate_text_len(n, MAX_TEXT_BODY_LEN, "As observações da avaliação")?;
    }

    let row = sqlx::query(
        r#"
        INSERT INTO assessments
            (id, user_id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order)
        VALUES
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        RETURNING id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(payload.subject_id)
    .bind(payload.parent_id)
    .bind(&name)
    .bind(assessment_kind_to_str(payload.kind))
    .bind(payload.weight)
    .bind(payload.max_score)
    .bind(payload.score)
    .bind(payload.due_date)
    .bind(&notes)
    .bind(payload.sort_order)
    .fetch_one(&state.db)
    .await?;

    Ok((StatusCode::CREATED, Json(row_to_assessment(&row)?)))
}

pub async fn update_assessment_score(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateAssessmentScoreRequest>,
) -> Result<Json<SubjectGradeSummary>, AppError> {
    let existing_row = sqlx::query(
        r#"
        SELECT id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order
        FROM assessments
        WHERE id = $1 AND user_id = $2
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Avaliação não encontrada".to_string()))?;

    let existing = row_to_assessment(&existing_row)?;
    validate_assessment_numbers(existing.weight, existing.max_score, payload.score)?;

    sqlx::query("UPDATE assessments SET score = $3 WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .bind(payload.score)
        .execute(&state.db)
        .await?;

    let passing_row =
        sqlx::query("SELECT passing_grade FROM subjects WHERE id = $1 AND user_id = $2")
            .bind(existing.subject_id)
            .bind(auth.user_id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Disciplina não encontrada".to_string()))?;
    let passing_grade: f64 = passing_row.try_get("passing_grade")?;

    let rows = sqlx::query(
        r#"
        SELECT id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order
        FROM assessments
        WHERE subject_id = $1 AND user_id = $2
        ORDER BY sort_order ASC, name ASC
        "#,
    )
    .bind(existing.subject_id)
    .bind(auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let assessments = rows
        .iter()
        .map(row_to_assessment)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Json(calculate_subject_grades(&assessments, passing_grade)))
}

pub async fn update_assessment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateAssessmentRequest>,
) -> Result<Json<Assessment>, AppError> {
    let existing_row = sqlx::query(
        r#"
        SELECT id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order
        FROM assessments
        WHERE id = $1 AND user_id = $2
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Avaliação não encontrada".to_string()))?;

    let mut assessment = row_to_assessment(&existing_row)?;

    if let Some(name) = payload.name {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest(
                "O nome da avaliação não pode ficar vazio".to_string(),
            ));
        }
        validate_text_len(&trimmed, MAX_NAME_LEN, "O nome da avaliação")?;
        assessment.name = trimmed;
    }
    if let Some(kind) = payload.kind {
        assessment.kind = kind;
    }
    if let Some(weight) = payload.weight {
        assessment.weight = weight;
    }
    if let Some(max_score) = payload.max_score {
        assessment.max_score = max_score;
    }
    if let Some(score) = payload.score {
        assessment.score = score;
    }
    if let Some(due_date) = payload.due_date {
        assessment.due_date = due_date;
    }
    if let Some(notes) = payload.notes {
        let cleaned = notes.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if let Some(n) = &cleaned {
            validate_text_len(n, MAX_TEXT_BODY_LEN, "As observações da avaliação")?;
        }
        assessment.notes = cleaned;
    }
    if let Some(sort_order) = payload.sort_order {
        assessment.sort_order = sort_order;
    }

    validate_assessment_numbers(assessment.weight, assessment.max_score, assessment.score)?;

    let updated = sqlx::query(
        r#"
        UPDATE assessments
        SET name = $3,
            kind = $4,
            weight = $5,
            max_score = $6,
            score = $7,
            due_date = $8,
            notes = $9,
            sort_order = $10
        WHERE id = $1 AND user_id = $2
        RETURNING id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&assessment.name)
    .bind(assessment_kind_to_str(assessment.kind))
    .bind(assessment.weight)
    .bind(assessment.max_score)
    .bind(assessment.score)
    .bind(assessment.due_date)
    .bind(&assessment.notes)
    .bind(assessment.sort_order)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Avaliação não encontrada".to_string()))?;

    Ok(Json(row_to_assessment(&updated)?))
}

pub async fn delete_assessment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let result = sqlx::query("DELETE FROM assessments WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(&state.db)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Avaliação não encontrada".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}
