use iced::widget::{button, container};
use iced::{Background, Border, Color, Theme};

pub const BG_APP: Color = Color::from_rgb(0.075, 0.086, 0.114);
pub const BG_SIDEBAR: Color = Color::from_rgb(0.055, 0.067, 0.094);
pub const BG_CARD: Color = Color::from_rgb(0.110, 0.125, 0.165);
pub const BG_CARD_ALT: Color = Color::from_rgb(0.137, 0.157, 0.204);
pub const BORDER_SUBTLE: Color = Color::from_rgb(0.200, 0.227, 0.294);

pub const TEXT_PRIMARY: Color = Color::from_rgb(0.945, 0.957, 0.980);
pub const TEXT_MUTED: Color = Color::from_rgb(0.620, 0.667, 0.753);

pub const ACCENT_BLUE: Color = Color::from_rgb(0.251, 0.541, 0.961);
pub const ACCENT_GREEN: Color = Color::from_rgb(0.180, 0.761, 0.494);
pub const ACCENT_AMBER: Color = Color::from_rgb(0.961, 0.678, 0.184);
pub const ACCENT_RED: Color = Color::from_rgb(0.922, 0.341, 0.341);
pub const ACCENT_PURPLE: Color = Color::from_rgb(0.635, 0.451, 0.965);

pub fn app_background(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_APP)),
        text_color: Some(TEXT_PRIMARY),
        ..Default::default()
    }
}

pub fn sidebar_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SIDEBAR)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_CARD)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn subcard_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_CARD_ALT)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn tinted_card_style(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            accent.r, accent.g, accent.b, 0.12,
        ))),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.55),
            width: 1.2,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn badge_style(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            accent.r, accent.g, accent.b, 0.18,
        ))),
        text_color: Some(accent),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.45),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn primary_or_secondary(active: bool) -> fn(&Theme, button::Status) -> button::Style {
    if active {
        button::primary
    } else {
        button::secondary
    }
}

pub fn nav_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let base_bg = if active {
            Color::from_rgba(ACCENT_BLUE.r, ACCENT_BLUE.g, ACCENT_BLUE.b, 0.24)
        } else {
            Color::TRANSPARENT
        };

        let background = match status {
            button::Status::Hovered if !active => Color::from_rgba(1.0, 1.0, 1.0, 0.07),
            button::Status::Pressed => {
                Color::from_rgba(ACCENT_BLUE.r, ACCENT_BLUE.g, ACCENT_BLUE.b, 0.34)
            }
            _ => base_bg,
        };

        let border_color = if active {
            Color::from_rgba(ACCENT_BLUE.r, ACCENT_BLUE.g, ACCENT_BLUE.b, 0.6)
        } else {
            Color::TRANSPARENT
        };

        button::Style {
            background: Some(Background::Color(background)),
            text_color: if active { TEXT_PRIMARY } else { TEXT_MUTED },
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}
