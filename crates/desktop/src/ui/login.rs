use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, row, scrollable, text,
    text_input, Space,
};
use iced::{Alignment, Element, Length};

use crate::ui::theme;
use crate::{App, AuthMode, Message};

pub fn view_restoring(app: &App) -> Element<'_, Message> {
    let content = column![
        text("Central Duck Studing")
            .size(28)
            .color(theme::TEXT_PRIMARY),
        text("Restaurando sua sessão segura...")
            .size(16)
            .color(theme::TEXT_MUTED),
        text(&app.busy_message)
            .size(14)
            .color(theme::ACCENT_BLUE),
    ]
    .spacing(12)
    .align_x(Alignment::Center);

    let card = container(content)
        .padding(32)
        .max_width(480.0)
        .style(theme::card_style);

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(theme::app_background)
        .into()
}

pub fn view_auth(app: &App) -> Element<'_, Message> {
    let is_login = app.auth_mode == AuthMode::Login;

    let login_tab = button(text("Entrar").size(15))
        .padding([10, 20])
        .width(Length::Fill)
        .style(theme::primary_or_secondary(is_login))
        .on_press_maybe((!app.busy).then_some(Message::AuthModeChanged(AuthMode::Login)));

    let register_tab = button(text("Criar conta").size(15))
        .padding([10, 20])
        .width(Length::Fill)
        .style(theme::primary_or_secondary(!is_login))
        .on_press_maybe((!app.busy).then_some(Message::AuthModeChanged(AuthMode::Register)));

    let mode_switcher = row![login_tab, register_tab].spacing(10);

    let health_btn = button(text("Testar").size(13))
        .padding([10, 14])
        .style(button::secondary)
        .on_press_maybe((!app.busy).then_some(Message::CheckServerHealth));

    let server_row = row![
        text_input("http://127.0.0.1:8080", &app.server_url_input)
            .on_input(Message::ServerUrlChanged)
            .padding(10)
            .width(Length::Fill),
        health_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut form = column![
        text("Central Duck Studing")
            .size(28)
            .color(theme::TEXT_PRIMARY),
        text("Organizador acadêmico de tarefas, notas e prioridades")
            .size(14)
            .color(theme::TEXT_MUTED),
        Space::with_height(4),
        mode_switcher,
        horizontal_rule(1),
        column![
            text("URL do servidor da API").size(13).color(theme::TEXT_MUTED),
            server_row,
        ]
        .spacing(6),
    ]
    .spacing(14);

    if let Some(health) = &app.health_status {
        form = form.push(
            container(text(health).size(13).color(theme::ACCENT_GREEN))
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::tinted_card_style(theme::ACCENT_GREEN)),
        );
    }

    form = form.push(
        column![
            text("E-mail").size(13).color(theme::TEXT_MUTED),
            text_input("voce@exemplo.com", &app.email_input)
                .on_input(Message::EmailChanged)
                .on_submit(Message::SubmitAuth)
                .padding(10)
                .width(Length::Fill),
        ]
        .spacing(6),
    );

    if !is_login {
        form = form.push(
            column![
                text("Nome de exibição (opcional)")
                    .size(13)
                    .color(theme::TEXT_MUTED),
                text_input("Seu nome", &app.display_name_input)
                    .on_input(Message::DisplayNameChanged)
                    .on_submit(Message::SubmitAuth)
                    .padding(10)
                    .width(Length::Fill),
            ]
            .spacing(6),
        );
    }

    form = form.push(
        column![
            text("Senha").size(13).color(theme::TEXT_MUTED),
            text_input("Mínimo de 10 caracteres", &app.password_input)
                .on_input(Message::PasswordChanged)
                .on_submit(Message::SubmitAuth)
                .secure(true)
                .padding(10)
                .width(Length::Fill),
        ]
        .spacing(6),
    );

    form = form.push(
        column![
            text("Nome deste dispositivo")
                .size(13)
                .color(theme::TEXT_MUTED),
            text_input("Notebook pessoal", &app.device_name_input)
                .on_input(Message::DeviceNameChanged)
                .on_submit(Message::SubmitAuth)
                .padding(10)
                .width(Length::Fill),
        ]
        .spacing(6),
    );

    if app.busy {
        let msg = if app.busy_message.is_empty() {
            "Conectando ao servidor... pode levar alguns segundos se estiver acordando"
        } else {
            &app.busy_message
        };
        form = form.push(
            container(text(msg).size(13).color(theme::ACCENT_BLUE))
                .padding([10, 12])
                .width(Length::Fill)
                .style(theme::tinted_card_style(theme::ACCENT_BLUE)),
        );
    }

    if let Some(err) = &app.error_message {
        form = form.push(
            container(text(err).size(13).color(theme::ACCENT_RED))
                .padding([10, 12])
                .width(Length::Fill)
                .style(theme::tinted_card_style(theme::ACCENT_RED)),
        );
    }

    if let Some(info) = &app.info_message {
        form = form.push(
            container(text(info).size(13).color(theme::ACCENT_GREEN))
                .padding([10, 12])
                .width(Length::Fill)
                .style(theme::tinted_card_style(theme::ACCENT_GREEN)),
        );
    }

    let submit_label = if app.busy {
        "Conectando..."
    } else if is_login {
        "Entrar"
    } else {
        "Criar conta e entrar"
    };

    let submit_button = button(
        row![horizontal_space(), text(submit_label).size(15), horizontal_space()]
            .align_y(Alignment::Center),
    )
    .padding([12, 18])
    .width(Length::Fill)
    .style(button::primary)
    .on_press_maybe((!app.busy).then_some(Message::SubmitAuth));

    form = form.push(submit_button);
    form = form.push(
        text("Seu token de sessão é salvo apenas no cofre seguro do sistema operacional.")
            .size(12)
            .color(theme::TEXT_MUTED),
    );

    let card = container(form)
        .padding(28)
        .max_width(480.0)
        .width(Length::Fill)
        .style(theme::card_style);

    let centered = container(card)
        .padding(24)
        .width(Length::Fill)
        .center_x(Length::Fill);

    container(scrollable(centered).width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::app_background)
        .into()
}
