use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use shared::dto::{CreateSubjectRequest, SubjectDashboardItem, UpdateSubjectRequest};
use shared::grades::calculate_subject_grades;
use shared::models::{Assessment, Subject};
use shared::presets::build_preset_assessments;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::AppError;
use crate::routes::{assessment_kind_to_str, row_to_assessment, row_to_subject};
use crate::security::{
    sanitize_optional_hex_color, validate_text_len, MAX_CODE_LEN, MAX_NAME_LEN,
};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct SubjectQuery {
    pub semester_id: Option<Uuid>,
}

fn validate_passing_grade(grade: f64) -> Result<(), AppError> {
    if !(0.0..=10.0).contains(&grade) || !grade.is_finite() {
        return Err(AppError::BadRequest(
            "A média de aprovação deve estar entre 0,0 e 10,0".to_string(),
        ));
    }
    Ok(())
}

pub async fn list_subjects(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<SubjectQuery>,
) -> Result<Json<Vec<SubjectDashboardItem>>, AppError> {
    let subject_rows = sqlx::query(
        r#"
        SELECT id, semester_id, name, code, passing_grade, color_hex
        FROM subjects
        WHERE user_id = $1
          AND ($2::uuid IS NULL OR semester_id = $2)
        ORDER BY created_at ASC
        "#,
    )
    .bind(auth.user_id)
    .bind(query.semester_id)
    .fetch_all(&state.db)
    .await?;

    let subjects = subject_rows
        .iter()
        .map(row_to_subject)
        .collect::<Result<Vec<Subject>, _>>()?;

    if subjects.is_empty() {
        return Ok(Json(Vec::new()));
    }

    let subject_ids: Vec<Uuid> = subjects.iter().map(|s| s.id).collect();
    let assessment_rows = sqlx::query(
        r#"
        SELECT id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order
        FROM assessments
        WHERE user_id = $1
          AND subject_id = ANY($2)
        ORDER BY sort_order ASC, name ASC
        "#,
    )
    .bind(auth.user_id)
    .bind(&subject_ids)
    .fetch_all(&state.db)
    .await?;

    let mut by_subject: HashMap<Uuid, Vec<Assessment>> = HashMap::new();
    for row in &assessment_rows {
        let assessment = row_to_assessment(row)?;
        by_subject
            .entry(assessment.subject_id)
            .or_default()
            .push(assessment);
    }

    let items = subjects
        .into_iter()
        .map(|subject| {
            let assessments = by_subject.get(&subject.id).map(Vec::as_slice).unwrap_or(&[]);
            let grade_summary = calculate_subject_grades(assessments, subject.passing_grade);
            SubjectDashboardItem {
                subject,
                grade_summary,
            }
        })
        .collect();

    Ok(Json(items))
}

