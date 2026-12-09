use std::collections::{HashMap, HashSet};

use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, progress_bar, row, scrollable,
    text, Column, Row, Space,
};
use iced::{Alignment, Color, Element, Length};
use shared::dto::SubjectDashboardItem;
use shared::priority::{PrioritizedTask, PriorityBucket};
use uuid::Uuid;

use crate::ui::{
    format_datetime_br, grade_status_color, grade_status_label, next_task_status,
    next_task_status_action_label, parse_hex_color, preview_description, task_kind_color,
    task_kind_label, task_status_color, task_status_label, theme,
};
use crate::{App, Message, Tab};

pub fn view(app: &App) -> Element<'_, Message> {
    let Some(dashboard) = &app.today_dashboard else {
        return container(
            column![
                text("Hoje (Foco)").size(26).color(theme::TEXT_PRIMARY),
                text("Carregando painel do dia...")
                    .size(14)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(8),
        )
        .padding(28)
        .into();
    };

    let semester_badge = match &dashboard.active_semester {
        Some(sem) => container(text(format!("Semestre {}", sem.name)).size(12))
            .padding([5, 12])
            .style(theme::badge_style(theme::ACCENT_GOLD)),
        None => container(text("Sem semestre ativo").size(12))
            .padding([5, 12])
            .style(theme::badge_style(theme::TEXT_MUTED)),
    };

    let header = row![
        column![
            text("Hoje (Foco)").size(26).color(theme::TEXT_PRIMARY),
            text(format!(
                "Sincronizado em {}",
                format_datetime_br(dashboard.generated_at)
            ))
            .size(13)
            .color(theme::TEXT_MUTED),
        ]
        .spacing(4),
        horizontal_space(),
        semester_badge,
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut subject_names: HashMap<Uuid, String> = HashMap::new();
    let mut subject_colors: HashMap<Uuid, Color> = HashMap::new();
    for item in dashboard.subjects.iter().chain(app.subjects.iter()) {
        subject_names.insert(item.subject.id, item.subject.name.clone());
        let color =
            parse_hex_color(item.subject.color_hex.as_deref()).unwrap_or(theme::ACCENT_BLUE);
        subject_colors.insert(item.subject.id, color);
    }

    let overdue: Vec<&PrioritizedTask> = dashboard
        .prioritized_tasks
        .iter()
        .filter(|t| t.bucket == PriorityBucket::Overdue)
        .collect();
    let today: Vec<&PrioritizedTask> = dashboard
        .prioritized_tasks
        .iter()
        .filter(|t| t.bucket == PriorityBucket::Today)
        .collect();
    let next_7: Vec<&PrioritizedTask> = dashboard
        .prioritized_tasks
        .iter()
        .filter(|t| t.bucket == PriorityBucket::Next7Days)
        .collect();
    let later: Vec<&PrioritizedTask> = dashboard
        .prioritized_tasks
        .iter()
        .filter(|t| matches!(t.bucket, PriorityBucket::Later | PriorityBucket::Backlog))
        .collect();
    let completed_count = dashboard
        .prioritized_tasks
        .iter()
        .filter(|t| t.bucket == PriorityBucket::Completed)
        .count();

    let kpi_row = row![
        kpi_card(
            "Atrasadas",
            overdue.len().to_string(),
            if overdue.is_empty() {
                theme::ACCENT_GREEN
            } else {
                theme::ACCENT_RED
            }
        ),
        kpi_card("Para hoje", today.len().to_string(), theme::ACCENT_GOLD),
        kpi_card(
            "Próximos 7 dias",
            next_7.len().to_string(),
            theme::ACCENT_BLUE
        ),
        kpi_card(
            "Disciplinas ativas",
            dashboard.subjects.len().to_string(),
            theme::ACCENT_PURPLE
        ),
    ]
    .spacing(12)
    .width(Length::Fill);

    let mut tasks_col = column![
        row![
            text("O que fazer hoje")
                .size(18)
                .color(theme::TEXT_PRIMARY),
            horizontal_space(),
            button(text("+ Gerenciar tarefas").size(12))
                .padding([6, 12])
                .style(theme::secondary_button)
                .on_press(Message::SelectTab(Tab::Tasks)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12);

    if overdue.is_empty() && today.is_empty() && next_7.is_empty() && later.is_empty() {
        tasks_col = tasks_col.push(
            container(
                column![
                    text("Nenhuma tarefa pendente no momento.")
                        .size(15)
                        .color(theme::TEXT_PRIMARY),
                    text(format!(
                        "Tarefas concluídas registradas: {completed_count}. Adicione novas na aba Todas as Tarefas."
                    ))
                    .size(13)
                    .color(theme::TEXT_MUTED),
                ]
                .spacing(6),
            )
            .padding(18)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else {
        if !overdue.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Atrasadas",
                theme::ACCENT_RED,
                &overdue,
                &subject_names,
                &subject_colors,
                &app.expanded_task_ids,
                app.busy,
            ));
        }
        if !today.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Hoje",
                theme::ACCENT_GOLD,
                &today,
                &subject_names,
                &subject_colors,
                &app.expanded_task_ids,
                app.busy,
            ));
        }
        if !next_7.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Próximos 7 dias",
                theme::ACCENT_BLUE,
                &next_7,
                &subject_names,
                &subject_colors,
                &app.expanded_task_ids,
                app.busy,
            ));
        }
        if !later.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Depois",
                theme::TEXT_MUTED,
                &later,
                &subject_names,
                &subject_colors,
                &app.expanded_task_ids,
                app.busy,
            ));
        }
        if completed_count > 0 {
            tasks_col = tasks_col.push(
                container(
                    text(format!("Tarefas concluídas: {completed_count}"))
                        .size(12)
                        .color(theme::ACCENT_GREEN),
                )
                .padding([4, 10])
                .style(theme::badge_style(theme::ACCENT_GREEN)),
            );
        }
    }

    let subjects_section = subject_summary_section(&dashboard.subjects, app.busy);

    let inner = column![
        header,
        kpi_row,
        horizontal_rule(1),
        tasks_col,
        Space::with_height(6),
        subjects_section,
    ]
    .spacing(18)
    .max_width(1100.0)
    .width(Length::Fill);

    let wrapper = container(inner)
        .padding(28)
        .width(Length::Fill)
        .center_x(Length::Fill);

    scrollable(wrapper)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn kpi_card<'a>(label: &'a str, value: String, accent: Color) -> Element<'a, Message> {
    container(
        column![
            row![
                container(Space::with_width(8).height(8))
                    .width(Length::Fixed(8.0))
                    .height(Length::Fixed(8.0))
                    .style(theme::color_dot_style(accent)),
                text(label).size(12).color(theme::TEXT_MUTED),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(value).size(26).color(theme::TEXT_PRIMARY),
        ]
        .spacing(6),
    )
    .padding([14, 16])
    .width(Length::Fill)
    .style(theme::kpi_card_style(accent))
    .into()
}

