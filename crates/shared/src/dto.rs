use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::grades::SubjectGradeSummary;
use crate::models::{
    Assessment, AssessmentKind, Semester, Subject, Task, TaskKind, TaskStatus,
    DEFAULT_PASSING_GRADE,
};
use crate::presets::GradingPreset;
use crate::priority::PrioritizedTask;

fn default_passing_grade() -> f64 {
    DEFAULT_PASSING_GRADE
}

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
pub struct SessionInfo {
    pub id: Uuid,
    pub device_name: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub is_current: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateSemesterRequest {
    pub name: String,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateSemesterRequest {
    pub name: Option<String>,
    pub starts_on: Option<Option<NaiveDate>>,
    pub ends_on: Option<Option<NaiveDate>>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateSubjectRequest {
    pub semester_id: Uuid,
    pub name: String,
    pub code: Option<String>,
    #[serde(default = "default_passing_grade")]
    pub passing_grade: f64,
    pub color_hex: Option<String>,
    pub preset: Option<GradingPreset>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateSubjectRequest {
    pub name: Option<String>,
    pub code: Option<Option<String>>,
    pub passing_grade: Option<f64>,
    pub color_hex: Option<Option<String>>,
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
pub struct UpdateAssessmentRequest {
    pub name: Option<String>,
    pub kind: Option<AssessmentKind>,
    pub weight: Option<f64>,
    pub max_score: Option<f64>,
    pub score: Option<Option<f64>>,
    pub due_date: Option<Option<NaiveDate>>,
    pub notes: Option<Option<String>>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateAssessmentScoreRequest {
    pub score: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubjectAssessmentsResponse {
    pub subject: Subject,
    pub assessments: Vec<Assessment>,
    pub grade_summary: SubjectGradeSummary,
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
pub struct UpdateTaskRequest {
    pub subject_id: Option<Option<Uuid>>,
    pub assessment_id: Option<Option<Uuid>>,
    pub title: Option<String>,
    pub description: Option<Option<String>>,
    pub kind: Option<TaskKind>,
    pub status: Option<TaskStatus>,
    pub due_at: Option<Option<DateTime<Utc>>>,
    pub effort: Option<u8>,
    pub manual_boost: Option<i16>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulkImportTasksRequest {
    pub items: Vec<CreateTaskRequest>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulkImportTasksResponse {
    pub created: Vec<Task>,
    pub skipped_duplicates: usize,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: String,
}
