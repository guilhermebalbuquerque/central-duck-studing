use iced::font::{Font, Weight};
use iced::widget::overlay::menu;
use iced::widget::{button, checkbox, container, pick_list, progress_bar, text_editor, text_input};
use iced::{Background, Border, Color, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Farol {
    Red,
    Yellow,
    Green,
    Neutral,
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_app: Color,
    pub bg_sidebar: Color,
    pub bg_card: Color,
    pub bg_surface_alt: Color,
    pub bg_input: Color,
    pub border: Color,
    pub border_hover: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub primary_bg: Color,
    pub primary_hover: Color,
    pub primary_press: Color,
    pub primary_text: Color,
    pub farol_red: Color,
    pub farol_yellow: Color,
    pub farol_green: Color,
    pub farol_neutral: Color,
    pub is_light: bool,
}

pub fn palette(theme: &Theme) -> Palette {
    palette_from_flag(matches!(theme, Theme::Light))
}

pub fn palette_from_flag(is_light: bool) -> Palette {
    if is_light {
        Palette {
            bg_app: Color::from_rgb(0.969, 0.969, 0.961),
            bg_sidebar: Color::from_rgb(0.937, 0.937, 0.925),
            bg_card: Color::WHITE,
            bg_surface_alt: Color::from_rgb(0.949, 0.949, 0.937),
            bg_input: Color::WHITE,
            border: Color::from_rgb(0.886, 0.886, 0.867),
            border_hover: Color::from_rgb(0.769, 0.769, 0.737),
            text_primary: Color::from_rgb(0.094, 0.094, 0.106),
            text_muted: Color::from_rgb(0.380, 0.380, 0.420),
            primary_bg: Color::from_rgb(0.094, 0.094, 0.106),
            primary_hover: Color::from_rgb(0.180, 0.180, 0.204),
            primary_press: Color::from_rgb(0.035, 0.035, 0.043),
            primary_text: Color::WHITE,
            farol_red: Color::from_rgb(0.863, 0.149, 0.149),
            farol_yellow: Color::from_rgb(0.792, 0.541, 0.016),
            farol_green: Color::from_rgb(0.086, 0.639, 0.290),
            farol_neutral: Color::from_rgb(0.443, 0.443, 0.478),
            is_light: true,
        }
    } else {
        Palette {
            bg_app: Color::from_rgb(0.067, 0.067, 0.075),
            bg_sidebar: Color::from_rgb(0.086, 0.086, 0.094),
            bg_card: Color::from_rgb(0.106, 0.106, 0.118),
            bg_surface_alt: Color::from_rgb(0.133, 0.133, 0.149),
            bg_input: Color::from_rgb(0.078, 0.078, 0.086),
            border: Color::from_rgb(0.173, 0.173, 0.192),
            border_hover: Color::from_rgb(0.259, 0.259, 0.290),
            text_primary: Color::from_rgb(0.929, 0.929, 0.937),
            text_muted: Color::from_rgb(0.604, 0.604, 0.639),
            primary_bg: Color::from_rgb(0.929, 0.929, 0.937),
            primary_hover: Color::WHITE,
            primary_press: Color::from_rgb(0.831, 0.831, 0.847),
            primary_text: Color::from_rgb(0.067, 0.067, 0.075),
            farol_red: Color::from_rgb(0.937, 0.267, 0.267),
            farol_yellow: Color::from_rgb(0.918, 0.702, 0.031),
            farol_green: Color::from_rgb(0.133, 0.773, 0.369),
            farol_neutral: Color::from_rgb(0.443, 0.443, 0.478),
            is_light: false,
        }
    }
}

pub fn farol_color(farol: Farol, p: Palette) -> Color {
    match farol {
        Farol::Red => p.farol_red,
        Farol::Yellow => p.farol_yellow,
        Farol::Green => p.farol_green,
        Farol::Neutral => p.farol_neutral,
    }
}

pub const fn font_bold() -> Font {
    Font {
        weight: Weight::Bold,
        ..Font::DEFAULT
    }
}

pub const fn font_semibold() -> Font {
    Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    }
}

