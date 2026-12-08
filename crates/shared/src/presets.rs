use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::{Assessment, AssessmentKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradingPreset {
    /// Slide 1: Continuadas (40%) -> AC1 (25%), AC2 (35%), AC3 (40%) + Projeto Individual + Grupo (60%).
    TechnicalWithProject,
    /// Slide 2: Continuadas (100%) -> AC1 (25%), AC2 (35%), AC3 (40%).
    TechnicalContinuadasOnly,
    /// Estrutura livre para disciplinas com outra regra de média (ex.: 2º ano).
    Custom,
}

/// Builds the preset assessment hierarchy for a subject.
pub fn build_preset_assessments(subject_id: Uuid, preset: GradingPreset) -> Vec<Assessment> {
    match preset {
        GradingPreset::TechnicalWithProject => build_technical_with_project(subject_id),
        GradingPreset::TechnicalContinuadasOnly => build_technical_continuadas_only(subject_id),
        GradingPreset::Custom => Vec::new(),
    }
}

fn build_technical_with_project(subject_id: Uuid) -> Vec<Assessment> {
    let mut items = Vec::with_capacity(14);
    let continuadas_id = Uuid::new_v4();

    items.push(Assessment {
        id: continuadas_id,
        subject_id,
        parent_id: None,
        name: "Continuadas".to_string(),
        kind: AssessmentKind::Group,
        weight: 40.0,
        max_score: 10.0,
        score: None,
        due_date: None,
        notes: Some("Média ponderada de AC1 (25%), AC2 (35%) e AC3 (40%)".to_string()),
        sort_order: 1,
    });

    push_continuadas_tree(&mut items, subject_id, Some(continuadas_id), 2);

    items.push(Assessment {
        id: Uuid::new_v4(),
        subject_id,
        parent_id: None,
        name: "Projeto Individual + Grupo".to_string(),
        kind: AssessmentKind::Project,
        weight: 60.0,
        max_score: 10.0,
        score: None,
        due_date: None,
        notes: Some("60% da média final".to_string()),
        sort_order: 100,
    });

    items
}

fn build_technical_continuadas_only(subject_id: Uuid) -> Vec<Assessment> {
    let mut items = Vec::with_capacity(12);
    push_continuadas_tree(&mut items, subject_id, None, 1);
    items
}

fn push_continuadas_tree(
    items: &mut Vec<Assessment>,
    subject_id: Uuid,
    parent_id: Option<Uuid>,
    starting_order: i32,
) {
    let acs = [
        ("Continuada 1", 25.0),
        ("Continuada 2", 35.0),
        ("Continuada 3", 40.0),
    ];

    let mut order = starting_order;

    for (ac_name, ac_weight) in acs {
        let ac_id = Uuid::new_v4();
        items.push(Assessment {
            id: ac_id,
            subject_id,
            parent_id,
            name: ac_name.to_string(),
            kind: AssessmentKind::Group,
            weight: ac_weight,
            max_score: 10.0,
            score: None,
            due_date: None,
            notes: None,
            sort_order: order,
        });
        order += 1;

        let subitems = [
            (
                "Entregas",
                AssessmentKind::Delivery,
                30.0,
                "2 a 4 entregas por sprint; corrigidas por amostragem (pode reduzir para 5 ou 0)",
            ),
            (
                "Integrada",
                AssessmentKind::Quiz,
                30.0,
                "Questionário Moodle sem consulta",
            ),
            (
                "Prática",
                AssessmentKind::Exam,
                40.0,
                "Com ou sem consulta (case / código)",
            ),
        ];

        for (sub_name, sub_kind, sub_weight, sub_note) in subitems {
            items.push(Assessment {
                id: Uuid::new_v4(),
                subject_id,
                parent_id: Some(ac_id),
                name: sub_name.to_string(),
                kind: sub_kind,
                weight: sub_weight,
                max_score: 10.0,
                score: None,
                due_date: None,
                notes: Some(sub_note.to_string()),
                sort_order: order,
            });
            order += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn preset_technical_with_project_creates_valid_tree() {
        let subject_id = Uuid::new_v4();
        let items = build_preset_assessments(subject_id, GradingPreset::TechnicalWithProject);
        assert_eq!(items.len(), 14);

        let ids: HashSet<Uuid> = items.iter().map(|a| a.id).collect();
        assert_eq!(ids.len(), 14);

        let roots: Vec<&Assessment> = items.iter().filter(|a| a.parent_id.is_none()).collect();
        assert_eq!(roots.len(), 2);
        let root_weight_sum: f64 = roots.iter().map(|r| r.weight).sum();
        assert!((root_weight_sum - 100.0).abs() < 1e-6);

        let entregas_count = items.iter().filter(|a| a.name == "Entregas").count();
        assert_eq!(entregas_count, 3);
    }

    #[test]
    fn preset_continuadas_only_and_custom() {
        let subject_id = Uuid::new_v4();
        let items = build_preset_assessments(subject_id, GradingPreset::TechnicalContinuadasOnly);
        assert_eq!(items.len(), 12);

        let roots: Vec<&Assessment> = items.iter().filter(|a| a.parent_id.is_none()).collect();
        assert_eq!(roots.len(), 3);
        let root_weight_sum: f64 = roots.iter().map(|r| r.weight).sum();
        assert!((root_weight_sum - 100.0).abs() < 1e-6);

        let custom = build_preset_assessments(subject_id, GradingPreset::Custom);
        assert!(custom.is_empty());
    }
}
