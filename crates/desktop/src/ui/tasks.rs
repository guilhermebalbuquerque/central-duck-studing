use std::collections::HashMap;

use iced::widget::{
    button, column, container, horizontal_rule, pick_list, row, scrollable, text, text_input,
    Column,
};
use iced::{Alignment, Element, Length};
use shared::models::TaskStatus;
use uuid::Uuid;

use crate::ui::{
    format_datetime_br, task_kind_label, task_status_color, task_status_label, theme, EffortOption,
    SubjectOption, TaskFilter, TaskKindOption,
};
use crate::{App, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let header = column![
        text("Todas as Tarefas").size(26).color(theme::TEXT_PRIMARY),
        text("Cadastre provas, entregas e estudos, filtre por status e atualize seu progresso")
            .size(14)
            .color(theme::TEXT_MUTED),
    ]
    .spacing(4);

    // Filter bar
    let filters = row![
        filter_button("Todas", TaskFilter::All, app.task_filter, app.busy),
        filter_button("A fazer", TaskFilter::Todo, app.task_filter, app.busy),
        filter_button(
            "Em andamento",
            TaskFilter::InProgress,
            app.task_filter,
            app.busy
        ),
        filter_button("Concluídas", TaskFilter::Done, app.task_filter, app.busy),
    ]
    .spacing(8);

    // Subject dropdown options
    let mut subject_options = vec![SubjectOption {
        id: None,
        label: "Sem disciplina vinculada".to_string(),
    }];
    let mut subject_names: HashMap<Uuid, String> = HashMap::new();
    for item in &app.subjects {
        subject_names.insert(item.subject.id, item.subject.name.clone());
        subject_options.push(SubjectOption {
            id: Some(item.subject.id),
            label: item.subject.name.clone(),
        });
    }
    if let Some(dashboard) = &app.today_dashboard {
        for item in &dashboard.subjects {
            if subject_names
                .insert(item.subject.id, item.subject.name.clone())
                .is_none()
            {
                subject_options.push(SubjectOption {
                    id: Some(item.subject.id),
                    label: item.subject.name.clone(),
                });
            }
        }
    }

    let selected_subject = subject_options
        .iter()
        .find(|opt| opt.id == app.new_task_subject_id)
        .cloned()
        .or_else(|| subject_options.first().cloned());

    // Create task form
    let create_form = container(
        column![
            text("Nova tarefa").size(16).color(theme::TEXT_PRIMARY),
            row![
                text_input("Título da tarefa", &app.new_task_title)
                    .on_input(Message::NewTaskTitleChanged)
                    .on_submit(Message::CreateTask)
                    .padding(8)
                    .width(Length::FillPortion(2)),
                text_input("Descrição (opcional)", &app.new_task_description)
                    .on_input(Message::NewTaskDescriptionChanged)
                    .padding(8)
                    .width(Length::FillPortion(2)),
            ]
            .spacing(8),
            row![
                column![
                    text("Tipo").size(12).color(theme::TEXT_MUTED),
                    pick_list(
                        &TaskKindOption::ALL[..],
                        Some(app.new_task_kind),
                        Message::NewTaskKindChanged,
                    )
                    .padding(8)
                    .width(Length::Fill),
                ]
                .spacing(4)
                .width(Length::Fill),
                column![
                    text("Esforço (1–5)").size(12).color(theme::TEXT_MUTED),
                    pick_list(
                        &EffortOption::ALL[..],
                        Some(app.new_task_effort),
                        Message::NewTaskEffortChanged,
                    )
                    .padding(8)
                    .width(Length::Fill),
                ]
                .spacing(4)
                .width(Length::Fill),
                column![
                    text("Prazo (AAAA-MM-DD)").size(12).color(theme::TEXT_MUTED),
                    text_input("2026-05-20", &app.new_task_due_date)
                        .on_input(Message::NewTaskDueDateChanged)
                        .padding(8)
                        .width(Length::Fill),
                ]
                .spacing(4)
                .width(Length::Fill),
                column![
                    text("Disciplina (opcional)").size(12).color(theme::TEXT_MUTED),
                    pick_list(
                        subject_options,
                        selected_subject,
                        Message::NewTaskSubjectChanged,
                    )
                    .padding(8)
                    .width(Length::Fill),
                ]
                .spacing(4)
                .width(Length::FillPortion(2)),
                button(text("Criar tarefa").size(13))
                    .padding([10, 16])
                    .style(button::primary)
                    .on_press_maybe((!app.busy).then_some(Message::CreateTask)),
            ]
            .spacing(8)
            .align_y(Alignment::End),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(theme::card_style);

    // Task list
    let mut list = Column::new().spacing(8);
    if app.tasks.is_empty() {
        list = list.push(
            container(
                text("Nenhuma tarefa encontrada para o filtro selecionado.")
                    .size(13)
                    .color(theme::TEXT_MUTED),
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else {
        for task in &app.tasks {
            let mut meta = vec![
                task_kind_label(task.kind).to_string(),
                format!("Esforço: {}/5", task.effort),
            ];
            if let Some(sid) = task.subject_id {
                if let Some(name) = subject_names.get(&sid) {
                    meta.insert(0, name.clone());
                }
            }
            match task.due_at {
                Some(dt) => meta.push(format!("Prazo: {}", format_datetime_br(dt))),
                None => meta.push("Sem prazo".to_string()),
            }

            let mut info_col = column![
                text(&task.title).size(15).color(theme::TEXT_PRIMARY),
                text(meta.join("  •  "))
                    .size(12)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(4)
            .width(Length::Fill);

            if let Some(desc) = &task.description {
                info_col = info_col.push(text(desc).size(12).color(theme::TEXT_MUTED));
            }

            let status_badge = container(text(task_status_label(task.status)).size(12))
                .padding([3, 8])
                .style(theme::badge_style(task_status_color(task.status)));

            let status_buttons = row![
                status_action_btn(task.id, task.status, TaskStatus::Todo, "A fazer", app.busy),
                status_action_btn(
                    task.id,
                    task.status,
                    TaskStatus::InProgress,
                    "Em andamento",
                    app.busy
                ),
                status_action_btn(task.id, task.status, TaskStatus::Done, "Concluída", app.busy),
                button(text("Excluir").size(12))
                    .padding([6, 10])
                    .style(button::danger)
                    .on_press_maybe((!app.busy).then_some(Message::DeleteTask(task.id))),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let card = container(
                row![info_col, status_badge, status_buttons]
                    .spacing(10)
                    .align_y(Alignment::Center),
            )
            .padding(14)
            .width(Length::Fill)
            .style(theme::card_style);

            list = list.push(card);
        }
    }

    let body = column![
        header,
        horizontal_rule(1),
        create_form,
        row![
            text(format!("Tarefas ({})", app.tasks.len()))
                .size(18)
                .color(theme::TEXT_PRIMARY),
        ],
        filters,
        list,
    ]
    .spacing(14)
    .padding(24)
    .width(Length::Fill);

    scrollable(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn filter_button<'a>(
    label: &'a str,
    target: TaskFilter,
    current: TaskFilter,
    busy: bool,
) -> Element<'a, Message> {
    button(text(label).size(13))
        .padding([7, 14])
        .style(theme::primary_or_secondary(target == current))
        .on_press_maybe((!busy).then_some(Message::TaskFilterChanged(target)))
        .into()
}

fn status_action_btn<'a>(
    task_id: Uuid,
    current: TaskStatus,
    target: TaskStatus,
    label: &'a str,
    busy: bool,
) -> Element<'a, Message> {
    let active = current == target;
    let style_fn: fn(&iced::Theme, button::Status) -> button::Style = if active {
        match target {
            TaskStatus::Done => button::success,
            _ => button::primary,
        }
    } else {
        button::secondary
    };

    button(text(label).size(12))
        .padding([6, 9])
        .style(style_fn)
        .on_press_maybe((!busy && !active).then_some(Message::SetTaskStatus(task_id, target)))
        .into()
}
