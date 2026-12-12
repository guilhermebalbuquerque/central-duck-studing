use std::collections::HashMap;

use iced::widget::{
    button, checkbox, column, container, horizontal_rule, horizontal_space, pick_list,
    progress_bar, row, scrollable, text, text_input, Column, Row, Space,
};
use iced::{Alignment, Element, Length};
use shared::dto::SubjectAssessmentsResponse;
use shared::grades::{
    calculate_subject_grades, needed_average_for_target, GradeStatus, SubjectGradeSummary,
};
use shared::models::Assessment;
use uuid::Uuid;

use crate::ui::theme::{Farol, Palette};
use crate::ui::{
    assessment_kind_label, farol_indicator, format_date_br, grade_farol, parse_f64_pt,
    parse_hex_color, theme, AssessmentKindOption, ParentAssessmentOption, PresetOption,
};
use crate::{App, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let p = theme::palette_from_flag(app.theme_is_light);
    if let Some(detail) = &app.opened_subject {
        return view_subject_detail(app, detail, p);
    }
    view_overview(app, p)
}

fn view_overview(app: &App, p: Palette) -> Element<'_, Message> {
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
                .font(theme::font_bold())
                .color(p.text_primary),
            text("Gerencie semestres, presets de avaliação e acompanhe o farol de aprovação")
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        button(text(sem_btn_label).size(12))
            .padding([8, 12])
            .style(theme::segmented_button(app.show_new_semester_form))
            .on_press(Message::ToggleNewSemesterForm),
        button(text(sub_btn_label).size(12))
            .padding([8, 12])
            .style(theme::primary_button)
            .on_press(Message::ToggleNewSubjectForm),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut semester_chips = Row::new().spacing(8).align_y(Alignment::Center);
    if app.semesters.is_empty() {
        semester_chips = semester_chips.push(
            text("Nenhum semestre cadastrado.")
                .size(13)
                .color(p.text_muted),
        );
    } else {
        for sem in &app.semesters {
            let selected = app.selected_semester_id == Some(sem.id);
            let mut chip_content = Row::new().spacing(6).align_y(Alignment::Center);
            if sem.is_active {
                chip_content = chip_content.push(
                    container(Space::with_width(7).height(7))
                        .width(Length::Fixed(7.0))
                        .height(Length::Fixed(7.0))
                        .style(theme::color_dot_style(p.farol_green)),
                );
            }
            let chip_label = if sem.is_active {
                format!("{} (Ativo)", sem.name)
            } else {
                sem.name.clone()
            };
            chip_content = chip_content.push(text(chip_label).size(13));

            semester_chips = semester_chips.push(
                button(chip_content)
                    .padding([7, 12])
                    .style(theme::segmented_button(selected))
                    .on_press_maybe((!app.busy).then_some(Message::SelectSemester(sem.id))),
            );
        }
    }

    let mut body = column![
        header,
        horizontal_rule(1),
        row![
            text("Semestres:").size(13).color(p.text_muted),
            semester_chips,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    ]
    .spacing(16)
    .max_width(1040.0)
    .width(Length::Fill);

    if app.show_new_semester_form {
        let new_semester_form = container(
            column![
                text("Novo semestre")
                    .size(15)
                    .font(theme::font_semibold())
                    .color(p.text_primary),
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
                        .padding([8, 14])
                        .style(theme::primary_button)
                        .on_press_maybe((!app.busy).then_some(Message::CreateSemester)),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            ]
            .spacing(12),
        )
        .padding(16)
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
                    .size(15)
                    .font(theme::font_semibold())
                    .color(p.text_primary),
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
                        text("Preset de avaliações").size(12).color(p.text_muted),
                        preset_picker,
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(2)),
                    column![
                        text("Média de aprovação").size(12).color(p.text_muted),
                        text_input("6.0", &app.new_subject_passing_grade)
                            .on_input(Message::NewSubjectPassingGradeChanged)
                            .style(theme::input_style)
                            .padding(9)
                            .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(1)),
                    button(text("Criar disciplina").size(13))
                        .padding([9, 16])
                        .style(theme::primary_button)
                        .on_press_maybe(can_create_subject.then_some(Message::CreateSubject)),
                ]
                .spacing(10)
                .align_y(Alignment::End),
            ]
            .spacing(12),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::card_style);

        body = body.push(new_subject_form);
    }

    let mut subjects_col = Column::new().spacing(10);
    if app.subjects.is_empty() {
        subjects_col = subjects_col.push(
            container(
                text("Nenhuma disciplina neste semestre. Clique em \"+ Nova disciplina\" acima.")
                    .size(13)
                    .color(p.text_muted),
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else {
        for item in &app.subjects {
            let summary = &item.grade_summary;
            let (farol, farol_label) = grade_farol(summary.status);
            let dot_color = parse_hex_color(item.subject.color_hex.as_deref())
                .unwrap_or_else(|| theme::farol_color(farol, p));

            let title = match &item.subject.code {
                Some(code) => format!("{} ({})", item.subject.name, code),
                None => item.subject.name.clone(),
            };

            let progress_pct = (summary.completed_weight * 100.0).clamp(0.0, 100.0);
            let needed_str = match summary.needed_average_on_remaining {
                Some(n) if n <= 0.0 => "Meta já garantida".to_string(),
                Some(n) => format!("Falta média {n:.2} no restante"),
                None => format!("Nota final: {:.2}", summary.earned_points),
            };

            let card_inner = column![
                row![
                    container(Space::with_width(8).height(8))
                        .width(Length::Fixed(8.0))
                        .height(Length::Fixed(8.0))
                        .style(theme::color_dot_style(dot_color)),
                    column![
                        text(title)
                            .size(15)
                            .font(theme::font_semibold())
                            .color(p.text_primary),
                        text(format!(
                            "Meta: {:.1}  |  Acumulado: {:.2}  |  Concluído: {:.0}%  |  {needed_str}",
                            item.subject.passing_grade,
                            summary.earned_points,
                            progress_pct
                        ))
                        .size(12)
                        .color(p.text_muted),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    farol_indicator(farol, farol_label, p),
                    button(text("Ver notas").size(12))
                        .padding([7, 12])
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
                    .height(5)
                    .style(theme::progress_bar_style(if summary.completed_weight > 0.0 {
                        farol
                    } else {
                        Farol::Neutral
                    })),
            ]
            .spacing(10);

            let card_row = row![
                container(Space::with_width(4).height(42))
                    .width(Length::Fixed(4.0))
                    .style(theme::farol_strip_style(farol)),
                card_inner.width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            subjects_col = subjects_col.push(
                container(card_row)
                    .padding([12, 14])
                    .width(Length::Fill)
                    .style(theme::card_style),
            );
        }
    }

    body = body.push(
        text(format!("Disciplinas ({})", app.subjects.len()))
            .size(16)
            .font(theme::font_semibold())
            .color(p.text_primary),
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

fn compute_simulated_summary(
    assessments: &[Assessment],
    sim_inputs: &HashMap<Uuid, String>,
    passing_grade: f64,
) -> SubjectGradeSummary {
    let simulated: Vec<Assessment> = assessments
        .iter()
        .map(|a| {
            let mut copy = a.clone();
            if let Some(raw) = sim_inputs.get(&a.id) {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    copy.score = None;
                } else if let Ok(v) = parse_f64_pt(trimmed) {
                    if v >= 0.0 {
                        copy.score = Some(v.min(copy.max_score));
                    }
                }
            }
            copy
        })
        .collect();
    calculate_subject_grades(&simulated, passing_grade)
}

fn view_subject_detail<'a>(
    app: &'a App,
    detail: &'a SubjectAssessmentsResponse,
    p: Palette,
) -> Element<'a, Message> {
    let subject = &detail.subject;
    let sim_active = app.grade_sim_active;
    let simulated_summary = if sim_active {
        Some(compute_simulated_summary(
            &detail.assessments,
            &app.grade_sim_inputs,
            subject.passing_grade,
        ))
    } else {
        None
    };
    let summary = simulated_summary.as_ref().unwrap_or(&detail.grade_summary);
    let (farol, farol_label) = grade_farol(summary.status);
    let farol_accent = theme::farol_color(farol, p);

    let title = match &subject.code {
        Some(code) => format!("{} ({})", subject.name, code),
        None => subject.name.clone(),
    };

    let sim_toggle_btn = button(
        text(if sim_active {
            "Sair da simulação"
        } else {
            "Simular notas"
        })
        .size(12),
    )
    .padding([7, 13])
    .style(if sim_active {
        theme::primary_button
    } else {
        theme::secondary_button
    })
    .on_press(Message::ToggleGradeSimulation);

    let header = row![
        button(text("< Voltar").size(13))
            .padding([7, 12])
            .style(theme::secondary_button)
            .on_press(Message::CloseSubjectDetail),
        column![
            text(title)
                .size(22)
                .font(theme::font_bold())
                .color(p.text_primary),
            text(format!(
                "Média mínima de aprovação: {:.1}",
                subject.passing_grade
            ))
            .size(12)
            .color(p.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        sim_toggle_btn,
        farol_indicator(farol, farol_label, p),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let headline = match summary.status {
        GradeStatus::NoAssessments => {
            "Cadastre avaliações abaixo para acompanhar sua média.".to_string()
        }
        GradeStatus::GuaranteedPass => format!(
            "Aprovação garantida! Você já acumulou {:.2} pontos (meta {:.1}).",
            summary.earned_points, summary.passing_grade
        ),
        GradeStatus::Passed => format!(
            "Disciplina aprovada com nota final {:.2}.",
            summary.earned_points
        ),
        GradeStatus::Failed => format!(
            "Disciplina encerrada com {:.2} pontos (meta {:.1}).",
            summary.earned_points, summary.passing_grade
        ),
        GradeStatus::Impossible => format!(
            "Mesmo tirando 10,0 no restante, o máximo alcançável é {:.2} (meta {:.1}).",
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
        .unwrap_or_else(|| "-".to_string());
    let needed_str = summary
        .needed_average_on_remaining
        .map(|v| format!("{v:.2}"))
        .unwrap_or_else(|| "-".to_string());

    let metrics_row = row![
        metric_box("Acumulado", format!("{:.2}", summary.earned_points), p),
        metric_box("Média parcial", current_avg_str, p),
        metric_box("Precisa no restante", needed_str, p),
        metric_box(
            "Mín / Máx",
            format!(
                "{:.2} / {:.2}",
                summary.projected_minimum, summary.projected_maximum
            ),
            p
        ),
        metric_box(
            "Progresso",
            format!("{:.0}%", (summary.completed_weight * 100.0).clamp(0.0, 100.0)),
            p
        ),
    ]
    .spacing(10);

    let pass_title = if sim_active {
        "Simulação - Quanto falta para passar"
    } else {
        "Quanto falta para passar"
    };

    let mut pass_col = column![
        text(pass_title)
            .size(15)
            .font(theme::font_semibold())
            .color(farol_accent),
        text(headline).size(14).color(p.text_primary),
        progress_bar(
            0.0..=100.0,
            (summary.completed_weight * 100.0).clamp(0.0, 100.0) as f32
        )
        .height(6)
        .style(theme::progress_bar_style(farol)),
        metrics_row,
    ]
    .spacing(10);

    if !sim_active && !matches!(summary.status, GradeStatus::NoAssessments) {
        pass_col = pass_col.push(
            text("Lembrando: quanto melhor a sua nota, melhor - não se acomode com a média mínima.")
                .size(12)
                .color(p.text_muted),
        );
    }

    let pass_card = container(pass_col)
        .padding(16)
        .width(Length::Fill)
        .style(theme::banner_style(farol));

    let sim_card_opt: Option<Element<'_, Message>> = if sim_active {
        let mut sim_col = column![
            row![
                column![
                    text("Modo Simulação (suas notas reais não são alteradas)")
                        .size(14)
                        .font(theme::font_semibold())
                        .color(p.text_primary),
                    text("Lembrando: quanto melhor a sua nota, melhor - não se acomode apenas com a média mínima!")
                        .size(13)
                        .font(theme::font_semibold())
                        .color(p.farol_yellow),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(text("Restaurar notas reais").size(12))
                    .padding([7, 12])
                    .style(theme::secondary_button)
                    .on_press(Message::ResetGradeSimulation),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(10);

        if summary.remaining_weight > 1e-6 {
            let mut goals_row = Row::new().spacing(10);
            for target in [7.5_f64, 8.5_f64, 9.5_f64] {
                let goal_val = match needed_average_for_target(summary, target) {
                    Some(v) if v <= 0.0 => "Já garantida".to_string(),
                    Some(v) => format!("Precisa {v:.2}"),
                    None => "Inalcançável".to_string(),
                };
                goals_row = goals_row.push(metric_box(
                    if target == 7.5 {
                        "Para fechar com 7.5"
                    } else if target == 8.5 {
                        "Para fechar com 8.5"
                    } else {
                        "Para fechar com 9.5"
                    },
                    goal_val,
                    p,
                ));
            }
            sim_col = sim_col.push(goals_row);
        }

        Some(
            container(sim_col)
                .padding(14)
                .width(Length::Fill)
                .style(theme::banner_style(Farol::Yellow))
                .into(),
        )
    } else {
        None
    };

    let by_id: HashMap<Uuid, &Assessment> =
        detail.assessments.iter().map(|a| (a.id, a)).collect();

    let mut tree_col = Column::new().spacing(8);
    if summary.nodes.is_empty() {
        tree_col = tree_col.push(
            container(
                text("Nenhuma avaliação cadastrada nesta disciplina.")
                    .size(13)
                    .color(p.text_muted),
            )
            .padding(14)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else {
        for node in &summary.nodes {
            let depth = compute_depth(node.parent_id, &by_id);
            let indent = (depth as u16) * 22;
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

                let mut group_row = row![
                    column![
                        text(node.name.clone())
                            .size(14)
                            .font(theme::font_semibold())
                            .color(p.text_primary),
                        text(format!(
                            "{kind_str}  |  Peso local: {:.1}  |  Peso efetivo: {eff_pct:.1}%  |  Concluído: {completion_pct:.0}%  |  {partial_str}",
                            node.weight
                        ))
                        .size(12)
                        .color(p.text_muted),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center);

                if !sim_active {
                    group_row = group_row.push(
                        button(text("Excluir").size(12))
                            .padding([6, 10])
                            .style(theme::danger_button)
                            .on_press_maybe(
                                (!app.busy).then_some(Message::DeleteAssessment(node.assessment_id))
                            ),
                    );
                }

                container(group_row)
                    .padding(12)
                    .width(Length::Fill)
                    .style(theme::subcard_style)
                    .into()
            } else {
                let max_score = raw_assessment.map(|a| a.max_score).unwrap_or(10.0);
                let due_part = raw_assessment
                    .and_then(|a| a.due_date)
                    .map(|d| format!("  |  Data: {}", format_date_br(d)))
                    .unwrap_or_default();
                let notes_opt = raw_assessment.and_then(|a| a.notes.as_deref());

                let aid = node.assessment_id;
                let mut left_col = column![
                    text(node.name.clone())
                        .size(14)
                        .font(theme::font_semibold())
                        .color(p.text_primary),
                    text(format!(
                        "{kind_str}  |  Peso local: {:.1}  |  Peso efetivo: {eff_pct:.1}%  |  Máx: {max_score:.1}{due_part}",
                        node.weight
                    ))
                    .size(12)
                    .color(p.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill);

                if let Some(note) = notes_opt {
                    left_col = left_col.push(text(note).size(11).color(p.text_muted));
                }

                let score_controls: Element<'_, Message> = if sim_active {
                    let sim_val = app
                        .grade_sim_inputs
                        .get(&aid)
                        .map(String::as_str)
                        .unwrap_or("");
                    let real_val = app
                        .assessment_score_inputs
                        .get(&aid)
                        .map(String::as_str)
                        .unwrap_or("");
                    let changed = sim_val.trim() != real_val.trim();

                    let mut sim_row = row![
                        text_input("Simular", sim_val)
                            .on_input(move |v| Message::GradeSimInputChanged(aid, v))
                            .style(theme::input_style)
                            .padding(7)
                            .width(Length::Fixed(92.0)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center);

                    if changed {
                        sim_row = sim_row.push(
                            text("Simulada")
                                .size(11)
                                .font(theme::font_semibold())
                                .color(p.farol_yellow),
                        );
                    }
                    sim_row.into()
                } else {
                    let score_input_val = app
                        .assessment_score_inputs
                        .get(&aid)
                        .map(String::as_str)
                        .unwrap_or("");

                    row![
                        text_input("Nota", score_input_val)
                            .on_input(move |v| Message::AssessmentScoreInputChanged(aid, v))
                            .on_submit(Message::SaveAssessmentScore(aid))
                            .style(theme::input_style)
                            .padding(7)
                            .width(Length::Fixed(84.0)),
                        button(text("Salvar").size(12))
                            .padding([7, 11])
                            .style(theme::success_button)
                            .on_press_maybe((!app.busy).then_some(Message::SaveAssessmentScore(aid))),
                        button(text("Limpar").size(12))
                            .padding([7, 10])
                            .style(theme::secondary_button)
                            .on_press_maybe((!app.busy).then_some(Message::ClearAssessmentScore(aid))),
                        button(text("Excluir").size(12))
                            .padding([7, 10])
                            .style(theme::danger_button)
                            .on_press_maybe((!app.busy).then_some(Message::DeleteAssessment(aid))),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into()
                };

                container(
                    row![left_col, score_controls]
                        .spacing(10)
                        .align_y(Alignment::Center),
                )
                .padding(12)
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
                .size(15)
                .font(theme::font_semibold())
                .color(p.text_primary),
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
                    .padding([9, 14])
                    .style(theme::primary_button)
                    .on_press_maybe((!app.busy).then_some(Message::CreateAssessment)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_style);

    let mut body = column![header, horizontal_rule(1)]
        .spacing(14)
        .max_width(1040.0)
        .width(Length::Fill);

    if let Some(sim_card) = sim_card_opt {
        body = body.push(sim_card);
    }
    body = body.push(pass_card);
    body = body.push(
        text(if sim_active {
            "Avaliações (digite notas hipotéticas abaixo)"
        } else {
            "Avaliações"
        })
        .size(16)
        .font(theme::font_semibold())
        .color(p.text_primary),
    );
    body = body.push(tree_col);
    if !sim_active {
        body = body.push(new_assessment_form);
    }

    let wrapper = container(body)
        .padding(28)
        .width(Length::Fill)
        .center_x(Length::Fill);

    scrollable(wrapper)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn metric_box<'a>(label: &'a str, value: String, p: Palette) -> Element<'a, Message> {
    container(
        column![
            text(label).size(11).color(p.text_muted),
            text(value)
                .size(17)
                .font(theme::font_semibold())
                .color(p.text_primary),
        ]
        .spacing(3),
    )
    .padding([8, 10])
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
