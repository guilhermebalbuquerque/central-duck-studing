use std::collections::HashMap;

use chrono::{Duration, Utc};
use iced::widget::{
    button, checkbox, column, container, horizontal_rule, horizontal_space, pick_list, row,
    scrollable, text, text_editor, text_input, Column, Row, Space,
};
use iced::{Alignment, Color, Element, Length};
use shared::models::TaskStatus;
use shared::moodle_import::ImportDuplicateStatus;
use uuid::Uuid;

use crate::moodle_sync::parser::{MoodleCompletionStatus, STALE_ACTIVITY_DAYS};

use crate::ui::{
    farol_indicator, format_datetime_br, next_task_status, next_task_status_action_label,
    parse_hex_color, preview_description, render_task_description, task_farol, task_kind_label,
    task_status_label, theme, EffortOption, SubjectOption, TaskFilter, TaskKindOption,
};
use crate::{draft_has_no_due, App, Message, MoodlePanelMode};

pub fn view(app: &App) -> Element<'_, Message> {
    let p = theme::palette_from_flag(app.theme_is_light);
    let now = Utc::now();

    let new_btn_label = if app.show_new_task_form {
        "Fechar formulário"
    } else {
        "+ Nova tarefa"
    };

    let import_btn_label = if app.show_moodle_import {
        "Fechar Moodle"
    } else {
        "Sincronizar Moodle"
    };

    let header = row![
        column![
            text("Tarefas")
                .size(26)
                .font(theme::font_bold())
                .color(p.text_primary),
            text("Cadastre entregas, provas e estudos e acompanhe o farol de prazo")
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        button(text(import_btn_label).size(12))
            .padding([8, 14])
            .style(theme::secondary_button)
            .on_press(Message::ToggleMoodleImport),
        button(text(new_btn_label).size(12))
            .padding([8, 14])
            .style(theme::primary_button)
            .on_press(Message::ToggleNewTaskForm),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut subject_options = vec![SubjectOption {
        id: None,
        label: "Sem disciplina vinculada".to_string(),
    }];
    let mut subject_names: HashMap<Uuid, String> = HashMap::new();
    let mut subject_colors: HashMap<Uuid, Color> = HashMap::new();
    for item in &app.subjects {
        subject_names.insert(item.subject.id, item.subject.name.clone());
        if let Some(c) = parse_hex_color(item.subject.color_hex.as_deref()) {
            subject_colors.insert(item.subject.id, c);
        }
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
                if let Some(c) = parse_hex_color(item.subject.color_hex.as_deref()) {
                    subject_colors.insert(item.subject.id, c);
                }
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

    let (pending_moodle_count, pending_moodle_missing_due_count) = app.pending_moodle_counts();

    let mut body = column![header, horizontal_rule(1)]
        .spacing(16)
        .max_width(1040.0)
        .width(Length::Fill);

    if app.show_moodle_import {
        let mode_tabs = row![
            button(text("Sincronizar automático (Microsoft)").size(12))
                .padding([7, 12])
                .style(theme::segmented_button(
                    app.moodle_panel_mode == MoodlePanelMode::AutoSync
                ))
                .on_press(Message::SetMoodlePanelMode(MoodlePanelMode::AutoSync)),
            button(text("Colar texto (Manual)").size(12))
                .padding([7, 12])
                .style(theme::segmented_button(
                    app.moodle_panel_mode == MoodlePanelMode::PasteText
                ))
                .on_press(Message::SetMoodlePanelMode(MoodlePanelMode::PasteText)),
            horizontal_space(),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let mut import_col = column![
            text("Integração com o Moodle")
                .size(15)
                .font(theme::font_semibold())
                .color(p.text_primary),
            mode_tabs,
        ]
        .spacing(10);

        match app.moodle_panel_mode {
            MoodlePanelMode::AutoSync => {
                let sync_label = if app.moodle_syncing {
                    "Sincronizando..."
                } else {
                    "Sincronizar agora"
                };
                let verify_label = if pending_moodle_count > 0 {
                    format!("Verificar pendentes no Moodle ({pending_moodle_count})")
                } else {
                    "Verificar pendentes no Moodle".to_string()
                };

                import_col = import_col
                    .push(
                        text("O login Microsoft acontece em uma janela isolada do navegador local. Sua senha nunca é vista ou salva, e a sessão Moodle fica apenas no cofre do sistema.")
                            .size(12)
                            .color(p.text_muted),
                    )
                    .push(
                        row![
                            text_input(
                                "URL do Moodle (ex.: https://moodle.suafaculdade.edu.br)",
                                &app.moodle_url_input,
                            )
                            .on_input(Message::MoodleUrlChanged)
                            .on_submit(Message::StartMoodleSync)
                            .style(theme::input_style)
                            .padding([8, 10])
                            .width(Length::Fill),
                            button(text(sync_label).size(12))
                                .padding([8, 16])
                                .style(theme::primary_button)
                                .on_press_maybe(
                                    (!app.busy && !app.moodle_syncing)
                                        .then_some(Message::StartMoodleSync)
                                ),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .push(
                        row![
                            button(text(verify_label).size(12))
                                .padding([7, 12])
                                .style(theme::secondary_button)
                                .on_press_maybe(
                                    (!app.busy && !app.moodle_syncing && pending_moodle_count > 0)
                                        .then_some(Message::VerifyPendingMoodleTasks)
                                ),
                            button(text("Desconectar Moodle").size(12))
                                .padding([7, 12])
                                .style(theme::secondary_button)
                                .on_press_maybe(
                                    (!app.busy && !app.moodle_syncing)
                                        .then_some(Message::DisconnectMoodle)
                                ),
                            horizontal_space(),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .push(
                        row![
                            checkbox("Varrer cursos ativos além do Painel", app.moodle_scan_courses)
                                .on_toggle(Message::ToggleMoodleScanCourses)
                                .style(theme::checkbox_style)
                                .text_size(12),
                            checkbox(
                                "Verificar prazos, conclusão e enunciados no Moodle",
                                app.moodle_fetch_descriptions,
                            )
                            .on_toggle(Message::ToggleMoodleFetchDescriptions)
                            .style(theme::checkbox_style)
                            .text_size(12),
                        ]
                        .spacing(16)
                        .align_y(Alignment::Center),
                    )
                    .push(
                        row![
                            checkbox(
                                "Incluir antigas (> 14 dias vencidas)",
                                app.moodle_include_old,
                            )
                            .on_toggle(Message::ToggleMoodleIncludeOld)
                            .style(theme::checkbox_style)
                            .text_size(12),
                            checkbox(
                                "Ocultar atividades sem prazo",
                                app.moodle_hide_no_due,
                            )
                            .on_toggle(Message::ToggleMoodleHideNoDue)
                            .style(theme::checkbox_style)
                            .text_size(12),
                            checkbox(
                                "Modo efêmero (limpar perfil após login)",
                                app.moodle_ephemeral_profile,
                            )
                            .on_toggle(Message::ToggleMoodleEphemeralProfile)
                            .style(theme::checkbox_style)
                            .text_size(12),
                        ]
                        .spacing(16)
                        .align_y(Alignment::Center),
                    );
            }
            MoodlePanelMode::PasteText => {
                import_col = import_col
                    .push(
                        text("No Moodle, abra Linha do tempo, Próximos eventos ou a página de uma atividade, copie o texto (Ctrl+C) e cole abaixo (Ctrl+V).")
                            .size(12)
                            .color(p.text_muted),
                    )
                    .push(
                        text_editor(&app.moodle_import_editor)
                            .placeholder("Cole aqui o texto copiado do Moodle...")
                            .on_action(Message::MoodleImportEditorAction)
                            .style(theme::text_editor_style)
                            .padding(10)
                            .height(Length::Fixed(140.0)),
                    )
                    .push(
                        row![
                            button(text("Analisar texto").size(12))
                                .padding([8, 14])
                                .style(theme::primary_button)
                                .on_press(Message::ParseMoodleImport),
                            button(text("Limpar").size(12))
                                .padding([8, 12])
                                .style(theme::secondary_button)
                                .on_press(Message::ClearMoodleImport),
                            horizontal_space(),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    );
            }
        }

        if let Some(feedback) = &app.moodle_import_feedback {
            import_col = import_col.push(text(feedback).size(12).color(p.text_muted));
        }

        if !app.moodle_import_preview.is_empty() {
            let selected_count = app
                .moodle_import_preview
                .iter()
                .filter(|d| d.selected)
                .count();
            let updated_count = app
                .moodle_import_preview
                .iter()
                .filter(|d| d.update_summary.is_some())
                .count();
            let completed_in_moodle_count = app
                .moodle_import_preview
                .iter()
                .filter(|d| d.completion_status == MoodleCompletionStatus::Completed)
                .count();
            let dup_count = app
                .moodle_import_preview
                .iter()
                .filter(|d| {
                    d.update_summary.is_none()
                        && matches!(
                            d.parsed.duplicate_status,
                            ImportDuplicateStatus::Duplicate { .. }
                        )
                })
                .count();
            let new_count = app
                .moodle_import_preview
                .len()
                .saturating_sub(updated_count + dup_count);

            let hidden_no_due_count = if app.moodle_hide_no_due {
                app.moodle_import_preview
                    .iter()
                    .filter(|d| draft_has_no_due(d))
                    .count()
            } else {
                0
            };

            let mut preview_list = Column::new().spacing(8);
            for (idx, draft) in app.moodle_import_preview.iter().enumerate() {
                if app.moodle_hide_no_due && draft_has_no_due(draft) {
                    continue;
                }
                let is_updated = draft.update_summary.is_some();
                let is_dup = !is_updated
                    && matches!(
                        draft.parsed.duplicate_status,
                        ImportDuplicateStatus::Duplicate { .. }
                    );
                let mut meta_parts = vec![
                    task_kind_label(draft.parsed.kind).to_string(),
                    format!("Esforço {}/5", draft.parsed.effort),
                ];
                if let Some(raw_course) = &draft.parsed.raw_course {
                    meta_parts.push(format!("Moodle: {raw_course}"));
                }
                if draft.is_from_auto_sync {
                    if let Some(reason) = &draft.completion_reason {
                        meta_parts.push(reason.clone());
                    }
                }
                if draft.is_stale_past
                    && draft.completion_status != MoodleCompletionStatus::Completed
                {
                    meta_parts.push("Antiga (>14d) - marcar concluída".to_string());
                }

                let status_text = if is_updated {
                    text("Atualizada").size(11).color(p.farol_yellow)
                } else if is_dup {
                    text("Já cadastrada").size(11).color(p.text_muted)
                } else {
                    text("Nova").size(11).color(p.farol_green)
                };

                let chosen_subject = subject_options
                    .iter()
                    .find(|opt| opt.id == draft.subject_id)
                    .cloned()
                    .or_else(|| subject_options.first().cloned());

                let mut title_bar = row![
                    text_input("Título da atividade", &draft.title_input)
                        .on_input(move |val| Message::SetMoodleImportItemTitle(idx, val))
                        .style(theme::input_style)
                        .padding([6, 9])
                        .size(13)
                        .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                if draft.is_from_auto_sync {
                    let completion_badge = match draft.completion_status {
                        MoodleCompletionStatus::Completed => text("Concluída no Moodle")
                            .size(11)
                            .font(theme::font_semibold())
                            .color(p.farol_green),
                        MoodleCompletionStatus::Pending => text("Pendente no Moodle")
                            .size(11)
                            .font(theme::font_semibold())
                            .color(p.farol_yellow),
                        MoodleCompletionStatus::Unknown => {
                            text("Status não verificado").size(11).color(p.text_muted)
                        }
                    };
                    title_bar = title_bar.push(completion_badge);
                }
                title_bar = title_bar.push(status_text);

                let mut info_col = column![
                    title_bar,
                    text(meta_parts.join("  |  "))
                        .size(11)
                        .color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::FillPortion(4));

                if let Some(diff) = &draft.update_summary {
                    info_col = info_col.push(
                        text(format!("Alterações: {diff}"))
                            .size(11)
                            .font(theme::font_semibold())
                            .color(p.farol_yellow),
                    );
                }

                if let Some(desc) = &draft.parsed.description {
                    info_col = info_col.push(
                        text(preview_description(desc))
                            .size(11)
                            .color(p.text_muted),
                    );
                }

                let due_placeholder = if draft.is_from_auto_sync {
                    "Sem prazo no Moodle"
                } else {
                    "Prazo (opcional)"
                };

                let row_content = row![
                    checkbox("", draft.selected)
                        .on_toggle(move |checked| Message::ToggleMoodleImportItem(idx, checked))
                        .style(theme::checkbox_style),
                    info_col,
                    text_input(due_placeholder, &draft.due_input)
                        .on_input(move |val| Message::SetMoodleImportItemDue(idx, val))
                        .style(theme::input_style)
                        .padding([6, 8])
                        .size(12)
                        .width(Length::FillPortion(2)),
                    pick_list(
                        subject_options.clone(),
                        chosen_subject,
                        move |opt| Message::SetMoodleImportItemSubject(idx, opt),
                    )
                    .style(theme::pick_list_style)
                    .menu_style(theme::pick_list_menu_style)
                    .padding(7)
                    .width(Length::FillPortion(2)),
                ]
                .spacing(10)
                .align_y(Alignment::Center);

                preview_list = preview_list.push(
                    container(row_content)
                        .padding([10, 12])
                        .width(Length::Fill)
                        .style(theme::subcard_style),
                );
            }

            let confirm_label = if selected_count == 1 {
                "Confirmar 1 tarefa".to_string()
            } else {
                format!("Confirmar {selected_count} tarefas")
            };

            let mut summary_line = if completed_in_moodle_count > 0 {
                format!(
                    "Prévia: {} novas | {} atualizadas | {} concluídas no Moodle | {} já cadastradas",
                    new_count, updated_count, completed_in_moodle_count, dup_count
                )
            } else {
                format!(
                    "Prévia: {} novas | {} atualizadas | {} já cadastradas",
                    new_count, updated_count, dup_count
                )
            };
            if hidden_no_due_count > 0 {
                summary_line.push_str(&format!(" | {hidden_no_due_count} sem prazo ocultas"));
            }

            import_col = import_col.push(horizontal_rule(1));
            import_col = import_col.push(
                row![
                    text(summary_line)
                        .size(12)
                        .font(theme::font_semibold())
                        .color(p.text_primary),
                    horizontal_space(),
                    button(text("Marcar pendentes e atualizações").size(11))
                        .padding([6, 10])
                        .style(theme::secondary_button)
                        .on_press(Message::SelectAllNewMoodleItems),
                    button(text("Desmarcar todas").size(11))
                        .padding([6, 10])
                        .style(theme::secondary_button)
                        .on_press(Message::DeselectAllMoodleItems),
                    button(text(confirm_label).size(12))
                        .padding([8, 16])
                        .style(theme::success_button)
                        .on_press_maybe(
                            (!app.busy && selected_count > 0)
                                .then_some(Message::ConfirmMoodleImport)
                        ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            import_col = import_col.push(preview_list);
        }

        let import_card = container(import_col)
            .padding(16)
            .width(Length::Fill)
            .style(theme::card_style);
        body = body.push(import_card);
    }

    if app.show_new_task_form {
        let create_form = container(
            column![
                text("Nova tarefa")
                    .size(15)
                    .font(theme::font_semibold())
                    .color(p.text_primary),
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
                        text("Tipo").size(12).color(p.text_muted),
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
                        text("Esforço (1-5)").size(12).color(p.text_muted),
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
                        text("Prazo (AAAA-MM-DD)").size(12).color(p.text_muted),
                        text_input("2026-12-10", &app.new_task_due_date)
                            .on_input(Message::NewTaskDueDateChanged)
                            .style(theme::input_style)
                            .padding(9)
                            .width(Length::Fill),
                    ]
                    .spacing(4)
                    .width(Length::Fill),
                    column![
                        text("Disciplina (opcional)").size(12).color(p.text_muted),
                        pick_list(
                            subject_options.clone(),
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
                        .padding([9, 16])
                        .style(theme::primary_button)
                        .on_press_maybe((!app.busy).then_some(Message::CreateTask)),
                ]
                .spacing(10)
                .align_y(Alignment::End),
            ]
            .spacing(12),
        )
        .padding(16)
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
        filter_button("Sem prazo", TaskFilter::NoDueDate, app.task_filter, app.busy),
    ]
    .spacing(8);

    let toolbar = row![
        filters,
        horizontal_space(),
        text_input("Buscar tarefa ou disciplina...", &app.task_search_query)
            .on_input(Message::TaskSearchChanged)
            .style(theme::input_style)
            .padding(8)
            .width(Length::Fixed(300.0)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let stale_cutoff = now - Duration::days(STALE_ACTIVITY_DAYS);
    let stale_moodle_count = app
        .tasks
        .iter()
        .filter(|t| {
            t.external_source.as_deref() == Some("moodle")
                && t.status != TaskStatus::Done
                && t.due_at.is_some_and(|dt| dt < stale_cutoff)
        })
        .count();

    let missing_due_banner: Option<Element<'_, Message>> =
        (!app.show_moodle_import && pending_moodle_missing_due_count > 0).then(|| {
            let msg = if pending_moodle_missing_due_count == 1 {
                "Existe 1 tarefa pendente do Moodle sem prazo definido.".to_string()
            } else {
                format!(
                    "Existem {pending_moodle_missing_due_count} tarefas pendentes do Moodle sem prazo definido."
                )
            };
            container(
                row![
                    text(msg)
                        .size(12)
                        .color(p.text_primary)
                        .width(Length::Fill),
                    button(
                        text(format!("Verificar no Moodle ({pending_moodle_count})")).size(12),
                    )
                    .padding([7, 14])
                    .style(theme::secondary_button)
                    .on_press_maybe(
                        (!app.busy && !app.moodle_syncing)
                            .then_some(Message::OpenAndVerifyPendingMoodleTasks)
                    ),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .style(theme::subcard_style)
            .into()
        });

    let cleanup_banner: Option<Element<'_, Message>> = (stale_moodle_count > 0).then(|| {
        container(
            row![
                text(format!(
                    "Existem {stale_moodle_count} tarefas antigas (>14 dias) vindas do Moodle ainda marcadas como pendentes/atrasadas."
                ))
                .size(12)
                .color(p.text_primary)
                .width(Length::Fill),
                button(text(format!("Concluir antigas do Moodle ({stale_moodle_count})")).size(12))
                    .padding([7, 14])
                    .style(theme::success_button)
                    .on_press_maybe((!app.busy).then_some(Message::CompleteOldMoodleTasks)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(theme::subcard_style)
        .into()
    });

    let query = app.task_search_query.trim().to_lowercase();
    let filtered_tasks: Vec<_> = app
        .tasks
        .iter()
        .filter(|task| {
            if !app.task_filter.matches_task(task) {
                return false;
            }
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

    let mut list = Column::new().spacing(8);
    if filtered_tasks.is_empty() {
        list = list.push(
            container(
                text("Nenhuma tarefa encontrada para o filtro/busca atual.")
                    .size(13)
                    .color(p.text_muted),
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else {
        for task in filtered_tasks {
            let expanded = app.expanded_task_ids.contains(&task.id);
            let next_status = next_task_status(task.status);
            let next_label = next_task_status_action_label(task.status);
            let (farol, farol_label) = task_farol(task, now);

            let subject_color = task
                .subject_id
                .and_then(|sid| subject_colors.get(&sid).copied());

            let mut meta = vec![
                task_kind_label(task.kind).to_string(),
                task_status_label(task.status).to_string(),
                format!("Esforço {}/5", task.effort),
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

            let mut title_row = Row::new().spacing(8).align_y(Alignment::Center);
            if let Some(dot_color) = subject_color {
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

            let is_editing = app.editing_task_id == Some(task.id);
            let mut actions = Row::new().spacing(8).align_y(Alignment::Center);
            if let Some(url) = &task.external_url {
                if !is_editing {
                    actions = actions.push(
                        button(text("Moodle").size(12))
                            .padding([6, 10])
                            .style(theme::secondary_button)
                            .on_press(Message::OpenExternalUrl(url.clone())),
                    );
                }
            }
            if task.description.is_some() && !is_editing {
                let label = if expanded { "Ocultar" } else { "Instruções" };
                actions = actions.push(
                    button(text(label).size(12))
                        .padding([6, 10])
                        .style(theme::secondary_button)
                        .on_press(Message::ToggleTaskDetails(task.id)),
                );
            }
            actions = actions.push(farol_indicator(farol, farol_label, p));
            actions = actions.push(
                button(text(if is_editing { "Fechar" } else { "Editar" }).size(12))
                    .padding([6, 10])
                    .style(theme::secondary_button)
                    .on_press(if is_editing {
                        Message::CancelEditTask
                    } else {
                        Message::StartEditTask(task.id)
                    }),
            );
            actions = actions.push(
                button(text(next_label).size(12))
                    .padding([6, 12])
                    .style(if task.status == TaskStatus::InProgress {
                        theme::success_button
                    } else {
                        theme::primary_button
                    })
                    .on_press_maybe((!app.busy).then_some(Message::SetTaskStatus(task.id, next_status))),
            );
            actions = actions.push(
                button(text("Excluir").size(12))
                    .padding([6, 10])
                    .style(theme::danger_button)
                    .on_press_maybe((!app.busy).then_some(Message::DeleteTask(task.id))),
            );

            let top_row = row![
                column![
                    title_row,
                    text(meta.join("  |  ")).size(12).color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
                actions,
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            let mut card_col = column![top_row].spacing(8);
            if is_editing {
                let edit_selected_subject = subject_options
                    .iter()
                    .find(|opt| opt.id == app.edit_task_subject_id)
                    .cloned()
                    .or_else(|| subject_options.first().cloned());

                let edit_form = container(
                    column![
                        text("Editar tarefa")
                            .size(13)
                            .font(theme::font_semibold())
                            .color(p.text_primary),
                        text_input("Título da tarefa", &app.edit_task_title)
                            .on_input(Message::EditTaskTitleChanged)
                            .on_submit(Message::SaveEditTask)
                            .style(theme::input_style)
                            .padding(8),
                        text_editor(&app.edit_task_description)
                            .placeholder("Descrição / instruções (opcional)")
                            .on_action(Message::EditTaskDescAction)
                            .style(theme::text_editor_style)
                            .padding(8)
                            .height(Length::Fixed(110.0)),
                        row![
                            column![
                                text("Tipo").size(11).color(p.text_muted),
                                pick_list(
                                    &TaskKindOption::ALL[..],
                                    Some(app.edit_task_kind),
                                    Message::EditTaskKindChanged,
                                )
                                .style(theme::pick_list_style)
                                .menu_style(theme::pick_list_menu_style)
                                .padding(7)
                                .width(Length::Fill),
                            ]
                            .spacing(3)
                            .width(Length::Fill),
                            column![
                                text("Esforço").size(11).color(p.text_muted),
                                pick_list(
                                    &EffortOption::ALL[..],
                                    Some(app.edit_task_effort),
                                    Message::EditTaskEffortChanged,
                                )
                                .style(theme::pick_list_style)
                                .menu_style(theme::pick_list_menu_style)
                                .padding(7)
                                .width(Length::Fill),
                            ]
                            .spacing(3)
                            .width(Length::Fill),
                            column![
                                text("Prazo (DD/MM/AAAA HH:MM)").size(11).color(p.text_muted),
                                text_input("Opcional", &app.edit_task_due_date)
                                    .on_input(Message::EditTaskDueChanged)
                                    .style(theme::input_style)
                                    .padding(7)
                                    .width(Length::Fill),
                            ]
                            .spacing(3)
                            .width(Length::FillPortion(2)),
                            column![
                                text("Disciplina").size(11).color(p.text_muted),
                                pick_list(
                                    subject_options.clone(),
                                    edit_selected_subject,
                                    Message::EditTaskSubjectChanged,
                                )
                                .style(theme::pick_list_style)
                                .menu_style(theme::pick_list_menu_style)
                                .padding(7)
                                .width(Length::Fill),
                            ]
                            .spacing(3)
                            .width(Length::FillPortion(2)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::End),
                        row![
                            horizontal_space(),
                            button(text("Cancelar").size(12))
                                .padding([7, 12])
                                .style(theme::secondary_button)
                                .on_press(Message::CancelEditTask),
                            button(text("Salvar alterações").size(12))
                                .padding([7, 14])
                                .style(theme::success_button)
                                .on_press_maybe((!app.busy).then_some(Message::SaveEditTask)),
                        ]
                        .spacing(8),
                    ]
                    .spacing(8),
                )
                .padding(12)
                .width(Length::Fill)
                .style(theme::subcard_style);

                card_col = card_col.push(edit_form);
            } else if let Some(desc) = &task.description {
                if expanded {
                    card_col = card_col.push(render_task_description(desc, p));
                } else {
                    card_col = card_col.push(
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
                card_col.width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            list = list.push(
                container(card_row)
                    .padding([12, 14])
                    .width(Length::Fill)
                    .style(theme::card_style),
            );
        }
    }

    body = body.push(toolbar);
    if let Some(banner) = missing_due_banner {
        body = body.push(banner);
    }
    if let Some(banner) = cleanup_banner {
        body = body.push(banner);
    }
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
    button(text(label).size(12))
        .padding([7, 12])
        .style(theme::segmented_button(target == current))
        .on_press_maybe((!busy).then_some(Message::TaskFilterChanged(target)))
        .into()
}
