use std::collections::{HashMap, HashSet};

use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, progress_bar, row, scrollable,
    text, Column, Row, Space,
};
use iced::{Alignment, Color, Element, Length};
use shared::dto::SubjectDashboardItem;
use shared::priority::{PrioritizedTask, PriorityBucket};
use uuid::Uuid;

use crate::ui::theme::{Farol, Palette};
use crate::ui::{
    farol_indicator, format_datetime_br, grade_farol, next_task_status,
    next_task_status_action_label, parse_hex_color, preview_description, render_task_description,
    task_farol_from_bucket, task_kind_label, theme,
};
use crate::{App, Message, Tab};

pub fn view(app: &App) -> Element<'_, Message> {
    let p = theme::palette_from_flag(app.theme_is_light);

    let Some(dashboard) = &app.today_dashboard else {
        return container(
            column![
                text("Hoje")
                    .size(24)
                    .font(theme::font_bold())
                    .color(p.text_primary),
                text("Carregando painel do dia...")
                    .size(14)
                    .color(p.text_muted),
            ]
            .spacing(8),
        )
        .padding(28)
        .into();
    };

    let mut subject_names: HashMap<Uuid, String> = HashMap::new();
    let mut subject_colors: HashMap<Uuid, Color> = HashMap::new();
    for item in dashboard.subjects.iter().chain(app.subjects.iter()) {
        subject_names.insert(item.subject.id, item.subject.name.clone());
        if let Some(color) = parse_hex_color(item.subject.color_hex.as_deref()) {
            subject_colors.insert(item.subject.id, color);
        }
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

    let sem_name = dashboard
        .active_semester
        .as_ref()
        .map(|s| s.name.as_str())
        .unwrap_or("Sem semestre");

    let summary_line = format!(
        "Semestre {}  |  {} atrasadas  |  {} para hoje  |  {} nos próximos 7 dias  |  {} disciplinas",
        sem_name,
        overdue.len(),
        today.len(),
        next_7.len(),
        dashboard.subjects.len()
    );

    let header = row![
        column![
            text("Hoje")
                .size(26)
                .font(theme::font_bold())
                .color(p.text_primary),
            text(summary_line).size(13).color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        text(format!(
            "Atualizado {}",
            format_datetime_br(dashboard.generated_at)
        ))
        .size(12)
        .color(p.text_muted),
        button(text("Sincronizar Moodle").size(12))
            .padding([7, 12])
            .style(theme::secondary_button)
            .on_press(Message::OpenMoodleSyncPanel),
        button(text("Gerenciar tarefas").size(12))
            .padding([7, 12])
            .style(theme::secondary_button)
            .on_press(Message::SelectTab(Tab::Tasks)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut tasks_col = Column::new().spacing(14);

    if overdue.is_empty() && today.is_empty() && next_7.is_empty() && later.is_empty() {
        tasks_col = tasks_col.push(
            container(
                column![
                    text("Nenhuma tarefa pendente no momento.")
                        .size(15)
                        .font(theme::font_semibold())
                        .color(p.text_primary),
                    text(format!(
                        "Concluídas: {completed_count}. Adicione novas na aba Tarefas."
                    ))
                    .size(13)
                    .color(p.text_muted),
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
                &overdue,
                &subject_names,
                &subject_colors,
                &app.expanded_task_ids,
                p,
                app.busy,
            ));
        }
        if !today.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Para hoje",
                &today,
                &subject_names,
                &subject_colors,
                &app.expanded_task_ids,
                p,
                app.busy,
            ));
        }
        if !next_7.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Próximos 7 dias",
                &next_7,
                &subject_names,
                &subject_colors,
                &app.expanded_task_ids,
                p,
                app.busy,
            ));
        }
        if !later.is_empty() {
            tasks_col = tasks_col.push(bucket_section(
                "Depois",
                &later,
                &subject_names,
                &subject_colors,
                &app.expanded_task_ids,
                p,
                app.busy,
            ));
        }
        if completed_count > 0 {
            tasks_col = tasks_col.push(
                text(format!("Tarefas concluídas: {completed_count}"))
                    .size(12)
                    .color(p.text_muted),
            );
        }
    }

    let subjects_section = subject_summary_section(&dashboard.subjects, p, app.busy);

    let inner = column![
        header,
        horizontal_rule(1),
        tasks_col,
        Space::with_height(6),
        horizontal_rule(1),
        subjects_section,
    ]
    .spacing(16)
    .max_width(1040.0)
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

fn bucket_section<'a>(
    title: &'a str,
    items: &[&'a PrioritizedTask],
    subject_names: &HashMap<Uuid, String>,
    subject_colors: &HashMap<Uuid, Color>,
    expanded_ids: &HashSet<Uuid>,
    p: Palette,
    busy: bool,
) -> Element<'a, Message> {
    let header = text(format!("{} ({})", title, items.len()))
        .size(15)
        .font(theme::font_semibold())
        .color(p.text_primary);

    let mut list = Column::new().spacing(8);
    for item in items {
        list = list.push(task_card(
            item,
            subject_names,
            subject_colors,
            expanded_ids.contains(&item.task.id),
            p,
            busy,
        ));
    }

    column![header, list].spacing(8).width(Length::Fill).into()
}