pub fn app_background(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        background: Some(Background::Color(p.bg_app)),
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn sidebar_style(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        background: Some(Background::Color(p.bg_sidebar)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn card_style(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        background: Some(Background::Color(p.bg_card)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn subcard_style(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        background: Some(Background::Color(p.bg_surface_alt)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn farol_housing_style(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        background: Some(Background::Color(p.bg_surface_alt)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn farol_lamp_style(lamp: Farol, lit: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme: &Theme| {
        let p = palette(theme);
        let c = farol_color(lamp, p);
        let fill = if lit {
            c
        } else {
            let alpha = if p.is_light { 0.16 } else { 0.14 };
            Color::from_rgba(c.r, c.g, c.b, alpha)
        };
        container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn farol_strip_style(farol: Farol) -> impl Fn(&Theme) -> container::Style {
    move |theme: &Theme| {
        let p = palette(theme);
        let c = farol_color(farol, p);
        container::Style {
            background: Some(Background::Color(c)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 3.0.into(),
            },
            ..Default::default()
        }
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

pub fn banner_style(farol: Farol) -> impl Fn(&Theme) -> container::Style {
    move |theme: &Theme| {
        let p = palette(theme);
        let c = farol_color(farol, p);
        container::Style {
            background: Some(Background::Color(Color::from_rgba(
                c.r,
                c.g,
                c.b,
                if p.is_light { 0.08 } else { 0.12 },
            ))),
            text_color: Some(p.text_primary),
            border: Border {
                color: Color::from_rgba(c.r, c.g, c.b, 0.45),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn primary_button(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let bg = match status {
        button::Status::Hovered => p.primary_hover,
        button::Status::Pressed => p.primary_press,
        button::Status::Disabled => Color::from_rgba(p.primary_bg.r, p.primary_bg.g, p.primary_bg.b, 0.35),
        button::Status::Active => p.primary_bg,
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            p.primary_text
        },
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn secondary_button(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let (bg, border_color) = match status {
        button::Status::Hovered => (p.bg_surface_alt, p.border_hover),
        button::Status::Pressed => (p.bg_card, p.text_muted),
        button::Status::Disabled => (p.bg_card, p.border),
        button::Status::Active => (p.bg_card, p.border),
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            p.text_primary
        },
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn ghost_button(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(p.text_primary.r, p.text_primary.g, p.text_primary.b, 0.07),
        button::Status::Pressed => Color::from_rgba(p.text_primary.r, p.text_primary.g, p.text_primary.b, 0.12),
        _ => Color::TRANSPARENT,
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: p.text_muted,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn success_button(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let c = p.farol_green;
    let alpha = match status {
        button::Status::Hovered => 0.22,
        button::Status::Pressed => 0.30,
        button::Status::Disabled => 0.06,
        button::Status::Active => 0.14,
    };

    button::Style {
        background: Some(Background::Color(Color::from_rgba(c.r, c.g, c.b, alpha))),
        text_color: c,
        border: Border {
            color: Color::from_rgba(c.r, c.g, c.b, 0.45),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn danger_button(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let c = p.farol_red;
    let alpha = match status {
        button::Status::Hovered => 0.18,
        button::Status::Pressed => 0.26,
        button::Status::Disabled => 0.05,
        button::Status::Active => 0.09,
    };

    button::Style {
        background: Some(Background::Color(Color::from_rgba(c.r, c.g, c.b, alpha))),
        text_color: c,
        border: Border {
            color: Color::from_rgba(c.r, c.g, c.b, 0.38),
            width: 1.0,
            radius: 6.0.into(),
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
    move |theme: &Theme, status: button::Status| {
        let p = palette(theme);
        let base_bg = if active {
            p.bg_surface_alt
        } else {
            Color::TRANSPARENT
        };

        let background = match status {
            button::Status::Hovered if !active => {
                Color::from_rgba(p.text_primary.r, p.text_primary.g, p.text_primary.b, 0.05)
            }
            button::Status::Pressed => p.bg_surface_alt,
            _ => base_bg,
        };

        button::Style {
            background: Some(Background::Color(background)),
            text_color: if active { p.text_primary } else { p.text_muted },
            border: Border {
                color: if active { p.border } else { Color::TRANSPARENT },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let p = palette(theme);
    let border_color = match status {
        text_input::Status::Focused => p.text_primary,
        text_input::Status::Hovered => p.border_hover,
        text_input::Status::Active | text_input::Status::Disabled => p.border,
    };

    text_input::Style {
        background: Background::Color(p.bg_input),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 6.0.into(),
        },
        icon: p.text_muted,
        placeholder: Color::from_rgba(p.text_muted.r, p.text_muted.g, p.text_muted.b, 0.72),
        value: p.text_primary,
        selection: Color::from_rgba(p.text_primary.r, p.text_primary.g, p.text_primary.b, 0.18),
    }
}

pub fn text_editor_style(theme: &Theme, status: text_editor::Status) -> text_editor::Style {
    let p = palette(theme);
    let border_color = match status {
        text_editor::Status::Focused => p.text_primary,
        text_editor::Status::Hovered => p.border_hover,
        text_editor::Status::Active | text_editor::Status::Disabled => p.border,
    };

    text_editor::Style {
        background: Background::Color(p.bg_input),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 6.0.into(),
        },
        icon: p.text_muted,
        placeholder: Color::from_rgba(p.text_muted.r, p.text_muted.g, p.text_muted.b, 0.72),
        value: p.text_primary,
        selection: Color::from_rgba(p.text_primary.r, p.text_primary.g, p.text_primary.b, 0.18),
    }
}

pub fn pick_list_style(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let p = palette(theme);
    let border_color = match status {
        pick_list::Status::Opened => p.text_primary,
        pick_list::Status::Hovered => p.border_hover,
        pick_list::Status::Active => p.border,
    };

    pick_list::Style {
        text_color: p.text_primary,
        placeholder_color: p.text_muted,
        handle_color: p.text_muted,
        background: Background::Color(p.bg_input),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 6.0.into(),
        },
    }
}

pub fn pick_list_menu_style(theme: &Theme) -> menu::Style {
    let p = palette(theme);
    menu::Style {
        background: Background::Color(p.bg_card),
        border: Border {
            color: p.border_hover,
            width: 1.0,
            radius: 6.0.into(),
        },
        text_color: p.text_primary,
        selected_text_color: p.primary_text,
        selected_background: Background::Color(p.primary_bg),
    }
}

pub fn progress_bar_style(farol: Farol) -> impl Fn(&Theme) -> progress_bar::Style {
    move |theme: &Theme| {
        let p = palette(theme);
        progress_bar::Style {
            background: Background::Color(p.bg_surface_alt),
            bar: Background::Color(farol_color(farol, p)),
            border: Border {
                color: p.border,
                width: 0.5,
                radius: 4.0.into(),
            },
        }
    }
}

pub fn checkbox_style(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let p = palette(theme);
    let (is_checked, is_hovered) = match status {
        checkbox::Status::Active { is_checked } => (is_checked, false),
        checkbox::Status::Hovered { is_checked } => (is_checked, true),
        checkbox::Status::Disabled { is_checked } => (is_checked, false),
    };

    checkbox::Style {
        background: Background::Color(if is_checked { p.primary_bg } else { p.bg_input }),
        icon_color: p.primary_text,
        border: Border {
            color: if is_checked {
                p.primary_bg
            } else if is_hovered {
                p.border_hover
            } else {
                p.border
            },
            width: 1.2,
            radius: 4.0.into(),
        },
        text_color: Some(p.text_primary),
    }
}
