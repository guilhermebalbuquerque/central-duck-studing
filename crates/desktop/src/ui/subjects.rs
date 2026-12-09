use std::collections::HashMap;

use iced::widget::{
    button, checkbox, column, container, horizontal_rule, horizontal_space, pick_list,
    progress_bar, row, scrollable, text, text_input, Column, Row, Space,
};
use iced::{Alignment, Element, Length};
use shared::dto::SubjectAssessmentsResponse;
use shared::grades::GradeStatus;
use shared::models::Assessment;
use uuid::Uuid;

use crate::ui::{
    assessment_kind_label, format_date_br, grade_status_color, grade_status_label, parse_hex_color,
    theme, AssessmentKindOption, ParentAssessmentOption, PresetOption,
};
use crate::{App, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    if let Some(detail) = &app.opened_subject {
        return view_subject_detail(app, detail);
    }
    view_overview(app)
}

fn view_overview(app: &App) -> Element<'_, Message> {
    let sem_btn_label = if app.show_new_semester_form {
        "Fechar semestre"
    } else {
        "+ Novo semestre"
    };
    let sub_btn_label = if app.show_new_subject_form {
        "Fechar disciplina"
    } else {
        "+ Nova disciplina"
    };

    let header = row![
        column![
            text("Disciplinas & Notas")
                .size(26)
                .color(theme::TEXT_PRIMARY),
            text("Acompanhe suas matérias, presets de avaliação e quanto falta para passar")
                .size(13)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(4)
        .width(Length::Fill),
        button(text(sem_btn_label).size(13))
            .padding([8, 14])
            .style(theme::segmented_button(app.show_new_semester_form))
            .on_press(Message::ToggleNewSemesterForm),
        button(text(sub_btn_label).size(13))
            .padding([8, 14])
            .style(theme::primary_button)
            .on_press(Message::ToggleNewSubjectForm),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut semester_chips = Row::new().spacing(8).align_y(Alignment::Center);
    if app.semesters.is_empty() {
        semester_chips = semester_chips.push(
            text("Nenhum semestre cadastrado ainda.")
                .size(13)
                .color(theme::TEXT_MUTED),
        );
    } else {
        for sem in &app.semesters {
            let selected = app.selected_semester_id == Some(sem.id);
            let label = if sem.is_active {
                format!("{} ★", sem.name)
            } else {
                sem.name.clone()
            };
            semester_chips = semester_chips.push(
                button(text(label).size(13))
                    .padding([8, 14])
                    .style(theme::segmented_button(selected))
                    .on_press_maybe((!app.busy).then_some(Message::SelectSemester(sem.id))),
            );
        }
    }

    let mut body = column![
        header,
        horizontal_rule(1),
        row![
            text("Semestres:").size(14).color(theme::TEXT_MUTED),
            semester_chips,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    ]
    .spacing(16)
    .max_width(1100.0)
    .width(Length::Fill);

    if app.show_new_semester_form {
        let new_semester_form = container(
            column![
                text("Novo semestre").size(16).color(theme::TEXT_PRIMARY),
                row![
                    text_input("Nome (ex.: 2026/2)", &app.new_semester_name)
                        .on_input(Message::NewSemesterNameChanged)
                        .style(theme::input_style)
                        .padding(9)
                        .width(Length::FillPortion(2)),
                    text_input("Início (AAAA-MM-DD)", &app.new_semester_starts_on)
                        .on_input(Message::NewSemesterStartsOnChanged)
                        .style(theme::input_style)
                        .padding(9)
                        .width(Length::Fill),
                    text_input("Fim (AAAA-MM-DD)", &app.new_semester_ends_on)
                        .on_input(Message::NewSemesterEndsOnChanged)
                        .style(theme::input_style)
                        .padding(9)
                        .width(Length::Fill),
                ]
                .spacing(10),
                row![
                    checkbox("Definir como semestre ativo", app.new_semester_active)
                        .on_toggle(Message::NewSemesterActiveChanged)
                        .style(theme::checkbox_style),
                    horizontal_space(),
                    button(text("Criar semestre").size(13))
                        .padding([9, 16])
                        .style(theme::primary_button)
                        .on_press_maybe((!app.busy).then_some(Message::CreateSemester)),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        )
        .padding(18)
        .width(Length::Fill)
        .style(theme::card_style);

        body = body.push(new_semester_form);
    }

    if app.show_new_subject_form {
        let preset_picker = pick_list(
            &PresetOption::ALL[..],
            Some(app.new_subject_preset),
            Message::NewSubjectPresetChanged,
        )
        .style(theme::pick_list_style)
        .menu_style(theme::pick_list_menu_style)
        .padding(9)
        .width(Length::Fill);

        let can_create_subject = !app.busy && app.selected_semester_id.is_some();
        let new_subject_form = container(
            column![
                text("Nova disciplina no semestre selecionado")
                    .size(16)
                    .color(theme::TEXT_PRIMARY),
                row![
                    text_input(
                        "Nome da disciplina (ex.: Estruturas de Dados)",
                        &app.new_subject_name
                    )
                    .on_input(Message::NewSubjectNameChanged)
                    .style(theme::input_style)
                    .padding(9)
                    .width(Length::FillPortion(3)),
                    text_input("Código (opcional)", &app.new_subject_code)
                        .on_input(Message::NewSubjectCodeChanged)
                        .style(theme::input_style)
                        .padding(9)
                        .width(Length::FillPortion(1)),
                ]
                .spacing(10),
                row![
                    column![
                        text("Preset de avaliações")
                            .size(12)
                            .color(theme::TEXT_MUTED),
                        preset_picker,
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(2)),
                    column![
                        text("Média de aprovação")
                            .size(12)
                            .color(theme::TEXT_MUTED),
                        text_input("6.0", &app.new_subject_passing_grade)
                            .on_input(Message::NewSubjectPassingGradeChanged)
                            .style(theme::input_style)
                            .padding(9)
                            .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(1)),
                    button(text("Criar disciplina").size(13))
                        .padding([10, 18])
                        .style(theme::primary_button)
                        .on_press_maybe(can_create_subject.then_some(Message::CreateSubject)),
                ]
                .spacing(10)
                .align_y(Alignment::End),
            ]
            .spacing(12),
        )
        .padding(18)
        .width(Length::Fill)
        .style(theme::card_style);

        body = body.push(new_subject_form);
    }

    let mut subjects_col = Column::new().spacing(10);
    if app.subjects.is_empty() {
        subjects_col = subjects_col.push(
            container(
                text("Nenhuma disciplina neste semestre. Clique em \"+ Nova disciplina\" acima para criar.")
                    .size(13)
                    .color(theme::TEXT_MUTED),
            )
            .padding(18)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else {
        for item in &app.subjects {
            let summary = &item.grade_summary;
            let status_color = grade_status_color(summary.status);
            let status_label = grade_status_label(summary.status);
            let dot_color =
                parse_hex_color(item.subject.color_hex.as_deref()).unwrap_or(status_color);

            let title = match &item.subject.code {
                Some(code) => format!("{} ({})", item.subject.name, code),
                None => item.subject.name.clone(),
            };

            let progress_pct = (summary.completed_weight * 100.0).clamp(0.0, 100.0);
            let needed_str = match summary.needed_average_on_remaining {
                Some(n) if n <= 0.0 => "Aprovação já garantida".to_string(),
                Some(n) => format!("Falta média {n:.2} no restante"),
                None => format!("Nota final: {:.2}", summary.earned_points),
            };

            let card = container(
                column![
                    row![
                        container(Space::with_width(10).height(10))
                            .width(Length::Fixed(10.0))
                            .height(Length::Fixed(10.0))
                            .style(theme::color_dot_style(dot_color)),
                        column![
                            text(title).size(16).color(theme::TEXT_PRIMARY),
                            text(format!(
                                "Aprovação: {:.1}  •  Acumulado: {:.2}  •  Concluído: {:.0}%  •  {needed_str}",
                                item.subject.passing_grade,
                                summary.earned_points,
                                progress_pct
                            ))
                            .size(12)
                            .color(theme::TEXT_MUTED),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                        container(text(status_label).size(11))
                            .padding([4, 10])
                            .style(theme::badge_style(status_color)),
                        button(text("Ver notas").size(13))
                            .padding([7, 14])
                            .style(theme::primary_button)
                            .on_press_maybe((!app.busy).then_some(Message::OpenSubject(item.subject.id))),
                        button(text("Excluir").size(12))
                            .padding([7, 10])
                            .style(theme::danger_button)
                            .on_press_maybe((!app.busy).then_some(Message::DeleteSubject(item.subject.id))),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    progress_bar(0.0..=100.0, progress_pct as f32)
                        .height(6)
                        .style(theme::progress_bar_style(status_color)),
                ]
                .spacing(10),
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::card_style);

            subjects_col = subjects_col.push(card);
        }
    }

    body = body.push(
        text(format!("Disciplinas cadastradas ({})", app.subjects.len()))
            .size(18)
            .color(theme::TEXT_PRIMARY),
    );
    body = body.push(subjects_col);

    let wrapper = container(body)
        .padding(28)
        .width(Length::Fill)
        .center_x(Length::Fill);

    scrollable(wrapper)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn view_subject_detail<'a>(
    app: &'a App,
    detail: &'a SubjectAssessmentsResponse,
) -> Element<'a, Message> {
    let subject = &detail.subject;
    let summary = &detail.grade_summary;
    let status_color = grade_status_color(summary.status);
    let status_label = grade_status_label(summary.status);

    let title = match &subject.code {
        Some(code) => format!("{} ({})", subject.name, code),
        None => subject.name.clone(),
    };

    let header = row![
        button(text("← Voltar").size(13))
            .padding([8, 14])
            .style(theme::secondary_button)
            .on_press(Message::CloseSubjectDetail),
        column![
            text(title).size(24).color(theme::TEXT_PRIMARY),
            text(format!(
                "Média mínima de aprovação: {:.1}",
                subject.passing_grade
            ))
            .size(13)
            .color(theme::TEXT_MUTED),
        ]
        .spacing(2)
        .width(Length::Fill),
        container(text(status_label).size(12))
            .padding([6, 12])
            .style(theme::badge_style(status_color)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let headline = match summary.status {
        GradeStatus::NoAssessments => {
            "Cadastre avaliações abaixo para acompanhar sua média.".to_string()
        }
        GradeStatus::GuaranteedPass => format!(
            "Aprovação já garantida! Você já acumulou {:.2} pontos (meta {:.1}).",
            summary.earned_points, summary.passing_grade
        ),
        GradeStatus::Passed => format!(
            "Disciplina aprovada com nota final {:.2}!",
            summary.earned_points
        ),
        GradeStatus::Failed => format!(
            "Disciplina encerrada com {:.2} pontos (meta {:.1}).",
            summary.earned_points, summary.passing_grade
        ),
        GradeStatus::Impossible => format!(
            "Mesmo tirando 10,0 em tudo que falta, o máximo alcançável é {:.2} (meta {:.1}).",
            summary.projected_maximum, summary.passing_grade
        ),
        GradeStatus::AtRisk | GradeStatus::OnTrack => {
            let needed = summary.needed_average_on_remaining.unwrap_or(0.0);
            format!(
                "Você precisa de média {:.2} nos {:.0}% restantes para fechar com {:.1}.",
                needed,
                summary.remaining_weight * 100.0,
                summary.passing_grade
            )
        }
    };

    let current_avg_str = summary
        .current_average
        .map(|v| format!("{v:.2}"))
        .unwrap_or_else(|| "—".to_string());
    let needed_str = summary
        .needed_average_on_remaining
        .map(|v| format!("{v:.2}"))
        .unwrap_or_else(|| "—".to_string());

    let metrics_row = row![
        metric_box("Acumulado", format!("{:.2}", summary.earned_points)),
        metric_box("Média parcial", current_avg_str),
        metric_box("Precisa no restante", needed_str),
        metric_box(
            "Mín / Máx",
            format!("{:.2} / {:.2}", summary.projected_minimum, summary.projected_maximum)
        ),
        metric_box(
            "Progresso",
            format!("{:.0}%", (summary.completed_weight * 100.0).clamp(0.0, 100.0))
        ),
    ]
    .spacing(10);

    let pass_card = container(
        column![
            text("Quanto falta para passar")
                .size(16)
                .color(status_color),
            text(headline).size(15).color(theme::TEXT_PRIMARY),
            progress_bar(
                0.0..=100.0,
                (summary.completed_weight * 100.0).clamp(0.0, 100.0) as f32
            )
            .height(8)
            .style(theme::progress_bar_style(status_color)),
            metrics_row,
        ]
        .spacing(12),
    )
    .padding(18)
    .width(Length::Fill)
    .style(theme::tinted_card_style(status_color));

    let by_id: HashMap<Uuid, &Assessment> =
        detail.assessments.iter().map(|a| (a.id, a)).collect();

    let mut tree_col = Column::new().spacing(8);
    if summary.nodes.is_empty() {
        tree_col = tree_col.push(
            container(
                text("Nenhuma avaliação cadastrada nesta disciplina.")
                    .size(13)
                    .color(theme::TEXT_MUTED),
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else {
        for node in &summary.nodes {
            let depth = compute_depth(node.parent_id, &by_id);
            let indent = (depth as u16) * 24;
            let raw_assessment = by_id.get(&node.assessment_id).copied();

            let eff_pct = node.effective_weight * 100.0;
            let kind_str = raw_assessment
                .map(|a| assessment_kind_label(a.kind))
                .unwrap_or("Avaliação");

            let card: Element<'_, Message> = if node.is_group {
                let partial_str = node
                    .computed_score
                    .map(|s| format!("Média parcial: {s:.2}"))
                    .unwrap_or_else(|| "Sem notas ainda".to_string());
                let completion_pct = node.completion_ratio * 100.0;

                container(
                    row![
                        column![
                            text(&node.name).size(15).color(theme::ACCENT_GOLD),
                            text(format!(
                                "{kind_str}  •  Peso local: {:.1}  •  Peso efetivo: {eff_pct:.1}%  •  Concluído: {completion_pct:.0}%  •  {partial_str}",
                                node.weight
                            ))
                            .size(12)
                            .color(theme::TEXT_MUTED),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        button(text("Excluir").size(12))
                            .padding([6, 10])
                            .style(theme::danger_button)
                            .on_press_maybe(
                                (!app.busy).then_some(Message::DeleteAssessment(node.assessment_id))
                            ),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding(12)
                .width(Length::Fill)
                .style(theme::subcard_style)
                .into()
            } else {
                let max_score = raw_assessment.map(|a| a.max_score).unwrap_or(10.0);
                let due_part = raw_assessment
                    .and_then(|a| a.due_date)
                    .map(|d| format!("  •  Data: {}", format_date_br(d)))
                    .unwrap_or_default();
                let notes_opt = raw_assessment.and_then(|a| a.notes.as_deref());

                let score_input_val = app
                    .assessment_score_inputs
                    .get(&node.assessment_id)
                    .map(String::as_str)
                    .unwrap_or("");

                let aid = node.assessment_id;
                let mut left_col = column![
                    text(&node.name).size(14).color(theme::TEXT_PRIMARY),
                    text(format!(
                        "{kind_str}  •  Peso local: {:.1}  •  Peso efetivo: {eff_pct:.1}%  •  Máx: {max_score:.1}{due_part}",
                        node.weight
                    ))
                    .size(12)
                    .color(theme::TEXT_MUTED),
                ]
                .spacing(3)
                .width(Length::Fill);

                if let Some(note) = notes_opt {
                    left_col = left_col.push(text(note).size(11).color(theme::TEXT_MUTED));
                }

                let score_controls = row![
                    text_input("Nota", score_input_val)
                        .on_input(move |v| Message::AssessmentScoreInputChanged(aid, v))
                        .on_submit(Message::SaveAssessmentScore(aid))
                        .style(theme::input_style)
                        .padding(8)
                        .width(Length::Fixed(86.0)),
                    button(text("Salvar").size(12))
                        .padding([8, 12])
                        .style(theme::success_button)
                        .on_press_maybe((!app.busy).then_some(Message::SaveAssessmentScore(aid))),
                    button(text("Limpar").size(12))
                        .padding([8, 10])
                        .style(theme::secondary_button)
                        .on_press_maybe((!app.busy).then_some(Message::ClearAssessmentScore(aid))),
                    button(text("Excluir").size(12))
                        .padding([8, 10])
                        .style(theme::danger_button)
                        .on_press_maybe((!app.busy).then_some(Message::DeleteAssessment(aid))),
                ]
                .spacing(6)
                .align_y(Alignment::Center);

                container(
                    row![left_col, score_controls]
                        .spacing(10)
                        .align_y(Alignment::Center),
                )
                .padding(13)
                .width(Length::Fill)
                .style(theme::card_style)
                .into()
            };

            let row_with_indent = row![Space::with_width(indent), card]
                .width(Length::Fill)
                .align_y(Alignment::Center);

            tree_col = tree_col.push(row_with_indent);
        }
    }

    let mut parent_options = vec![ParentAssessmentOption {
        id: None,
        label: "Raiz (sem grupo pai)".to_string(),
    }];
    for assessment in &detail.assessments {
        parent_options.push(ParentAssessmentOption {
            id: Some(assessment.id),
            label: format!(
                "{} ({})",
                assessment.name,
                assessment_kind_label(assessment.kind)
            ),
        });
    }
    let selected_parent = parent_options
        .iter()
        .find(|opt| opt.id == app.new_assessment_parent_id)
        .cloned()
        .or_else(|| parent_options.first().cloned());

    let new_assessment_form = container(
        column![
            text("Adicionar avaliação customizada")
                .size(16)
                .color(theme::TEXT_PRIMARY),
            row![
                text_input("Nome da avaliação (ex.: Prova Extra)", &app.new_assessment_name)
                    .on_input(Message::NewAssessmentNameChanged)
                    .style(theme::input_style)
                    .padding(9)
                    .width(Length::FillPortion(2)),
                pick_list(
                    &AssessmentKindOption::ALL[..],
                    Some(app.new_assessment_kind),
                    Message::NewAssessmentKindChanged,
                )
                .style(theme::pick_list_style)
                .menu_style(theme::pick_list_menu_style)
                .padding(9)
                .width(Length::FillPortion(1)),
                pick_list(
                    parent_options,
                    selected_parent,
                    Message::NewAssessmentParentChanged,
                )
                .style(theme::pick_list_style)
                .menu_style(theme::pick_list_menu_style)
                .padding(9)
                .width(Length::FillPortion(2)),
            ]
            .spacing(10),
            row![
                text_input("Peso (ex.: 20)", &app.new_assessment_weight)
                    .on_input(Message::NewAssessmentWeightChanged)
                    .style(theme::input_style)
                    .padding(9)
                    .width(Length::Fill),
                text_input("Nota máxima (ex.: 10)", &app.new_assessment_max_score)
                    .on_input(Message::NewAssessmentMaxScoreChanged)
                    .style(theme::input_style)
                    .padding(9)
                    .width(Length::Fill),
                text_input("Data (AAAA-MM-DD, opcional)", &app.new_assessment_due_date)
                    .on_input(Message::NewAssessmentDueDateChanged)
                    .style(theme::input_style)
                    .padding(9)
                    .width(Length::Fill),
            ]
            .spacing(10),
            row![
                text_input("Observações (opcional)", &app.new_assessment_notes)
                    .on_input(Message::NewAssessmentNotesChanged)
                    .style(theme::input_style)
                    .padding(9)
                    .width(Length::Fill),
                button(text("Adicionar avaliação").size(13))
                    .padding([9, 16])
                    .style(theme::primary_button)
                    .on_press_maybe((!app.busy).then_some(Message::CreateAssessment)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(12),
    )
    .padding(18)
    .width(Length::Fill)
    .style(theme::card_style);

    let body = column![
        header,
        horizontal_rule(1),
        pass_card,
        text("Árvore de avaliações")
            .size(18)
            .color(theme::TEXT_PRIMARY),
        tree_col,
        new_assessment_form,
    ]
    .spacing(16)
    .max_width(1100.0)
    .width(Length::Fill);

    let wrapper = container(body)
        .padding(28)
        .width(Length::Fill)
        .center_x(Length::Fill);

    scrollable(wrapper)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn metric_box<'a>(label: &'a str, value: String) -> Element<'a, Message> {
    container(
        column![
            text(label).size(11).color(theme::TEXT_MUTED),
            text(value).size(18).color(theme::TEXT_PRIMARY),
        ]
        .spacing(4),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .style(theme::card_style)
    .into()
}

fn compute_depth(mut parent_id: Option<Uuid>, by_id: &HashMap<Uuid, &Assessment>) -> usize {
    let mut depth = 0usize;
    let mut guard = 0usize;
    while let Some(pid) = parent_id {
        if guard > 16 {
            break;
        }
        guard += 1;
        depth += 1;
        parent_id = by_id.get(&pid).and_then(|a| a.parent_id);
    }
    depth
}
