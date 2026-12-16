pub mod assessments;
pub mod semesters;
pub mod subjects;
pub mod tasks;
pub mod today;

use axum::http::header::{
    CACHE_CONTROL, REFERRER_POLICY, STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS,
    X_FRAME_OPTIONS,
};
use axum::http::{HeaderValue, Request};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use shared::models::{Assessment, AssessmentKind, Semester, Subject, Task, TaskKind, TaskStatus};
use sqlx::postgres::PgRow;
use sqlx::Row;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;

use crate::auth;
use crate::error::AppError;
use crate::state::AppState;

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/auth/register", post(auth::register))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route("/api/v1/auth/me", get(auth::me))
        .route("/api/v1/auth/sessions", get(auth::list_sessions))
        .route("/api/v1/auth/sessions/{id}", delete(auth::revoke_session))
        .route(
            "/api/v1/semesters",
            get(semesters::list_semesters).post(semesters::create_semester),
        )
        .route(
            "/api/v1/semesters/{id}",
            patch(semesters::update_semester).delete(semesters::delete_semester),
        )
        .route(
            "/api/v1/subjects",
            get(subjects::list_subjects).post(subjects::create_subject),
        )
        .route(
            "/api/v1/subjects/{id}",
            patch(subjects::update_subject).delete(subjects::delete_subject),
        )
        .route(
            "/api/v1/subjects/{subject_id}/assessments",
            get(assessments::list_subject_assessments),
        )
        .route("/api/v1/assessments", post(assessments::create_assessment))
        .route(
            "/api/v1/assessments/{id}/score",
            patch(assessments::update_assessment_score),
        )
        .route(
            "/api/v1/assessments/{id}",
            patch(assessments::update_assessment).delete(assessments::delete_assessment),
        )
        .route(
            "/api/v1/tasks",
            get(tasks::list_tasks).post(tasks::create_task),
        )
        .route("/api/v1/tasks/import", post(tasks::bulk_import_tasks))
        .route(
            "/api/v1/tasks/{id}",
            patch(tasks::update_task).delete(tasks::delete_task),
        )
        .route("/api/v1/today", get(today::get_today_dashboard))
        .layer(middleware::from_fn(security_headers))
        .layer(RequestBodyLimitLayer::new(256 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn security_headers(req: Request<axum::body::Body>, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=31536000; includeSubDomains"),
    );
    res
}

pub(crate) fn assessment_kind_to_str(kind: AssessmentKind) -> &'static str {
    match kind {
        AssessmentKind::Group => "group",
        AssessmentKind::Delivery => "delivery",
        AssessmentKind::Quiz => "quiz",
        AssessmentKind::Exam => "exam",
        AssessmentKind::Project => "project",
        AssessmentKind::Other => "other",
    }
}

pub(crate) fn str_to_assessment_kind(raw: &str) -> Result<AssessmentKind, AppError> {
    match raw {
        "group" => Ok(AssessmentKind::Group),
        "delivery" => Ok(AssessmentKind::Delivery),
        "quiz" => Ok(AssessmentKind::Quiz),
        "exam" => Ok(AssessmentKind::Exam),
        "project" => Ok(AssessmentKind::Project),
        "other" => Ok(AssessmentKind::Other),
        other => Err(AppError::Internal(format!(
            "unexpected assessment kind in db: {other}"
        ))),
    }
}

pub(crate) fn task_kind_to_str(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Exam => "exam",
        TaskKind::Project => "project",
        TaskKind::Delivery => "delivery",
        TaskKind::Study => "study",
        TaskKind::Other => "other",
    }
}

pub(crate) fn str_to_task_kind(raw: &str) -> Result<TaskKind, AppError> {
    match raw {
        "exam" => Ok(TaskKind::Exam),
        "project" => Ok(TaskKind::Project),
        "delivery" => Ok(TaskKind::Delivery),
        "study" => Ok(TaskKind::Study),
        "other" => Ok(TaskKind::Other),
        other => Err(AppError::Internal(format!(
            "unexpected task kind in db: {other}"
        ))),
    }
}

pub(crate) fn task_status_to_str(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Todo => "todo",
        TaskStatus::InProgress => "in_progress",
        TaskStatus::Done => "done",
    }
}

pub(crate) fn str_to_task_status(raw: &str) -> Result<TaskStatus, AppError> {
    match raw {
        "todo" => Ok(TaskStatus::Todo),
        "in_progress" => Ok(TaskStatus::InProgress),
        "done" => Ok(TaskStatus::Done),
        other => Err(AppError::BadRequest(format!(
            "Status de tarefa inválido: {other}"
        ))),
    }
}

pub(crate) fn row_to_semester(row: &PgRow) -> Result<Semester, AppError> {
    Ok(Semester {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        starts_on: row.try_get("starts_on")?,
        ends_on: row.try_get("ends_on")?,
        is_active: row.try_get("is_active")?,
    })
}

pub(crate) fn row_to_subject(row: &PgRow) -> Result<Subject, AppError> {
    Ok(Subject {
        id: row.try_get("id")?,
        semester_id: row.try_get("semester_id")?,
        name: row.try_get("name")?,
        code: row.try_get("code")?,
        passing_grade: row.try_get("passing_grade")?,
        color_hex: row.try_get("color_hex")?,
    })
}

pub(crate) fn row_to_assessment(row: &PgRow) -> Result<Assessment, AppError> {
    let kind_raw: String = row.try_get("kind")?;
    Ok(Assessment {
        id: row.try_get("id")?,
        subject_id: row.try_get("subject_id")?,
        parent_id: row.try_get("parent_id")?,
        name: row.try_get("name")?,
        kind: str_to_assessment_kind(&kind_raw)?,
        weight: row.try_get("weight")?,
        max_score: row.try_get("max_score")?,
        score: row.try_get("score")?,
        due_date: row.try_get("due_date")?,
        notes: row.try_get("notes")?,
        sort_order: row.try_get("sort_order")?,
    })
}

pub(crate) fn row_to_task(row: &PgRow) -> Result<Task, AppError> {
    let kind_raw: String = row.try_get("kind")?;
    let status_raw: String = row.try_get("status")?;
    let effort_i16: i16 = row.try_get("effort")?;
    Ok(Task {
        id: row.try_get("id")?,
        subject_id: row.try_get("subject_id")?,
        assessment_id: row.try_get("assessment_id")?,
        title: row.try_get("title")?,
        description: row.try_get("description")?,
        kind: str_to_task_kind(&kind_raw)?,
        status: str_to_task_status(&status_raw)?,
        due_at: row.try_get("due_at")?,
        effort: effort_i16.clamp(1, 5) as u8,
        manual_boost: row.try_get("manual_boost")?,
        external_source: row.try_get("external_source")?,
        external_id: row.try_get("external_id")?,
        external_url: row.try_get("external_url")?,
    })
}