fn bucket_section<'a>(
    title: &'a str,
    accent: Color,
    items: &[&'a PrioritizedTask],
    subject_names: &HashMap<Uuid, String>,
    subject_colors: &HashMap<Uuid, Color>,
    expanded_ids: &HashSet<Uuid>,
    busy: bool,
) -> Element<'a, Message> {
    let header = row![
        container(text(format!("{} ({})", title, items.len())).size(12))
            .padding([4, 12])
            .style(theme::badge_style(accent)),
    ]
    .align_y(Alignment::Center);

    let mut list = Column::new().spacing(10);
    for item in items {
        list = list.push(task_card(
            item,
            subject_names,
            subject_colors,
            expanded_ids.contains(&item.task.id),
            busy,
        ));
    }

    column![header, list].spacing(10).width(Length::Fill).into()
}

fn task_card<'a>(
    item: &'a PrioritizedTask,
    subject_names: &HashMap<Uuid, String>,
    subject_colors: &HashMap<Uuid, Color>,
    expanded: bool,
    busy: bool,
) -> Element<'a, Message> {
    let task = &item.task;
    let next_status = next_task_status(task.status);
    let action_label = next_task_status_action_label(task.status);

    let due_text = match task.due_at {
        Some(dt) => format!("Vencimento: {}", format_datetime_br(dt)),
        None => "Sem prazo".to_string(),
    };

    let subject_name = task
        .subject_id
        .and_then(|sid| subject_names.get(&sid))
        .cloned();
    let subject_color = task
        .subject_id
        .and_then(|sid| subject_colors.get(&sid).copied())
        .unwrap_or(theme::ACCENT_BLUE);

    let mut meta_parts = vec![
        due_text,
        format!("Esforço {}/5", task.effort),
        format!("Score {:.0}", item.score),
    ];
    if let Some(name) = subject_name {
        meta_parts.insert(0, name);
    }

    let kind_badge = container(text(task_kind_label(task.kind)).size(11))
        .padding([3, 9])
        .style(theme::badge_style(task_kind_color(task.kind)));

    let status_badge = container(text(task_status_label(task.status)).size(11))
        .padding([3, 9])
        .style(theme::badge_style(task_status_color(task.status)));

    let toggle_btn = button(text(action_label).size(13))
        .padding([7, 14])
        .style(theme::primary_button)
        .on_press_maybe((!busy).then_some(Message::SetTaskStatus(task.id, next_status)));

    let title_row = row![
        container(Space::with_width(10).height(10))
            .width(Length::Fixed(10.0))
            .height(Length::Fixed(10.0))
            .style(theme::color_dot_style(subject_color)),
        text(&task.title).size(16).color(theme::TEXT_PRIMARY),
        kind_badge,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut right_actions = Row::new().spacing(8).align_y(Alignment::Center);
    if task.description.is_some() {
        let label = if expanded {
            "Ocultar instruções"
        } else {
            "Ver instruções"
        };
        right_actions = right_actions.push(
            button(text(label).size(12))
                .padding([6, 10])
                .style(theme::secondary_button)
                .on_press(Message::ToggleTaskDetails(task.id)),
        );
    }
    right_actions = right_actions.push(status_badge);
    right_actions = right_actions.push(toggle_btn);

    let top_row = row![
        column![
            title_row,
            text(meta_parts.join("  •  "))
                .size(12)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(5)
        .width(Length::Fill),
        right_actions,
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut card_col = column![top_row].spacing(10);

    if let Some(desc) = &task.description {
        if expanded {
            card_col = card_col.push(
                container(text(desc).size(13).color(theme::TEXT_PRIMARY))
                    .padding(12)
                    .width(Length::Fill)
                    .style(theme::subcard_style),
            );
        } else {
            card_col = card_col.push(
                text(preview_description(desc))
                    .size(12)
                    .color(theme::TEXT_MUTED),
            );
        }
    }

    if !item.reasons.is_empty() {
        let mut reason_rows = Column::new().spacing(6);
        for chunk in item.reasons.chunks(4) {
            let mut badges = Row::new().spacing(6);
            for reason in chunk {
                badges = badges.push(
                    container(text(reason).size(11))
                        .padding([3, 9])
                        .style(theme::badge_style(theme::ACCENT_PURPLE)),
                );
            }
            reason_rows = reason_rows.push(badges);
        }
        card_col = card_col.push(reason_rows);
    }

    container(card_col)
        .padding(16)
        .width(Length::Fill)
        .style(theme::card_style)
        .into()
}

fn subject_summary_section<'a>(
    subjects: &'a [SubjectDashboardItem],
    busy: bool,
) -> Element<'a, Message> {
    let mut section = column![
        row![
            text("Disciplinas do semestre")
                .size(18)
                .color(theme::TEXT_PRIMARY),
            horizontal_space(),
            button(text("Ver todas & calcular notas").size(12))
                .padding([6, 12])
                .style(theme::secondary_button)
                .on_press(Message::SelectTab(Tab::Subjects)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(10);

    if subjects.is_empty() {
        section = section.push(
            container(
                text("Nenhuma disciplina cadastrada no semestre ativo.")
                    .size(13)
                    .color(theme::TEXT_MUTED),
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::card_style),
        );
        return section.into();
    }

    let mut list = Column::new().spacing(10);
    for item in subjects {
        let summary = &item.grade_summary;
        let status_color = grade_status_color(summary.status);
        let status_label = grade_status_label(summary.status);
        let dot_color =
            parse_hex_color(item.subject.color_hex.as_deref()).unwrap_or(status_color);

        let needed_text = match summary.needed_average_on_remaining {
            Some(needed) if needed <= 0.0 => "Meta já atingida!".to_string(),
            Some(needed) => format!("Precisa de {needed:.2} no restante"),
            None => format!("Nota final: {:.2}", summary.earned_points),
        };

        let avg_text = match summary.current_average {
            Some(avg) => format!("Média parcial: {avg:.2}"),
            None => "Sem notas lançadas".to_string(),
        };

        let title = match &item.subject.code {
            Some(code) => format!("{} ({})", item.subject.name, code),
            None => item.subject.name.clone(),
        };

        let progress_pct = (summary.completed_weight * 100.0).clamp(0.0, 100.0);

        let card_col = column![
            row![
                container(Space::with_width(10).height(10))
                    .width(Length::Fixed(10.0))
                    .height(Length::Fixed(10.0))
                    .style(theme::color_dot_style(dot_color)),
                column![
                    text(title).size(15).color(theme::TEXT_PRIMARY),
                    text(format!(
                        "{avg_text}  •  Acumulado: {:.2}/{:.1}  •  {needed_text}",
                        summary.earned_points, summary.passing_grade
                    ))
                    .size(12)
                    .color(theme::TEXT_MUTED),
                ]
                .spacing(3)
                .width(Length::Fill),
                container(text(status_label).size(11))
                    .padding([4, 10])
                    .style(theme::badge_style(status_color)),
                button(text("Abrir notas").size(12))
                    .padding([7, 12])
                    .style(theme::secondary_button)
                    .on_press_maybe((!busy).then_some(Message::OpenSubject(item.subject.id))),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            progress_bar(0.0..=100.0, progress_pct as f32)
                .height(6)
                .style(theme::progress_bar_style(status_color)),
        ]
        .spacing(10);

        list = list.push(
            container(card_col)
                .padding(14)
                .width(Length::Fill)
                .style(theme::card_style),
        );
    }

    section.push(list).into()
}
