use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::Assessment;

const EPSILON: f64 = 1e-6;
const AT_RISK_THRESHOLD: f64 = 7.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradeStatus {
    NoAssessments,
    GuaranteedPass,
    Passed,
    OnTrack,
    AtRisk,
    Impossible,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssessmentNodeSummary {
    pub assessment_id: Uuid,
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub weight: f64,
    pub effective_weight: f64,
    pub is_group: bool,
    pub computed_score: Option<f64>,
    pub completion_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubjectGradeSummary {
    pub passing_grade: f64,
    pub earned_points: f64,
    pub completed_weight: f64,
    pub remaining_weight: f64,
    pub current_average: Option<f64>,
    pub projected_minimum: f64,
    pub projected_maximum: f64,
    pub needed_average_on_remaining: Option<f64>,
    pub status: GradeStatus,
    pub nodes: Vec<AssessmentNodeSummary>,
    pub leaf_effective_weights: HashMap<Uuid, f64>,
}

struct SubtreeTotals {
    earned_points: f64,
    completed_weight: f64,
    remaining_weight: f64,
}

/// Calculates hierarchical weighted grades for a subject's assessment tree.
///
/// Assessments with children act as weighted groups (their own `score` field is ignored),
/// while leaf assessments contribute normalized 0..=10 scores weighted by their effective
/// weight in the full subject tree.
pub fn calculate_subject_grades(
    assessments: &[Assessment],
    passing_grade: f64,
) -> SubjectGradeSummary {
    let by_id: HashMap<Uuid, &Assessment> = assessments.iter().map(|a| (a.id, a)).collect();

    let mut children_map: HashMap<Option<Uuid>, Vec<&Assessment>> = HashMap::new();
    for assessment in assessments {
        children_map
            .entry(assessment.parent_id)
            .or_default()
            .push(assessment);
    }

    for children in children_map.values_mut() {
        children.sort_by(|a, b| {
            a.sort_order
                .cmp(&b.sort_order)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });
    }

    let roots = children_map.get(&None).cloned().unwrap_or_default();
    let root_weight_sum: f64 = roots.iter().map(|r| r.weight.max(0.0)).sum();

    let mut visited: HashSet<Uuid> = HashSet::with_capacity(assessments.len());
    let mut nodes: Vec<AssessmentNodeSummary> = Vec::with_capacity(assessments.len());
    let mut leaf_effective_weights: HashMap<Uuid, f64> = HashMap::new();

    let mut earned_points = 0.0;
    let mut completed_weight = 0.0;
    let mut remaining_weight = 0.0;

    for root in roots {
        if !visited.insert(root.id) {
            continue;
        }
        let eff_weight = if root.weight > 0.0 && root_weight_sum > 1e-9 {
            root.weight / root_weight_sum
        } else {
            0.0
        };

        let totals = traverse_node(
            root,
            eff_weight,
            &by_id,
            &children_map,
            &mut visited,
            &mut nodes,
            &mut leaf_effective_weights,
        );

        earned_points += totals.earned_points;
        completed_weight += totals.completed_weight;
        remaining_weight += totals.remaining_weight;
    }

    let total_weight = completed_weight + remaining_weight;
    let current_average = (completed_weight > 1e-9).then(|| earned_points / completed_weight);
    let projected_minimum = earned_points;
    let projected_maximum = earned_points + remaining_weight * 10.0;

    let needed_average_on_remaining = if remaining_weight > 1e-9 {
        Some(((passing_grade - earned_points) / remaining_weight).max(0.0))
    } else {
        None
    };

    let status = if total_weight <= 1e-9 {
        GradeStatus::NoAssessments
    } else if remaining_weight <= 1e-9 {
        if earned_points >= passing_grade - EPSILON {
            GradeStatus::Passed
        } else {
            GradeStatus::Failed
        }
    } else if earned_points >= passing_grade - EPSILON {
        GradeStatus::GuaranteedPass
    } else if projected_maximum < passing_grade - EPSILON {
        GradeStatus::Impossible
    } else if needed_average_on_remaining.unwrap_or(0.0) > AT_RISK_THRESHOLD {
        GradeStatus::AtRisk
    } else {
        GradeStatus::OnTrack
    };

    SubjectGradeSummary {
        passing_grade,
        earned_points,
        completed_weight,
        remaining_weight,
        current_average,
        projected_minimum,
        projected_maximum,
        needed_average_on_remaining,
        status,
        nodes,
        leaf_effective_weights,
    }
}

/// Calcula a média necessária (0..=10) nas avaliações restantes para alcançar uma meta `target_grade`.
/// Retorna `Some(0.0)` se a meta já está garantida, `Some(media)` se alcançável (`<= 10.0`),
/// ou `None` se não há peso restante ou a meta excede o máximo possível.
pub fn needed_average_for_target(summary: &SubjectGradeSummary, target_grade: f64) -> Option<f64> {
    if summary.remaining_weight <= EPSILON {
        return None;
    }
    let gap = target_grade - summary.earned_points;
    if gap <= EPSILON {
        return Some(0.0);
    }
    let needed = gap / summary.remaining_weight;
    if needed > 10.0 + EPSILON {
        None
    } else {
        Some(needed.clamp(0.0, 10.0))
    }
}

fn traverse_node(
    node: &Assessment,
    effective_weight: f64,
    by_id: &HashMap<Uuid, &Assessment>,
    children_map: &HashMap<Option<Uuid>, Vec<&Assessment>>,
    visited: &mut HashSet<Uuid>,
    nodes: &mut Vec<AssessmentNodeSummary>,
    leaf_effective_weights: &mut HashMap<Uuid, f64>,
) -> SubtreeTotals {
    let raw_children = children_map
        .get(&Some(node.id))
        .map(|list| {
            list.iter()
                .copied()
                .filter(|child| by_id.contains_key(&child.id) && !visited.contains(&child.id))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let is_group = !raw_children.is_empty();

    if !is_group {
        let normalized_score = node
            .score
            .map(|raw| (raw / node.max_score.max(0.0001)).clamp(0.0, 1.0) * 10.0);

        let (earned_points, completed_weight, remaining_weight, completion_ratio) =
            match normalized_score {
                Some(score_10) => (
                    score_10 * effective_weight,
                    effective_weight,
                    0.0,
                    if effective_weight > 1e-9 { 1.0 } else { 0.0 },
                ),
                None => (0.0, 0.0, effective_weight, 0.0),
            };

        leaf_effective_weights.insert(node.id, effective_weight);
        nodes.push(AssessmentNodeSummary {
            assessment_id: node.id,
            name: node.name.clone(),
            parent_id: node.parent_id,
            weight: node.weight,
            effective_weight,
            is_group: false,
            computed_score: normalized_score,
            completion_ratio,
        });

        return SubtreeTotals {
            earned_points,
            completed_weight,
            remaining_weight,
        };
    }

    // Reserve pre-order slot for the group node, then populate after traversing children.
    let node_index = nodes.len();
    nodes.push(AssessmentNodeSummary {
        assessment_id: node.id,
        name: node.name.clone(),
        parent_id: node.parent_id,
        weight: node.weight,
        effective_weight,
        is_group: true,
        computed_score: None,
        completion_ratio: 0.0,
    });

    let sibling_weight_sum: f64 = raw_children.iter().map(|c| c.weight.max(0.0)).sum();

    let mut group_earned = 0.0;
    let mut group_completed = 0.0;
    let mut group_remaining = 0.0;

    for child in raw_children {
        if !visited.insert(child.id) {
            continue;
        }
        let child_effective = if child.weight > 0.0 && sibling_weight_sum > 1e-9 {
            effective_weight * (child.weight / sibling_weight_sum)
        } else {
            0.0
        };

        let child_totals = traverse_node(
            child,
            child_effective,
            by_id,
            children_map,
            visited,
            nodes,
            leaf_effective_weights,
        );

        group_earned += child_totals.earned_points;
        group_completed += child_totals.completed_weight;
        group_remaining += child_totals.remaining_weight;
    }

    let total_group_weight = group_completed + group_remaining;
    let computed_score = (group_completed > 1e-9).then(|| group_earned / group_completed);
    let completion_ratio = if total_group_weight > 1e-9 {
        group_completed / total_group_weight
    } else {
        0.0
    };

    nodes[node_index].computed_score = computed_score;
    nodes[node_index].completion_ratio = completion_ratio;

    SubtreeTotals {
        earned_points: group_earned,
        completed_weight: group_completed,
        remaining_weight: group_remaining,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AssessmentKind;
    use crate::presets::{build_preset_assessments, GradingPreset};

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    fn set_all_leaf_scores(assessments: &mut [Assessment], score: f64) {
        let parent_ids: HashSet<Uuid> = assessments.iter().filter_map(|a| a.parent_id).collect();
        for a in assessments.iter_mut() {
            if !parent_ids.contains(&a.id) {
                a.score = Some(score);
            }
        }
    }

    #[test]
    fn slide_2_continuadas_only_exact_math() {
        let subject_id = Uuid::new_v4();
        let mut assessments =
            build_preset_assessments(subject_id, GradingPreset::TechnicalContinuadasOnly);
        set_all_leaf_scores(&mut assessments, 7.0);

        let summary_6 = calculate_subject_grades(&assessments, 6.0);
        assert_close(summary_6.earned_points, 7.0);
        assert_close(summary_6.completed_weight, 1.0);
        assert_close(summary_6.remaining_weight, 0.0);
        assert_eq!(summary_6.needed_average_on_remaining, None);
        assert_eq!(summary_6.status, GradeStatus::Passed);

        let ac1 = summary_6
            .nodes
            .iter()
            .find(|n| n.name == "Continuada 1")
            .unwrap();
        let ac2 = summary_6
            .nodes
            .iter()
            .find(|n| n.name == "Continuada 2")
            .unwrap();
        let ac3 = summary_6
            .nodes
            .iter()
            .find(|n| n.name == "Continuada 3")
            .unwrap();
        assert_close(ac1.effective_weight, 0.25);
        assert_close(ac2.effective_weight, 0.35);
        assert_close(ac3.effective_weight, 0.40);
        assert_close(ac1.computed_score.unwrap(), 7.0);
        assert_close(ac2.computed_score.unwrap(), 7.0);
        assert_close(ac3.computed_score.unwrap(), 7.0);

        let summary_7 = calculate_subject_grades(&assessments, 7.0);
        assert_eq!(summary_7.status, GradeStatus::Passed);
    }

    #[test]
    fn slide_1_continuadas_and_project_needed_score() {
        let subject_id = Uuid::new_v4();
        let mut assessments =
            build_preset_assessments(subject_id, GradingPreset::TechnicalWithProject);

        let continuadas_id = assessments
            .iter()
            .find(|a| a.name == "Continuadas")
            .unwrap()
            .id;

        // Grade every leaf inside Continuadas (AC1, AC2, AC3) with 5.0; leave Projeto unscored.
        let ac_ids: HashSet<Uuid> = assessments
            .iter()
            .filter(|a| a.parent_id == Some(continuadas_id))
            .map(|a| a.id)
            .collect();
        for a in assessments.iter_mut() {
            if a.parent_id.is_some_and(|pid| ac_ids.contains(&pid)) {
                a.score = Some(5.0);
            }
        }

        let summary = calculate_subject_grades(&assessments, 6.0);
        assert_close(summary.earned_points, 2.0);
        assert_close(summary.completed_weight, 0.40);
        assert_close(summary.remaining_weight, 0.60);
        assert_close(summary.current_average.unwrap(), 5.0);
        assert_close(summary.needed_average_on_remaining.unwrap(), 4.0 / 0.6);
        assert_eq!(summary.status, GradeStatus::OnTrack);
    }

    #[test]
    fn partial_ac1_completion_and_needed_average() {
        let subject_id = Uuid::new_v4();
        let mut assessments =
            build_preset_assessments(subject_id, GradingPreset::TechnicalContinuadasOnly);

        let ac1_id = assessments
            .iter()
            .find(|a| a.name == "Continuada 1")
            .unwrap()
            .id;

        for a in assessments.iter_mut() {
            if a.parent_id == Some(ac1_id) && (a.name == "Entregas" || a.name == "Integrada") {
                a.score = Some(8.0);
            }
        }

        let summary = calculate_subject_grades(&assessments, 6.0);
        let ac1 = summary
            .nodes
            .iter()
            .find(|n| n.assessment_id == ac1_id)
            .unwrap();

        // Entregas (30%) + Integrada (30%) = 60% of AC1 scored, Prática (40%) pending
        assert_close(ac1.completion_ratio, 0.60);
        assert_close(ac1.computed_score.unwrap(), 8.0);

        // Completed weight overall = 0.25 * 0.60 = 0.15; earned = 0.15 * 8.0 = 1.20
        assert_close(summary.completed_weight, 0.15);
        assert_close(summary.earned_points, 1.20);
        assert_close(summary.remaining_weight, 0.85);
        assert_close(
            summary.needed_average_on_remaining.unwrap(),
            (6.0 - 1.20) / 0.85,
        );
        assert_eq!(summary.status, GradeStatus::OnTrack);
    }

    #[test]
    fn guaranteed_pass_impossible_failed_and_no_assessments_edge_cases() {
        let subject_id = Uuid::new_v4();

        // Empty subject
        let empty = calculate_subject_grades(&[], 6.0);
        assert_eq!(empty.status, GradeStatus::NoAssessments);
        assert_eq!(empty.current_average, None);
        assert_eq!(empty.needed_average_on_remaining, None);

        // Guaranteed pass: 70% weight scored at 10.0 => 7.0 pts earned with passing grade 6.0
        let a1 = Assessment {
            id: Uuid::new_v4(),
            subject_id,
            parent_id: None,
            name: "P1".to_string(),
            kind: AssessmentKind::Exam,
            weight: 70.0,
            max_score: 10.0,
            score: Some(10.0),
            due_date: None,
            notes: None,
            sort_order: 1,
        };
        let a2 = Assessment {
            id: Uuid::new_v4(),
            subject_id,
            parent_id: None,
            name: "P2".to_string(),
            kind: AssessmentKind::Exam,
            weight: 30.0,
            max_score: 10.0,
            score: None,
            due_date: None,
            notes: None,
            sort_order: 2,
        };
        let guaranteed = calculate_subject_grades(&[a1.clone(), a2.clone()], 6.0);
        assert_eq!(guaranteed.status, GradeStatus::GuaranteedPass);
        assert_close(guaranteed.needed_average_on_remaining.unwrap(), 0.0);

        // Impossible: 70% weight scored at 2.0 => 1.4 earned, max possible = 1.4 + 3.0 = 4.4 < 6.0
        let mut a1_low = a1.clone();
        a1_low.score = Some(2.0);
        let impossible = calculate_subject_grades(&[a1_low.clone(), a2.clone()], 6.0);
        assert_eq!(impossible.status, GradeStatus::Impossible);
        assert!(impossible.needed_average_on_remaining.unwrap() > 10.0);

        // AtRisk: 40% weight scored at 2.0 => 0.8 earned, remaining 60% needs (6.0 - 0.8) / 0.6 = 8.67 > 7.5
        let mut p1_at_risk = a1.clone();
        p1_at_risk.weight = 40.0;
        p1_at_risk.score = Some(2.0);
        let mut p2_at_risk = a2;
        p2_at_risk.weight = 60.0;
        let at_risk = calculate_subject_grades(&[p1_at_risk, p2_at_risk], 6.0);
        assert_eq!(at_risk.status, GradeStatus::AtRisk);

        // Failed: all weights scored below passing grade
        let mut a2_low = a1_low;
        a2_low.id = Uuid::new_v4();
        a2_low.weight = 30.0;
        a2_low.score = Some(4.0);
        let mut a1_fail = a1;
        a1_fail.score = Some(2.0);
        let failed = calculate_subject_grades(&[a1_fail, a2_low], 6.0);
        assert_eq!(failed.status, GradeStatus::Failed);
    }

    #[test]
    fn custom_flat_weighted_and_cycle_protection() {
        let subject_id = Uuid::new_v4();

        // Cycle protection: two nodes pointing to each other should never loop infinitely
        let id_a = Uuid::new_v4();
        let id_b = Uuid::new_v4();
        let cyc_a = Assessment {
            id: id_a,
            subject_id,
            parent_id: Some(id_b),
            name: "A".to_string(),
            kind: AssessmentKind::Exam,
            weight: 50.0,
            max_score: 10.0,
            score: Some(8.0),
            due_date: None,
            notes: None,
            sort_order: 1,
        };
        let cyc_b = Assessment {
            id: id_b,
            subject_id,
            parent_id: Some(id_a),
            name: "B".to_string(),
            kind: AssessmentKind::Exam,
            weight: 50.0,
            max_score: 10.0,
            score: Some(8.0),
            due_date: None,
            notes: None,
            sort_order: 2,
        };
        let cyc_summary = calculate_subject_grades(&[cyc_a, cyc_b], 6.0);
        assert_eq!(cyc_summary.status, GradeStatus::NoAssessments);

        // Flat weighted subject using non-10 max_score normalization (e.g. 2nd year custom rule)
        let flat_1 = Assessment {
            id: Uuid::new_v4(),
            subject_id,
            parent_id: None,
            name: "Prova 1".to_string(),
            kind: AssessmentKind::Exam,
            weight: 0.4,
            max_score: 100.0,
            score: Some(80.0),
            due_date: None,
            notes: None,
            sort_order: 1,
        };
        let flat_2 = Assessment {
            id: Uuid::new_v4(),
            subject_id,
            parent_id: None,
            name: "Prova 2".to_string(),
            kind: AssessmentKind::Exam,
            weight: 0.6,
            max_score: 10.0,
            score: Some(5.0),
            due_date: None,
            notes: None,
            sort_order: 2,
        };
        let flat_summary = calculate_subject_grades(&[flat_1, flat_2], 6.0);
        // 0.4 * 8.0 + 0.6 * 5.0 = 3.2 + 3.0 = 6.2
        assert_close(flat_summary.earned_points, 6.2);
        assert_eq!(flat_summary.status, GradeStatus::Passed);
    }

    #[test]
    fn needed_average_for_target_calculates_excellence_goals() {
        let subject_id = Uuid::new_v4();
        let a1 = Assessment {
            id: Uuid::new_v4(),
            subject_id,
            parent_id: None,
            name: "Prova 1".to_string(),
            kind: AssessmentKind::Exam,
            weight: 0.4,
            max_score: 10.0,
            score: Some(8.0),
            due_date: None,
            notes: None,
            sort_order: 1,
        };
        let a2 = Assessment {
            id: Uuid::new_v4(),
            subject_id,
            parent_id: None,
            name: "Projeto".to_string(),
            kind: AssessmentKind::Project,
            weight: 0.6,
            max_score: 10.0,
            score: None,
            due_date: None,
            notes: None,
            sort_order: 2,
        };

        // Acumulado = 3.2, peso restante = 0.6 (máximo possível = 9.2)
        let summary = calculate_subject_grades(&[a1, a2], 6.0);
        assert_close(needed_average_for_target(&summary, 3.0).unwrap(), 0.0);
        assert_close(needed_average_for_target(&summary, 7.5).unwrap(), 4.3 / 0.6);
        assert_close(needed_average_for_target(&summary, 8.5).unwrap(), 5.3 / 0.6);
        assert!(needed_average_for_target(&summary, 9.5).is_none());
    }
}
