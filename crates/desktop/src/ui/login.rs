use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, image, row, scrollable, text,
    text_input, Space,
};
use iced::{Alignment, Element, Length};

use crate::ui::theme::Farol;
use crate::ui::{app_logo_handle, theme};
use crate::{App, AuthMode, Message};

pub fn view_restoring(app: &App) -> Element<'_, Message> {
    let p = theme::palette_from_flag(app.theme_is_light);
    let logo = image(app_logo_handle()).width(60).height(60);

    let content = column![
        logo,
        text("Central Duck Studing")
            .size(24)
            .font(theme::font_bold())
            .color(p.text_primary),
        text("Restaurando sua sessão...")
            .size(14)
            .color(p.text_muted),
        text(&app.busy_message).size(13).color(p.text_muted),
    ]
    .spacing(10)
    .align_x(Alignment::Center);

    let card = container(content)
        .padding(32)
        .max_width(440.0)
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
    let p = theme::palette_from_flag(app.theme_is_light);
    let is_login = app.auth_mode == AuthMode::Login;
    let theme_btn_label = if app.theme_is_light {
        "Modo Escuro"
    } else {
        "Modo Claro"
    };

    let top_bar = row![
        horizontal_space(),
        button(text(theme_btn_label).size(12))
            .padding([6, 10])
            .style(theme::secondary_button)
            .on_press(Message::ToggleTheme),
    ];

    let brand_header = column![
        image(app_logo_handle()).width(56).height(56),
        text("Central Duck Studing")
            .size(24)
            .font(theme::font_bold())
            .color(p.text_primary),
        text("Tarefas, prioridades do dia e cálculo de notas")
            .size(13)
            .color(p.text_muted),
    ]
    .spacing(6)
    .align_x(Alignment::Center)
    .width(Length::Fill);

    let login_tab = button(
        row![horizontal_space(), text("Entrar").size(14), horizontal_space()]
            .align_y(Alignment::Center),
    )
    .padding([9, 14])
    .width(Length::Fill)
    .style(theme::segmented_button(is_login))
    .on_press_maybe((!app.busy).then_some(Message::AuthModeChanged(AuthMode::Login)));

    let register_tab = button(
        row![
            horizontal_space(),
            text("Criar conta").size(14),
            horizontal_space()
        ]
        .align_y(Alignment::Center),
    )
    .padding([9, 14])
    .width(Length::Fill)
    .style(theme::segmented_button(!is_login))
    .on_press_maybe((!app.busy).then_some(Message::AuthModeChanged(AuthMode::Register)));

    let mode_switcher = container(row![login_tab, register_tab].spacing(6))
        .padding(5)
        .width(Length::Fill)
        .style(theme::subcard_style);

    let mut form = column![
        top_bar,
        brand_header,
        Space::with_height(4),
        mode_switcher,
        column![
            text("E-mail").size(12).color(p.text_muted),
            text_input("voce@exemplo.com", &app.email_input)
                .on_input(Message::EmailChanged)
                .on_submit(Message::SubmitAuth)
                .style(theme::input_style)
                .padding(10)
                .width(Length::Fill),
        ]
        .spacing(5),
    ]
    .spacing(12);

    if !is_login {
        form = form.push(
            column![
                text("Nome de exibição (opcional)")
                    .size(12)
                    .color(p.text_muted),
                text_input("Seu nome", &app.display_name_input)
                    .on_input(Message::DisplayNameChanged)
                    .on_submit(Message::SubmitAuth)
                    .style(theme::input_style)
                    .padding(10)
                    .width(Length::Fill),
            ]
            .spacing(5),
        );
    }

    form = form.push(
        column![
            text("Senha").size(12).color(p.text_muted),
            text_input("Mínimo de 10 caracteres", &app.password_input)
                .on_input(Message::PasswordChanged)
                .on_submit(Message::SubmitAuth)
                .secure(true)
                .style(theme::input_style)
                .padding(10)
                .width(Length::Fill),
        ]
        .spacing(5),
    );

    form = form.push(
        column![
            text("Dispositivo").size(12).color(p.text_muted),
            text_input("Notebook pessoal", &app.device_name_input)
                .on_input(Message::DeviceNameChanged)
                .on_submit(Message::SubmitAuth)
                .style(theme::input_style)
                .padding(10)
                .width(Length::Fill),
        ]
        .spacing(5),
    );

    let server_toggle_label = if app.show_server_config {
        "Ocultar servidor"
    } else {
        "Alterar servidor"
    };

    form = form.push(horizontal_rule(1));
    form = form.push(
        row![
            text(format!("API: {}", app.server_url_input))
                .size(12)
                .color(p.text_muted)
                .width(Length::Fill),
            button(text(server_toggle_label).size(12))
                .padding([4, 8])
                .style(theme::ghost_button)
                .on_press(Message::ToggleServerConfig),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    if app.show_server_config || app.health_status.is_some() {
        let health_btn = button(text("Testar").size(12))
            .padding([9, 12])
            .style(theme::secondary_button)
            .on_press_maybe((!app.busy).then_some(Message::CheckServerHealth));

        form = form.push(
            row![
                text_input("http://127.0.0.1:8080", &app.server_url_input)
                    .on_input(Message::ServerUrlChanged)
                    .style(theme::input_style)
                    .padding(9)
                    .width(Length::Fill),
                health_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }

    if let Some(health) = &app.health_status {
        form = form.push(
            container(text(health).size(12).color(p.farol_green))
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::banner_style(Farol::Green)),
        );
    }

    if app.busy {
        let msg = if app.busy_message.is_empty() {
            "Conectando ao servidor..."
        } else {
            &app.busy_message
        };
        form = form.push(
            container(text(msg).size(12).color(p.farol_yellow))
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::banner_style(Farol::Yellow)),
        );
    }

    if let Some(err) = &app.error_message {
        form = form.push(
            container(text(err).size(12).color(p.farol_red))
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::banner_style(Farol::Red)),
        );
    }

    if let Some(info) = &app.info_message {
        form = form.push(
            container(text(info).size(12).color(p.farol_green))
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::banner_style(Farol::Green)),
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
        row![horizontal_space(), text(submit_label).size(14), horizontal_space()]
            .align_y(Alignment::Center),
    )
    .padding([11, 16])
    .width(Length::Fill)
    .style(theme::primary_button)
    .on_press_maybe((!app.busy).then_some(Message::SubmitAuth));

    form = form.push(submit_button);
    form = form.push(
        text("Sessão protegida no cofre de credenciais do sistema.")
            .size(11)
            .color(p.text_muted),
    );

    let card = container(form)
        .padding(28)
        .max_width(450.0)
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
