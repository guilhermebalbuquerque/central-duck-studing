use std::collections::HashMap;

use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, pick_list, row, scrollable, text,
    text_input, Column, Row, Space,
};
use iced::{Alignment, Color, Element, Length};
use shared::models::TaskStatus;
use uuid::Uuid;

use crate::ui::{
    format_datetime_br, next_task_status, next_task_status_action_label, parse_hex_color,
    preview_description, task_kind_color, task_kind_label, task_status_color, task_status_label,
    theme, EffortOption, SubjectOption, TaskFilter, TaskKindOption,
};
use crate::{App, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let new_btn_label = if app.show_new_task_form {
        "Fechar formulário"
    } else {
        "+ Nova tarefa"
    };

    let header = row![
        column![
            text("Todas as Tarefas").size(26).color(theme::TEXT_PRIMARY),
            text("Busque, filtre e gerencie provas, entregas e estudos")
                .size(13)
                .color(theme::TEXT_MUTED),
        ]
        .spacing(4)
        .width(Length::Fill),
        button(text(new_btn_label).size(13))
            .padding([9, 16])
            .style(theme::primary_button)
            .on_press(Message::ToggleNewTaskForm),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut subject_options = vec![SubjectOption {
        id: None,
        label: "Sem disciplina vinculada".to_string(),
    }];
    let mut subject_names: HashMap<Uuid, String> = HashMap::new();
    let mut subject_colors: HashMap<Uuid, Color> = HashMap::new();
    for item in &app.subjects {
        subject_names.insert(item.subject.id, item.subject.name.clone());
        subject_colors.insert(
            item.subject.id,
            parse_hex_color(item.subject.color_hex.as_deref()).unwrap_or(theme::ACCENT_BLUE),
        );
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
                subject_colors.insert(
                    item.subject.id,
                    parse_hex_color(item.subject.color_hex.as_deref())
                        .unwrap_or(theme::ACCENT_BLUE),
                );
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

    let mut body = column![header, horizontal_rule(1)]
        .spacing(16)
        .max_width(1100.0)
        .width(Length::Fill);

    if app.show_new_task_form {
        let create_form = container(
            column![
                text("Nova tarefa").size(16).color(theme::TEXT_PRIMARY),
                row![
                    text_input("Título da tarefa", &app.new_task_title)
                        .on_input(Message::NewTaskTitleChanged)
                        .on_submit(Message::CreateTask)
                        .style(theme::input_style)
                        .padding(9)
                        .width(Length::FillPortion(2)),
                    text_input("Descrição / instruções (opcional)", &app.new_task_description)
                        .on_input(Message::NewTaskDescriptionChanged)
                        .style(theme::input_style)
                        .padding(9)
                        .width(Length::FillPortion(2)),
                ]
                .spacing(10),
                row![
                    column![
                        text("Tipo").size(12).color(theme::TEXT_MUTED),
                        pick_list(
                            &TaskKindOption::ALL[..],
                            Some(app.new_task_kind),
                            Message::NewTaskKindChanged,
                        )
                        .style(theme::pick_list_style)
                        .menu_style(theme::pick_list_menu_style)
                        .padding(9)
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
                        .style(theme::pick_list_style)
                        .menu_style(theme::pick_list_menu_style)
                        .padding(9)
                        .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    column![
                        text("Prazo (AAAA-MM-DD)").size(12).color(theme::TEXT_MUTED),
                        text_input("2026-12-10", &app.new_task_due_date)
                            .on_input(Message::NewTaskDueDateChanged)
                            .style(theme::input_style)
                            .padding(9)
                            .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    column![
                        text("Disciplina (opcional)")
                            .size(12)
                            .color(theme::TEXT_MUTED),
                        pick_list(
                            subject_options,
                            selected_subject,
                            Message::NewTaskSubjectChanged,
                        )
                        .style(theme::pick_list_style)
                        .menu_style(theme::pick_list_menu_style)
                        .padding(9)
                        .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::FillPortion(2)),
                    button(text("Salvar tarefa").size(13))
                        .padding([10, 18])
                        .style(theme::primary_button)
                        .on_press_maybe((!app.busy).then_some(Message::CreateTask)),
                ]
                .spacing(10)
                .align_y(Alignment::End),
            ]
            .spacing(12),
        )
        .padding(18)
        .width(Length::Fill)
        .style(theme::card_style);

        body = body.push(create_form);
    }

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

    let toolbar = row![
        filters,
        horizontal_space(),
        text_input(
            "Buscar por título, instrução ou disciplina...",
            &app.task_search_query
        )
        .on_input(Message::TaskSearchChanged)
        .style(theme::input_style)
        .padding(9)
        .width(Length::Fixed(340.0)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let query = app.task_search_query.trim().to_lowercase();
    let filtered_tasks: Vec<_> = app
        .tasks
        .iter()
        .filter(|task| {
            if query.is_empty() {
                return true;
            }
            let title_match = task.title.to_lowercase().contains(&query);
            let desc_match = task
                .description
                .as_deref()
                .is_some_and(|d| d.to_lowercase().contains(&query));
            let subj_match = task
                .subject_id
                .and_then(|sid| subject_names.get(&sid))
                .is_some_and(|n| n.to_lowercase().contains(&query));
            title_match || desc_match || subj_match
        })
        .collect();

    let mut list = Column::new().spacing(10);
    if filtered_tasks.is_empty() {
        list = list.push(
            container(
                text("Nenhuma tarefa encontrada para o filtro/busca atual.")
                    .size(13)
                    .color(theme::TEXT_MUTED),
            )
            .padding(18)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else {
        for task in filtered_tasks {
            let expanded = app.expanded_task_ids.contains(&task.id);
            let next_status = next_task_status(task.status);
            let next_label = next_task_status_action_label(task.status);

            let subject_color = task
                .subject_id
                .and_then(|sid| subject_colors.get(&sid).copied())
                .unwrap_or(theme::ACCENT_BLUE);

            let mut meta = vec![format!("Esforço {}/5", task.effort)];
            if let Some(sid) = task.subject_id {
                if let Some(name) = subject_names.get(&sid) {
                    meta.insert(0, name.clone());
                }
            }
            match task.due_at {
                Some(dt) => meta.push(format!("Vencimento: {}", format_datetime_br(dt))),
                None => meta.push("Sem prazo".to_string()),
            }

            let title_row = row![
                container(Space::with_width(10).height(10))
                    .width(Length::Fixed(10.0))
                    .height(Length::Fixed(10.0))
                    .style(theme::color_dot_style(subject_color)),
                text(&task.title).size(16).color(theme::TEXT_PRIMARY),
                container(text(task_kind_label(task.kind)).size(11))
                    .padding([3, 9])
                    .style(theme::badge_style(task_kind_color(task.kind))),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let mut actions = Row::new().spacing(8).align_y(Alignment::Center);
            if task.description.is_some() {
                let label = if expanded {
                    "Ocultar instruções"
                } else {
                    "Ver instruções"
                };
                actions = actions.push(
                    button(text(label).size(12))
                        .padding([6, 10])
                        .style(theme::secondary_button)
                        .on_press(Message::ToggleTaskDetails(task.id)),
                );
            }
            actions = actions.push(
                container(text(task_status_label(task.status)).size(11))
                    .padding([3, 9])
                    .style(theme::badge_style(task_status_color(task.status))),
            );
            actions = actions.push(
                button(text(next_label).size(12))
                    .padding([7, 13])
                    .style(if task.status == TaskStatus::InProgress {
                        theme::success_button
                    } else {
                        theme::primary_button
                    })
                    .on_press_maybe((!app.busy).then_some(Message::SetTaskStatus(task.id, next_status))),
            );
            actions = actions.push(
                button(text("Excluir").size(12))
                    .padding([7, 10])
                    .style(theme::danger_button)
                    .on_press_maybe((!app.busy).then_some(Message::DeleteTask(task.id))),
            );

            let top_row = row![
                column![
                    title_row,
                    text(meta.join("  •  "))
                        .size(12)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(5)
                .width(Length::Fill),
                actions,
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

            let card = container(card_col)
                .padding(16)
                .width(Length::Fill)
                .style(theme::card_style);

            list = list.push(card);
        }
    }

    body = body.push(toolbar);
    body = body.push(
        text(format!("Tarefas ({})", app.tasks.len()))
            .size(16)
            .color(theme::TEXT_PRIMARY),
    );
    body = body.push(list);

    let wrapper = container(body)
        .padding(28)
        .width(Length::Fill)
        .center_x(Length::Fill);

    scrollable(wrapper)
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
        .padding([8, 14])
        .style(theme::segmented_button(target == current))
        .on_press_maybe((!busy).then_some(Message::TaskFilterChanged(target)))
        .into()
}
