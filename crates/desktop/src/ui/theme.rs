use iced::widget::overlay::menu;
use iced::widget::{button, checkbox, container, pick_list, progress_bar, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

pub const BG_APP: Color = Color::from_rgb(0.043, 0.059, 0.090);
pub const BG_SIDEBAR: Color = Color::from_rgb(0.059, 0.078, 0.125);
pub const BG_CARD: Color = Color::from_rgb(0.082, 0.110, 0.169);
pub const BG_CARD_ALT: Color = Color::from_rgb(0.106, 0.141, 0.212);
pub const BG_INPUT: Color = Color::from_rgb(0.051, 0.071, 0.110);

pub const BORDER_SUBTLE: Color = Color::from_rgb(0.145, 0.188, 0.278);
pub const BORDER_HOVER: Color = Color::from_rgb(0.220, 0.282, 0.412);

pub const TEXT_PRIMARY: Color = Color::from_rgb(0.953, 0.965, 0.988);
pub const TEXT_MUTED: Color = Color::from_rgb(0.557, 0.604, 0.698);

pub const ACCENT_GOLD: Color = Color::from_rgb(0.961, 0.718, 0.192);
pub const ACCENT_BLUE: Color = Color::from_rgb(0.294, 0.514, 1.000);
pub const ACCENT_GREEN: Color = Color::from_rgb(0.133, 0.773, 0.369);
pub const ACCENT_AMBER: Color = Color::from_rgb(0.961, 0.620, 0.043);
pub const ACCENT_RED: Color = Color::from_rgb(0.937, 0.267, 0.267);
pub const ACCENT_PURPLE: Color = Color::from_rgb(0.659, 0.333, 0.969);

fn soft_shadow() -> Shadow {
    Shadow {
        color: Color::from_rgba(0.0, 0.0, 0.0, 0.28),
        offset: Vector::new(0.0, 4.0),
        blur_radius: 14.0,
    }
}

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
            radius: 12.0.into(),
        },
        shadow: soft_shadow(),
    }
}

pub fn subcard_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_CARD_ALT)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn kpi_card_style(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(BG_CARD)),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.35),
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: soft_shadow(),
    }
}

