use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::grades::SubjectGradeSummary;
use crate::models::{AssessmentKind, Semester, Subject, TaskKind, TaskStatus};
use crate::presets::GradingPreset;
use crate::priority::PrioritizedTask;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub display_name: Option<String>,
    pub device_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
    pub device_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: Uuid,
    pub email: String,
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuthResponse {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub user: UserInfo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateSemesterRequest {
    pub name: String,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateSubjectRequest {
    pub semester_id: Uuid,
    pub name: String,
    pub code: Option<String>,
    pub passing_grade: f64,
    pub color_hex: Option<String>,
    pub preset: Option<GradingPreset>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateAssessmentRequest {
    pub subject_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub kind: AssessmentKind,
    pub weight: f64,
    pub max_score: f64,
    pub score: Option<f64>,
    pub due_date: Option<NaiveDate>,
    pub notes: Option<String>,
    pub sort_order: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateAssessmentScoreRequest {
    pub score: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateTaskRequest {
    pub subject_id: Option<Uuid>,
    pub assessment_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    pub kind: TaskKind,
    pub status: TaskStatus,
    pub due_at: Option<DateTime<Utc>>,
    pub effort: u8,
    pub manual_boost: i16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubjectDashboardItem {
    pub subject: Subject,
    pub grade_summary: SubjectGradeSummary,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TodayDashboardResponse {
    pub generated_at: DateTime<Utc>,
    pub active_semester: Option<Semester>,
    pub prioritized_tasks: Vec<PrioritizedTask>,
    pub subjects: Vec<SubjectDashboardItem>,
}
