use iced::widget::{
    button, column, container, horizontal_rule, row, scrollable, text, Column, Space,
};
use iced::{Alignment, Element, Length};

use crate::ui::theme::Farol;
use crate::ui::{farol_indicator, format_datetime_br, theme};
use crate::{App, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let p = theme::palette_from_flag(app.theme_is_light);

    let header = row![
        column![
            text("Sessões e Dispositivos")
                .size(26)
                .font(theme::font_bold())
                .color(p.text_primary),
            text("Gerencie os dispositivos conectados à sua conta e revogue sessões antigas")
                .size(13)
                .color(p.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
        button(text("Atualizar sessões").size(12))
            .padding([8, 14])
            .style(theme::secondary_button)
            .on_press_maybe((!app.busy).then_some(Message::LoadSessions)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut list = Column::new().spacing(10);
    if !app.sessions_loaded && app.sessions.is_empty() {
        list = list.push(
            container(
                text("Carregando sessões ativas...")
                    .size(13)
                    .color(p.text_muted),
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else if app.sessions.is_empty() {
        list = list.push(
            container(
                text("Nenhuma sessão ativa encontrada.")
                    .size(13)
                    .color(p.text_muted),
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::card_style),
        );
    } else {
        for session in &app.sessions {
            let sid = session.id;
            let (farol, label) = if session.is_current {
                (Farol::Green, "Este dispositivo")
            } else {
                (Farol::Neutral, "Outro dispositivo")
            };

            let meta = format!(
                "Criada em: {}  |  Último uso: {}  |  Expira em: {}",
                format_datetime_br(session.created_at),
                format_datetime_br(session.last_used_at),
                format_datetime_br(session.expires_at),
            );

            let action_btn = if session.is_current {
                button(text("Encerrar atual").size(12))
                    .padding([6, 12])
                    .style(theme::danger_button)
                    .on_press_maybe((!app.busy).then_some(Message::LogoutPressed))
            } else {
                button(text("Revogar").size(12))
                    .padding([6, 12])
                    .style(theme::danger_button)
                    .on_press_maybe((!app.busy).then_some(Message::RevokeSession(sid)))
            };

            let card_row = row![
                container(Space::with_width(4).height(34))
                    .width(Length::Fixed(4.0))
                    .style(theme::farol_strip_style(farol)),
                column![
                    text(&session.device_name)
                        .size(15)
                        .font(theme::font_semibold())
                        .color(p.text_primary),
                    text(meta).size(12).color(p.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
                farol_indicator(farol, label, p),
                action_btn,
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

    let info_note = container(
        text("Dica de segurança: cada dispositivo usa um token aleatório de 256 bits armazenado no cofre do sistema operacional. Ao revogar uma sessão, o acesso daquele dispositivo é encerrado imediatamente.")
            .size(12)
            .color(p.text_muted),
    )
    .padding(14)
    .width(Length::Fill)
    .style(theme::subcard_style);

    let body = column![header, horizontal_rule(1), list, info_note]
        .spacing(16)
        .max_width(1040.0)
        .width(Length::Fill);

    let wrapper = container(body)
        .padding(28)
        .width(Length::Fill)
        .center_x(Length::Fill);

    scrollable(wrapper)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
