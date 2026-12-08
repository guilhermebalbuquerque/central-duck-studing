use std::collections::HashMap;

use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, row, scrollable, text, Column,
    Row, Space,
};
use iced::{Alignment, Color, Element, Length};
use shared::dto::SubjectDashboardItem;
use shared::priority::{PrioritizedTask, PriorityBucket};
use uuid::Uuid;

use crate::ui::{
    format_datetime_br, grade_status_color, grade_status_label, next_task_status,
    next_task_status_action_label, task_kind_label, task_status_color, task_status_label, theme,
};
use crate::{App, Message};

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
        .padding(24)
        .into();
    };

    let semester_label = match &dashboard.active_semester {
        Some(sem) => format!("Semestre ativo: {}", sem.name),
        None => "Nenhum semestre ativo — crie um na aba Disciplinas & Notas".to_string(),
    };

    let header = row![
        column![
            text("Hoje (Foco)").size(26).color(theme::TEXT_PRIMARY),
            text(semester_label).size(14).color(theme::TEXT_MUTED),
        ]
        .spacing(4),
        horizontal_space(),
        text(format!(
            "Atualizado em {}",
            dashboard.generated_at.format("%d/%m/%Y %H:%M UTC")
        ))
        .size(12)
        .color(theme::TEXT_MUTED),
    ]
    .align_y(Alignment::Center);

    let subject_names: HashMap<Uuid, String> = dashboard
        .subjects
        .iter()
        .map(|item| (item.subject.id, item.subject.name.clone()))
        .chain(
            app.subjects
                .iter()
                .map(|item| (item.subject.id, item.subject.name.clone())),
        )
        .collect();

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

    let mut tasks_col = column![
        text("Fila priorizada de tarefas")
            .size(18)
            .color(theme::TEXT_PRIMARY),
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
            .padding(16)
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
                app.busy,
            ));
        }
        if !today.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Hoje",
                theme::ACCENT_AMBER,
                &today,
                &subject_names,
                app.busy,
            ));
        }
        if !next_7.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Próximos 7 dias",
                theme::ACCENT_BLUE,
                &next_7,
                &subject_names,
                app.busy,
            ));
        }
        if !later.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Depois",
                theme::TEXT_MUTED,
                &later,
                &subject_names,
                app.busy,
            ));
        }
        if completed_count > 0 {
            tasks_col = tasks_col.push(
                text(format!("Concluídas: {completed_count}"))
                    .size(13)
                    .color(theme::ACCENT_GREEN),
            );
        }
    }

    let subjects_section = subject_summary_section(&dashboard.subjects, app.busy);

    let body = column![
        header,
        horizontal_rule(1),
        subjects_section,
        Space::with_height(4),
        tasks_col,
    ]
    .spacing(16)
    .padding(24)
    .width(Length::Fill);

    scrollable(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn bucket_section<'a>(
    title: &'a str,
    accent: Color,
    items: &[&'a PrioritizedTask],
    subject_names: &HashMap<Uuid, String>,
    busy: bool,
) -> Element<'a, Message> {
    let header = row![
        container(text(format!("{} ({})", title, items.len())).size(13))
            .padding([4, 10])
            .style(theme::badge_style(accent)),
    ]
    .align_y(Alignment::Center);

    let mut list = Column::new().spacing(8);
    for item in items {
        list = list.push(task_card(item, subject_names, busy));
    }

    column![header, list].spacing(8).width(Length::Fill).into()
}

fn task_card<'a>(
    item: &'a PrioritizedTask,
    subject_names: &HashMap<Uuid, String>,
    busy: bool,
) -> Element<'a, Message> {
    let task = &item.task;
    let next_status = next_task_status(task.status);
    let action_label = next_task_status_action_label(task.status);

    let due_text = match task.due_at {
        Some(dt) => format!("Prazo: {}", format_datetime_br(dt)),
        None => "Sem prazo".to_string(),
    };

    let mut meta_parts = vec![
        task_kind_label(task.kind).to_string(),
        due_text,
        format!("Esforço {}/5", task.effort),
        format!("Prioridade {:.0}", item.score),
    ];

    if let Some(sid) = task.subject_id {
        if let Some(name) = subject_names.get(&sid) {
            meta_parts.insert(0, name.clone());
        }
    }

    let status_badge = container(text(task_status_label(task.status)).size(12))
        .padding([3, 8])
        .style(theme::badge_style(task_status_color(task.status)));

    let toggle_btn = button(text(action_label).size(13))
        .padding([6, 12])
        .style(button::primary)
        .on_press_maybe((!busy).then_some(Message::SetTaskStatus(task.id, next_status)));

    let top_row = row![
        column![
            text(&task.title).size(15).color(theme::TEXT_PRIMARY),
            text(meta_parts.join("  •  "))
                .size(12)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(4)
        .width(Length::Fill),
        status_badge,
        toggle_btn,
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut card_col = column![top_row].spacing(8);

    if !item.reasons.is_empty() {
        let mut reason_rows = Column::new().spacing(6);
        for chunk in item.reasons.chunks(4) {
            let mut badges = Row::new().spacing(6);
            for reason in chunk {
                badges = badges.push(
                    container(text(reason).size(11))
                        .padding([3, 8])
                        .style(theme::badge_style(theme::ACCENT_PURPLE)),
                );
            }
            reason_rows = reason_rows.push(badges);
        }
        card_col = card_col.push(reason_rows);
    }

    container(card_col)
        .padding(14)
        .width(Length::Fill)
        .style(theme::card_style)
        .into()
}

fn subject_summary_section<'a>(
    subjects: &'a [SubjectDashboardItem],
    busy: bool,
) -> Element<'a, Message> {
    let mut section = column![
        text("Resumo de notas das disciplinas")
            .size(18)
            .color(theme::TEXT_PRIMARY),
    ]
    .spacing(10);

    if subjects.is_empty() {
        section = section.push(
            container(
                text("Nenhuma disciplina cadastrada no semestre ativo.")
                    .size(13)
                    .color(theme::TEXT_MUTED),
            )
            .padding(14)
            .width(Length::Fill)
            .style(theme::card_style),
        );
        return section.into();
    }

    let mut list = Column::new().spacing(8);
    for item in subjects {
        let summary = &item.grade_summary;
        let status_color = grade_status_color(summary.status);
        let status_label = grade_status_label(summary.status);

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

        let card_row = row![
            column![
                text(title).size(15).color(theme::TEXT_PRIMARY),
                text(format!(
                    "{avg_text}  •  Acumulado: {:.2}/{:.1}  •  {needed_text}",
                    summary.earned_points, summary.passing_grade
                ))
                .size(12)
                .color(theme::TEXT_MUTED),
            ]
            .spacing(4)
            .width(Length::Fill),
            container(text(status_label).size(12))
                .padding([4, 10])
                .style(theme::badge_style(status_color)),
            button(text("Abrir notas").size(12))
                .padding([6, 10])
                .style(button::secondary)
                .on_press_maybe((!busy).then_some(Message::OpenSubject(item.subject.id))),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        list = list.push(
            container(card_row)
                .padding(12)
                .width(Length::Fill)
                .style(theme::card_style),
        );
    }

    section.push(list).into()
}