pub async fn create_subject(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSubjectRequest>,
) -> Result<(StatusCode, Json<SubjectDashboardItem>), AppError> {
    let name = payload.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest(
            "O nome da disciplina não pode ficar vazio".to_string(),
        ));
    }
    validate_text_len(&name, MAX_NAME_LEN, "O nome da disciplina")?;
    validate_passing_grade(payload.passing_grade)?;

    let subject_id = Uuid::new_v4();
    let code = payload
        .code
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(c) = &code {
        validate_text_len(c, MAX_CODE_LEN, "O código da disciplina")?;
    }
    let color_hex = sanitize_optional_hex_color(payload.color_hex)?;

    let mut tx = state.db.begin().await?;

    let semester_exists =
        sqlx::query("SELECT 1 FROM semesters WHERE id = $1 AND user_id = $2")
            .bind(payload.semester_id)
            .bind(auth.user_id)
            .fetch_optional(&mut *tx)
            .await?;

    if semester_exists.is_none() {
        return Err(AppError::NotFound("Semestre não encontrado".to_string()));
    }

    let subject_row = sqlx::query(
        r#"
        INSERT INTO subjects (id, user_id, semester_id, name, code, passing_grade, color_hex)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id, semester_id, name, code, passing_grade, color_hex
        "#,
    )
    .bind(subject_id)
    .bind(auth.user_id)
    .bind(payload.semester_id)
    .bind(&name)
    .bind(&code)
    .bind(payload.passing_grade)
    .bind(&color_hex)
    .fetch_one(&mut *tx)
    .await?;

    let subject = row_to_subject(&subject_row)?;
    let assessments = match payload.preset {
        Some(preset) => build_preset_assessments(subject_id, preset),
        None => Vec::new(),
    };

    for assessment in &assessments {
        sqlx::query(
            r#"
            INSERT INTO assessments
                (id, user_id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order)
            VALUES
                ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            "#,
        )
        .bind(assessment.id)
        .bind(auth.user_id)
        .bind(assessment.subject_id)
        .bind(assessment.parent_id)
        .bind(&assessment.name)
        .bind(assessment_kind_to_str(assessment.kind))
        .bind(assessment.weight)
        .bind(assessment.max_score)
        .bind(assessment.score)
        .bind(assessment.due_date)
        .bind(&assessment.notes)
        .bind(assessment.sort_order)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    let grade_summary = calculate_subject_grades(&assessments, subject.passing_grade);
    Ok((
        StatusCode::CREATED,
        Json(SubjectDashboardItem {
            subject,
            grade_summary,
        }),
    ))
}

pub async fn update_subject(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateSubjectRequest>,
) -> Result<Json<SubjectDashboardItem>, AppError> {
    let existing_row = sqlx::query(
        r#"
        SELECT id, semester_id, name, code, passing_grade, color_hex
        FROM subjects
        WHERE id = $1 AND user_id = $2
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Disciplina não encontrada".to_string()))?;

    let mut subject = row_to_subject(&existing_row)?;

    if let Some(name) = payload.name {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest(
                "O nome da disciplina não pode ficar vazio".to_string(),
            ));
        }
        validate_text_len(&trimmed, MAX_NAME_LEN, "O nome da disciplina")?;
        subject.name = trimmed;
    }
    if let Some(code) = payload.code {
        let cleaned = code.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if let Some(c) = &cleaned {
            validate_text_len(c, MAX_CODE_LEN, "O código da disciplina")?;
        }
        subject.code = cleaned;
    }
    if let Some(passing_grade) = payload.passing_grade {
        validate_passing_grade(passing_grade)?;
        subject.passing_grade = passing_grade;
    }
    if let Some(color_hex) = payload.color_hex {
        subject.color_hex = sanitize_optional_hex_color(color_hex)?;
    }

    let updated_row = sqlx::query(
        r#"
        UPDATE subjects
        SET name = $3, code = $4, passing_grade = $5, color_hex = $6
        WHERE id = $1 AND user_id = $2
        RETURNING id, semester_id, name, code, passing_grade, color_hex
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&subject.name)
    .bind(&subject.code)
    .bind(subject.passing_grade)
    .bind(&subject.color_hex)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Disciplina não encontrada".to_string()))?;

    let updated_subject = row_to_subject(&updated_row)?;
    let assessment_rows = sqlx::query(
        r#"
        SELECT id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order
        FROM assessments
        WHERE subject_id = $1 AND user_id = $2
        ORDER BY sort_order ASC, name ASC
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let assessments = assessment_rows
        .iter()
        .map(row_to_assessment)
        .collect::<Result<Vec<_>, _>>()?;
    let grade_summary = calculate_subject_grades(&assessments, updated_subject.passing_grade);

    Ok(Json(SubjectDashboardItem {
        subject: updated_subject,
        grade_summary,
    }))
}

pub async fn delete_subject(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let result = sqlx::query("DELETE FROM subjects WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(&state.db)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Disciplina não encontrada".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}
