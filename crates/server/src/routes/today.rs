use std::collections::HashMap;

use axum::extract::State;
use axum::Json;
use chrono::Utc;
use shared::dto::{SubjectDashboardItem, TodayDashboardResponse};
use shared::grades::{calculate_subject_grades, GradeStatus};
use shared::models::{Assessment, Subject, Task};
use shared::priority::{rank_tasks, PriorityContext};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::AppError;
use crate::routes::{row_to_assessment, row_to_semester, row_to_subject, row_to_task};
use crate::state::AppState;

pub async fn get_today_dashboard(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<TodayDashboardResponse>, AppError> {
    let semester_row = sqlx::query(
        r#"
        SELECT id, name, starts_on, ends_on, is_active
        FROM semesters
        WHERE user_id = $1
        ORDER BY is_active DESC, starts_on DESC NULLS LAST, created_at DESC
        LIMIT 1
        "#,
    )
    .bind(auth.user_id)
    .fetch_optional(&state.db)
    .await?;

    let active_semester = semester_row.as_ref().map(row_to_semester).transpose()?;

    let subjects = if let Some(sem) = &active_semester {
        let rows = sqlx::query(
            r#"
            SELECT id, semester_id, name, code, passing_grade, color_hex
            FROM subjects
            WHERE user_id = $1 AND semester_id = $2
            ORDER BY created_at ASC
            "#,
        )
        .bind(auth.user_id)
        .bind(sem.id)
        .fetch_all(&state.db)
        .await?;

        rows.iter()
            .map(row_to_subject)
            .collect::<Result<Vec<Subject>, _>>()?
    } else {
        Vec::new()
    };

    let mut assessments_by_subject: HashMap<Uuid, Vec<Assessment>> = HashMap::new();
    if !subjects.is_empty() {
        let subject_ids: Vec<Uuid> = subjects.iter().map(|s| s.id).collect();
        let assessment_rows = sqlx::query(
            r#"
            SELECT id, subject_id, parent_id, name, kind, weight, max_score, score, due_date, notes, sort_order
            FROM assessments
            WHERE user_id = $1 AND subject_id = ANY($2)
            ORDER BY sort_order ASC, name ASC
            "#,
        )
        .bind(auth.user_id)
        .bind(&subject_ids)
        .fetch_all(&state.db)
        .await?;

        for row in &assessment_rows {
            let assessment = row_to_assessment(row)?;
            assessments_by_subject
                .entry(assessment.subject_id)
                .or_default()
                .push(assessment);
        }
    }

    let mut subject_statuses: HashMap<Uuid, GradeStatus> = HashMap::new();
    let mut assessment_weights: HashMap<Uuid, f64> = HashMap::new();
    let mut subject_items = Vec::with_capacity(subjects.len());

    for subject in subjects {
        let subject_assessments = assessments_by_subject
            .get(&subject.id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let grade_summary = calculate_subject_grades(subject_assessments, subject.passing_grade);

        subject_statuses.insert(subject.id, grade_summary.status);
        for (assessment_id, eff_weight) in &grade_summary.leaf_effective_weights {
            assessment_weights.insert(*assessment_id, *eff_weight);
        }

        subject_items.push(SubjectDashboardItem {
            subject,
            grade_summary,
        });
    }

    let task_rows = sqlx::query(
        r#"
        SELECT id, subject_id, assessment_id, title, description, kind, status, due_at, effort, manual_boost
        FROM tasks
        WHERE user_id = $1
        ORDER BY due_at ASC NULLS LAST, created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&state.db)
    .await?;

    let tasks = task_rows
        .iter()
        .map(row_to_task)
        .collect::<Result<Vec<Task>, _>>()?;

    let mut contexts = HashMap::with_capacity(tasks.len());
    for task in &tasks {
        let linked_assessment_weight = task
            .assessment_id
            .and_then(|aid| assessment_weights.get(&aid).copied())
            .unwrap_or(0.0);
        let subject_grade_status = task
            .subject_id
            .and_then(|sid| subject_statuses.get(&sid).copied());

        contexts.insert(
            task.id,
            PriorityContext {
                linked_assessment_weight,
                subject_grade_status,
            },
        );
    }

    let now = Utc::now();
    let prioritized_tasks = rank_tasks(&tasks, &contexts, now);

    Ok(Json(TodayDashboardResponse {
        generated_at: now,
        active_semester,
        prioritized_tasks,
        subjects: subject_items,
    }))
}
