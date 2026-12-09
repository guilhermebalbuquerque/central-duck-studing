use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, image, row, scrollable, text,
    text_input, Space,
};
use iced::{Alignment, Element, Length};

use crate::ui::{app_logo_handle, theme};
use crate::{App, AuthMode, Message};

pub fn view_restoring(app: &App) -> Element<'_, Message> {
    let logo = image(app_logo_handle()).width(68).height(68);

    let content = column![
        logo,
        text("Central Duck Studing")
            .size(26)
            .color(theme::TEXT_PRIMARY),
        text("Restaurando sua sessão segura...")
            .size(15)
            .color(theme::TEXT_MUTED),
        text(&app.busy_message)
            .size(13)
            .color(theme::ACCENT_GOLD),
    ]
    .spacing(12)
    .align_x(Alignment::Center);

    let card = container(content)
        .padding(36)
        .max_width(460.0)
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

    let brand_header = column![
        image(app_logo_handle()).width(64).height(64),
        text("Central Duck Studing")
            .size(26)
            .color(theme::TEXT_PRIMARY),
        text("Disciplinas, prioridades do dia e calculadora de médias")
            .size(13)
            .color(theme::ACCENT_GOLD),
    ]
    .spacing(6)
    .align_x(Alignment::Center)
    .width(Length::Fill);

    let login_tab = button(
        row![horizontal_space(), text("Entrar").size(14), horizontal_space()]
            .align_y(Alignment::Center),
    )
    .padding([10, 16])
    .width(Length::Fill)
    .style(theme::segmented_button(is_login))
    .on_press_maybe((!app.busy).then_some(Message::AuthModeChanged(AuthMode::Login)));

    let register_tab = button(
        row![horizontal_space(), text("Criar conta").size(14), horizontal_space()]
            .align_y(Alignment::Center),
    )
    .padding([10, 16])
    .width(Length::Fill)
    .style(theme::segmented_button(!is_login))
    .on_press_maybe((!app.busy).then_some(Message::AuthModeChanged(AuthMode::Register)));

    let mode_switcher = container(row![login_tab, register_tab].spacing(8))
        .padding(6)
        .width(Length::Fill)
        .style(theme::subcard_style);

    let mut form = column![
        brand_header,
        Space::with_height(4),
        mode_switcher,
        column![
            text("E-mail").size(13).color(theme::TEXT_MUTED),
            text_input("voce@exemplo.com", &app.email_input)
                .on_input(Message::EmailChanged)
                .on_submit(Message::SubmitAuth)
                .style(theme::input_style)
                .padding(11)
                .width(Length::Fill),
        ]
        .spacing(6),
    ]
    .spacing(14);

    if !is_login {
        form = form.push(
            column![
                text("Nome de exibição (opcional)")
                    .size(13)
                    .color(theme::TEXT_MUTED),
                text_input("Como quer ser chamado", &app.display_name_input)
                    .on_input(Message::DisplayNameChanged)
                    .on_submit(Message::SubmitAuth)
                    .style(theme::input_style)
                    .padding(11)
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
                .style(theme::input_style)
                .padding(11)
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
                .style(theme::input_style)
                .padding(11)
                .width(Length::Fill),
        ]
        .spacing(6),
    );

    let server_toggle_label = if app.show_server_config {
        "Ocultar configurações do servidor"
    } else {
        "Configurar servidor API"
    };

    let server_summary_row = row![
        text(format!("Servidor: {}", app.server_url_input))
            .size(12)
            .color(theme::TEXT_MUTED)
            .width(Length::Fill),
        button(text(server_toggle_label).size(12))
            .padding([5, 10])
            .style(theme::ghost_button)
            .on_press(Message::ToggleServerConfig),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    form = form.push(horizontal_rule(1));
    form = form.push(server_summary_row);

    if app.show_server_config || app.health_status.is_some() {
        let health_btn = button(text("Testar").size(13))
            .padding([10, 14])
            .style(theme::secondary_button)
            .on_press_maybe((!app.busy).then_some(Message::CheckServerHealth));

        let server_row = row![
            text_input("http://127.0.0.1:8080", &app.server_url_input)
                .on_input(Message::ServerUrlChanged)
                .style(theme::input_style)
                .padding(10)
                .width(Length::Fill),
            health_btn,
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        form = form.push(server_row);
    }

    if let Some(health) = &app.health_status {
        form = form.push(
            container(text(health).size(13).color(theme::ACCENT_GREEN))
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::tinted_card_style(theme::ACCENT_GREEN)),
        );
    }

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
    .style(theme::primary_button)
    .on_press_maybe((!app.busy).then_some(Message::SubmitAuth));

    form = form.push(submit_button);
    form = form.push(
        text("Token salvo com segurança no cofre nativo do sistema operacional.")
            .size(12)
            .color(theme::TEXT_MUTED),
    );

    let card = container(form)
        .padding(30)
        .max_width(470.0)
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