fn task_card<'a>(
    item: &'a PrioritizedTask,
    subject_names: &HashMap<Uuid, String>,
    subject_colors: &HashMap<Uuid, Color>,
    expanded: bool,
    p: Palette,
    busy: bool,
) -> Element<'a, Message> {
    let task = &item.task;
    let next_status = next_task_status(task.status);
    let action_label = next_task_status_action_label(task.status);
    let (farol, farol_label) = task_farol_from_bucket(task.status, item.bucket);

    let due_text = match task.due_at {
        Some(dt) => format!("Prazo: {}", format_datetime_br(dt)),
        None => "Sem prazo".to_string(),
    };

    let subject_name = task
        .subject_id
        .and_then(|sid| subject_names.get(&sid))
        .cloned();
    let subject_dot_color = task
        .subject_id
        .and_then(|sid| subject_colors.get(&sid).copied());

    let mut meta_parts = vec![
        task_kind_label(task.kind).to_string(),
        due_text,
        format!("Esforço {}/5", task.effort),
    ];
    if let Some(name) = subject_name {
        meta_parts.insert(0, name);
    }

    let mut title_row = Row::new().spacing(8).align_y(Alignment::Center);
    if let Some(dot_color) = subject_dot_color {
        title_row = title_row.push(
            container(Space::with_width(8).height(8))
                .width(Length::Fixed(8.0))
                .height(Length::Fixed(8.0))
                .style(theme::color_dot_style(dot_color)),
        );
    }
    title_row = title_row.push(
        text(&task.title)
            .size(15)
            .font(theme::font_semibold())
            .color(p.text_primary),
    );

    let mut right_actions = Row::new().spacing(8).align_y(Alignment::Center);
    if let Some(url) = &task.external_url {
        right_actions = right_actions.push(
            button(text("Moodle").size(12))
                .padding([6, 10])
                .style(theme::secondary_button)
                .on_press(Message::OpenExternalUrl(url.clone())),
        );
    }
    if task.description.is_some() {
        let label = if expanded { "Ocultar" } else { "Instruções" };
        right_actions = right_actions.push(
            button(text(label).size(12))
                .padding([6, 10])
                .style(theme::secondary_button)
                .on_press(Message::ToggleTaskDetails(task.id)),
        );
    }
    right_actions = right_actions.push(farol_indicator(farol, farol_label, p));
    right_actions = right_actions.push(
        button(text(action_label).size(12))
            .padding([6, 12])
            .style(theme::primary_button)
            .on_press_maybe((!busy).then_some(Message::SetTaskStatus(task.id, next_status))),
    );

    let top_row = row![
        column![
            title_row,
            text(meta_parts.join("  |  ")).size(12).color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        right_actions,
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut content_col = column![top_row].spacing(8);

    if let Some(desc) = &task.description {
        if expanded {
            content_col = content_col.push(render_task_description(desc, p));
        } else {
            content_col = content_col.push(
                text(preview_description(desc))
                    .size(12)
                    .color(p.text_muted),
            );
        }
    }

    let card_row = row![
        container(Space::with_width(4).height(34))
            .width(Length::Fixed(4.0))
            .style(theme::farol_strip_style(farol)),
        content_col.width(Length::Fill),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    container(card_row)
        .padding([12, 14])
        .width(Length::Fill)
        .style(theme::card_style)
        .into()
}

fn subject_summary_section<'a>(
    subjects: &'a [SubjectDashboardItem],
    p: Palette,
    busy: bool,
) -> Element<'a, Message> {
    let mut section = column![
        row![
            text("Disciplinas & Farol de Notas")
                .size(16)
                .font(theme::font_semibold())
                .color(p.text_primary),
            horizontal_space(),
            button(text("Abrir disciplinas").size(12))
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
                    .color(p.text_muted),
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
        let (farol, farol_label) = grade_farol(summary.status);
        let dot_color = parse_hex_color(item.subject.color_hex.as_deref())
            .unwrap_or_else(|| theme::farol_color(farol, p));

        let needed_text = match summary.needed_average_on_remaining {
            Some(needed) if needed <= 0.0 => "Meta atingida".to_string(),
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

        let card_content = column![
            row![
                container(Space::with_width(8).height(8))
                    .width(Length::Fixed(8.0))
                    .height(Length::Fixed(8.0))
                    .style(theme::color_dot_style(dot_color)),
                column![
                    text(title)
                        .size(14)
                        .font(theme::font_semibold())
                        .color(p.text_primary),
                    text(format!(
                        "{avg_text}  |  Acumulado: {:.2}/{:.1}  |  {needed_text}",
                        summary.earned_points, summary.passing_grade
                    ))
                    .size(12)
                    .color(p.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                farol_indicator(farol, farol_label, p),
                button(text("Notas").size(12))
                    .padding([6, 12])
                    .style(theme::secondary_button)
                    .on_press_maybe((!busy).then_some(Message::OpenSubject(item.subject.id))),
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
        .spacing(8);

        let row_with_strip = row![
            container(Space::with_width(4).height(34))
                .width(Length::Fixed(4.0))
                .style(theme::farol_strip_style(farol)),
            card_content.width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        list = list.push(
            container(row_with_strip)
                .padding([12, 14])
                .width(Length::Fill)
                .style(theme::card_style),
        );
    }

    section.push(list).into()
}
