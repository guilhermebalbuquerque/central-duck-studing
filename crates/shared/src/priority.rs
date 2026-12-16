use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::grades::GradeStatus;
use crate::models::{Task, TaskKind, TaskStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityBucket {
    Overdue,
    Today,
    Next7Days,
    Later,
    Backlog,
    Completed,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PriorityContext {
    pub linked_assessment_weight: f64,
    pub subject_grade_status: Option<GradeStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrioritizedTask {
    pub task: Task,
    pub score: f64,
    pub bucket: PriorityBucket,
    pub reasons: Vec<String>,
}

/// Computes an explainable priority score and time bucket for a task at `now`.
pub fn score_task(task: &Task, ctx: &PriorityContext, now: DateTime<Utc>) -> PrioritizedTask {
    if task.status == TaskStatus::Done {
        return PrioritizedTask {
            task: task.clone(),
            score: 0.0,
            bucket: PriorityBucket::Completed,
            reasons: vec!["Concluída".to_string()],
        };
    }

    let mut reasons = Vec::new();
    let (bucket, mut score) = match task.due_at {
        Some(due_at) if due_at < now => {
            let overdue_days = (now - due_at).num_days();
            if overdue_days >= 2 {
                reasons.push(format!("Atrasada há {overdue_days} dias"));
            } else if overdue_days == 1 {
                reasons.push("Atrasada há 1 dia".to_string());
            } else {
                reasons.push("Prazo vencido hoje".to_string());
            }
            (
                PriorityBucket::Overdue,
                100.0 + (overdue_days.min(30) as f64) * 2.0,
            )
        }
        Some(due_at) => {
            let days_until = (due_at.date_naive() - now.date_naive()).num_days();
            if days_until <= 0 {
                reasons.push("Vence hoje".to_string());
                (PriorityBucket::Today, 80.0)
            } else if days_until <= 7 {
                if days_until == 1 {
                    reasons.push("Vence amanhã".to_string());
                } else {
                    reasons.push(format!("Vence em {days_until} dias"));
                }
                (PriorityBucket::Next7Days, 65.0 - (days_until as f64) * 5.0)
            } else {
                reasons.push(format!("Vence em {days_until} dias"));
                (
                    PriorityBucket::Later,
                    (25.0 - (days_until as f64) * 0.5).max(5.0),
                )
            }
        }
        None => {
            reasons.push("Sem prazo definido".to_string());
            (PriorityBucket::Backlog, 5.0)
        }
    };

    score += match task.kind {
        TaskKind::Exam => {
            reasons.push("Prova".to_string());
            20.0
        }
        TaskKind::Project => {
            reasons.push("Projeto".to_string());
            15.0
        }
        TaskKind::Delivery => {
            reasons.push("Entrega".to_string());
            12.0
        }
        TaskKind::Study => 6.0,
        TaskKind::Other => 0.0,
    };

    let weight = ctx.linked_assessment_weight.clamp(0.0, 1.0);
    if weight > 0.0 {
        score += weight * 30.0;
        if weight >= 0.05 {
            reasons.push(format!("Vale {:.0}% da nota", weight * 100.0));
        }
    }

    score += match ctx.subject_grade_status {
        Some(GradeStatus::AtRisk) => {
            reasons.push("Disciplina em alerta".to_string());
            18.0
        }
        Some(GradeStatus::Impossible) => {
            reasons.push("Disciplina crítica".to_string());
            5.0
        }
        Some(GradeStatus::OnTrack) => 4.0,
        Some(GradeStatus::GuaranteedPass) | Some(GradeStatus::Passed) => -5.0,
        _ => 0.0,
    };

    let effort = task.effort.clamp(1, 5);
    score += (effort as f64) * 2.5;
    if effort >= 4 {
        reasons.push("Esforço alto — começar cedo".to_string());
    }

    if task.status == TaskStatus::InProgress {
        score += 4.0;
        reasons.push("Em andamento".to_string());
    }

    if task.manual_boost != 0 {
        score += (task.manual_boost as f64) * 5.0;
        if task.manual_boost > 0 {
            reasons.push("Prioridade manual elevada".to_string());
        }
    }

    PrioritizedTask {
        task: task.clone(),
        score,
        bucket,
        reasons,
    }
}

/// Scores and sorts tasks for the "O que fazer hoje" queue.
pub fn rank_tasks(
    tasks: &[Task],
    contexts: &HashMap<Uuid, PriorityContext>,
    now: DateTime<Utc>,
) -> Vec<PrioritizedTask> {
    let default_ctx = PriorityContext::default();
    let mut ranked: Vec<PrioritizedTask> = tasks
        .iter()
        .map(|task| {
            let ctx = contexts.get(&task.id).unwrap_or(&default_ctx);
            score_task(task, ctx, now)
        })
        .collect();

    ranked.sort_by(|a, b| {
        a.bucket
            .cmp(&b.bucket)
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| match (a.task.due_at, b.task.due_at) {
                (Some(da), Some(db)) => da.cmp(&db),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then_with(|| a.task.title.cmp(&b.task.title))
    });

    ranked
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};

    fn base_task(title: &str, due_at: Option<DateTime<Utc>>) -> Task {
        Task {
            id: Uuid::new_v4(),
            subject_id: None,
            assessment_id: None,
            title: title.to_string(),
            description: None,
            kind: TaskKind::Study,
            status: TaskStatus::Todo,
            due_at,
            effort: 2,
            manual_boost: 0,
            external_source: None,
            external_id: None,
            external_url: None,
        }
    }

    #[test]
    fn overdue_beats_today_beats_next_7_days_and_done_sinks() {
        let now = Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap();

        let overdue = base_task("Atrasada", Some(now - Duration::days(2)));
        let today = base_task("Hoje", Some(now + Duration::hours(3)));
        let next_week = base_task("Semana", Some(now + Duration::days(3)));
        let mut done = base_task("Feita", Some(now - Duration::days(5)));
        done.status = TaskStatus::Done;

        let ranked = rank_tasks(
            &[done.clone(), next_week.clone(), today.clone(), overdue.clone()],
            &HashMap::new(),
            now,
        );

        assert_eq!(ranked[0].task.id, overdue.id);
        assert_eq!(ranked[0].bucket, PriorityBucket::Overdue);
        assert_eq!(ranked[1].task.id, today.id);
        assert_eq!(ranked[1].bucket, PriorityBucket::Today);
        assert_eq!(ranked[2].task.id, next_week.id);
        assert_eq!(ranked[2].bucket, PriorityBucket::Next7Days);
        assert_eq!(ranked[3].task.id, done.id);
        assert_eq!(ranked[3].bucket, PriorityBucket::Completed);
    }

    #[test]
    fn high_weight_exam_in_at_risk_subject_outranks_low_effort_study() {
        let now = Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap();
        let due = Some(now + Duration::days(2));

        let mut exam = base_task("Prova Prática AC2", due);
        exam.kind = TaskKind::Exam;
        exam.effort = 5;

        let mut light_study = base_task("Revisar slides", due);
        light_study.kind = TaskKind::Study;
        light_study.effort = 1;

        let mut contexts = HashMap::new();
        contexts.insert(
            exam.id,
            PriorityContext {
                linked_assessment_weight: 0.60,
                subject_grade_status: Some(GradeStatus::AtRisk),
            },
        );
        contexts.insert(
            light_study.id,
            PriorityContext {
                linked_assessment_weight: 0.0,
                subject_grade_status: Some(GradeStatus::OnTrack),
            },
        );

        let ranked = rank_tasks(&[light_study.clone(), exam.clone()], &contexts, now);

        assert_eq!(ranked[0].task.id, exam.id);
        assert!(ranked[0].score > ranked[1].score);
        assert!(ranked[0].reasons.iter().any(|r| r == "Prova"));
        assert!(ranked[0].reasons.iter().any(|r| r == "Vale 60% da nota"));
        assert!(ranked[0]
            .reasons
            .iter()
            .any(|r| r == "Disciplina em alerta"));
        assert!(ranked[0]
            .reasons
            .iter()
            .any(|r| r == "Esforço alto — começar cedo"));
    }
}