pub fn color_dot_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn tinted_card_style(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            accent.r, accent.g, accent.b, 0.11,
        ))),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.45),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn badge_style(accent: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(Color::from_rgba(
            accent.r, accent.g, accent.b, 0.16,
        ))),
        text_color: Some(accent),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.38),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgb(0.365, 0.569, 1.0),
        button::Status::Pressed => Color::from_rgb(0.220, 0.427, 0.890),
        button::Status::Disabled => Color::from_rgba(ACCENT_BLUE.r, ACCENT_BLUE.g, ACCENT_BLUE.b, 0.35),
        button::Status::Active => ACCENT_BLUE,
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if matches!(status, button::Status::Disabled) {
            TEXT_MUTED
        } else {
            Color::WHITE
        },
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn secondary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (bg, border_color) = match status {
        button::Status::Hovered => (Color::from_rgb(0.141, 0.184, 0.275), BORDER_HOVER),
        button::Status::Pressed => (BG_CARD, ACCENT_BLUE),
        button::Status::Disabled => (BG_CARD, BORDER_SUBTLE),
        button::Status::Active => (BG_CARD_ALT, BORDER_SUBTLE),
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if matches!(status, button::Status::Disabled) {
            TEXT_MUTED
        } else {
            TEXT_PRIMARY
        },
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn ghost_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.07),
        button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.12),
        _ => Color::TRANSPARENT,
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_MUTED,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn success_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(ACCENT_GREEN.r, ACCENT_GREEN.g, ACCENT_GREEN.b, 0.28),
        button::Status::Pressed => Color::from_rgba(ACCENT_GREEN.r, ACCENT_GREEN.g, ACCENT_GREEN.b, 0.36),
        button::Status::Disabled => Color::from_rgba(ACCENT_GREEN.r, ACCENT_GREEN.g, ACCENT_GREEN.b, 0.10),
        button::Status::Active => Color::from_rgba(ACCENT_GREEN.r, ACCENT_GREEN.g, ACCENT_GREEN.b, 0.20),
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: ACCENT_GREEN,
        border: Border {
            color: Color::from_rgba(ACCENT_GREEN.r, ACCENT_GREEN.g, ACCENT_GREEN.b, 0.45),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn danger_button(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(ACCENT_RED.r, ACCENT_RED.g, ACCENT_RED.b, 0.25),
        button::Status::Pressed => Color::from_rgba(ACCENT_RED.r, ACCENT_RED.g, ACCENT_RED.b, 0.34),
        button::Status::Disabled => Color::from_rgba(ACCENT_RED.r, ACCENT_RED.g, ACCENT_RED.b, 0.08),
        button::Status::Active => Color::from_rgba(ACCENT_RED.r, ACCENT_RED.g, ACCENT_RED.b, 0.13),
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: ACCENT_RED,
        border: Border {
            color: Color::from_rgba(ACCENT_RED.r, ACCENT_RED.g, ACCENT_RED.b, 0.40),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn segmented_button(active: bool) -> fn(&Theme, button::Status) -> button::Style {
    if active {
        primary_button
    } else {
        secondary_button
    }
}

pub fn nav_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let base_bg = if active {
            Color::from_rgba(ACCENT_BLUE.r, ACCENT_BLUE.g, ACCENT_BLUE.b, 0.18)
        } else {
            Color::TRANSPARENT
        };

        let background = match status {
            button::Status::Hovered if !active => Color::from_rgba(1.0, 1.0, 1.0, 0.06),
            button::Status::Pressed => {
                Color::from_rgba(ACCENT_BLUE.r, ACCENT_BLUE.g, ACCENT_BLUE.b, 0.28)
            }
            _ => base_bg,
        };

        let border_color = if active {
            Color::from_rgba(ACCENT_BLUE.r, ACCENT_BLUE.g, ACCENT_BLUE.b, 0.55)
        } else {
            Color::TRANSPARENT
        };

        button::Style {
            background: Some(Background::Color(background)),
            text_color: if active { TEXT_PRIMARY } else { TEXT_MUTED },
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused => ACCENT_BLUE,
        text_input::Status::Hovered => BORDER_HOVER,
        text_input::Status::Active | text_input::Status::Disabled => BORDER_SUBTLE,
    };

    text_input::Style {
        background: Background::Color(BG_INPUT),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 8.0.into(),
        },
        icon: TEXT_MUTED,
        placeholder: Color::from_rgb(0.416, 0.463, 0.561),
        value: TEXT_PRIMARY,
        selection: Color::from_rgba(ACCENT_BLUE.r, ACCENT_BLUE.g, ACCENT_BLUE.b, 0.35),
    }
}

pub fn pick_list_style(_theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let border_color = match status {
        pick_list::Status::Opened => ACCENT_BLUE,
        pick_list::Status::Hovered => BORDER_HOVER,
        pick_list::Status::Active => BORDER_SUBTLE,
    };

    pick_list::Style {
        text_color: TEXT_PRIMARY,
        placeholder_color: TEXT_MUTED,
        handle_color: TEXT_MUTED,
        background: Background::Color(BG_INPUT),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 8.0.into(),
        },
    }
}

pub fn pick_list_menu_style(_theme: &Theme) -> menu::Style {
    menu::Style {
        background: Background::Color(BG_CARD_ALT),
        border: Border {
            color: BORDER_HOVER,
            width: 1.0,
            radius: 8.0.into(),
        },
        text_color: TEXT_PRIMARY,
        selected_text_color: Color::WHITE,
        selected_background: Background::Color(ACCENT_BLUE),
    }
}

pub fn progress_bar_style(accent: Color) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_theme: &Theme| progress_bar::Style {
        background: Background::Color(BG_INPUT),
        bar: Background::Color(accent),
        border: Border {
            color: BORDER_SUBTLE,
            width: 0.5,
            radius: 999.0.into(),
        },
    }
}

pub fn checkbox_style(_theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let (is_checked, is_hovered) = match status {
        checkbox::Status::Active { is_checked } => (is_checked, false),
        checkbox::Status::Hovered { is_checked } => (is_checked, true),
        checkbox::Status::Disabled { is_checked } => (is_checked, false),
    };

    checkbox::Style {
        background: Background::Color(if is_checked { ACCENT_BLUE } else { BG_INPUT }),
        icon_color: Color::WHITE,
        border: Border {
            color: if is_checked {
                ACCENT_BLUE
            } else if is_hovered {
                BORDER_HOVER
            } else {
                BORDER_SUBTLE
            },
            width: 1.2,
            radius: 5.0.into(),
        },
        text_color: Some(TEXT_PRIMARY),
    }
}
