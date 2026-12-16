pub mod login;
pub mod sessions;
pub mod subjects;
pub mod tasks;
pub mod theme;
pub mod today;

use std::fmt;

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, Utc};
use iced::widget::image::Handle;
use iced::widget::{container, horizontal_rule, row, text, Column, Row, Space};
use iced::{Alignment, Color, Element, Length};
use shared::grades::GradeStatus;
use shared::models::{AssessmentKind, Task, TaskKind, TaskStatus};
use shared::moodle_import::sanitize_display_text;
use shared::presets::GradingPreset;
use shared::priority::PriorityBucket;
use uuid::Uuid;

use crate::ui::theme::Farol;
use crate::Message;

const DUCK_ICON_PNG: &[u8] = include_bytes!("../../assets/duck-icon.png");

pub fn app_logo_handle() -> Handle {
    Handle::from_bytes(DUCK_ICON_PNG)
}

pub fn farol_indicator<'a>(
    farol: Farol,
    label: &'a str,
    p: theme::Palette,
) -> Element<'a, Message> {
    let label_color = if label.is_empty() {
        p.text_muted
    } else {
        theme::farol_color(farol, p)
    };

    let lights = row![
        container(Space::with_width(8).height(8))
            .width(Length::Fixed(8.0))
            .height(Length::Fixed(8.0))
            .style(theme::farol_lamp_style(Farol::Red, farol == Farol::Red)),
        container(Space::with_width(8).height(8))
            .width(Length::Fixed(8.0))
            .height(Length::Fixed(8.0))
            .style(theme::farol_lamp_style(
                Farol::Yellow,
                farol == Farol::Yellow
            )),
        container(Space::with_width(8).height(8))
            .width(Length::Fixed(8.0))
            .height(Length::Fixed(8.0))
            .style(theme::farol_lamp_style(
                Farol::Green,
                farol == Farol::Green
            )),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    container(
        row![
            lights,
            text(label)
                .size(11)
                .font(theme::font_semibold())
                .color(label_color),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .padding([4, 9])
    .style(theme::farol_housing_style)
    .into()
}

pub fn task_farol_from_bucket(status: TaskStatus, bucket: PriorityBucket) -> (Farol, &'static str) {
    if status == TaskStatus::Done {
        return (Farol::Green, "Concluida");
    }
    match bucket {
        PriorityBucket::Overdue => (Farol::Red, "Atrasada"),
        PriorityBucket::Today => (Farol::Yellow, "Hoje"),
        PriorityBucket::Next7Days => {
            if status == TaskStatus::InProgress {
                (Farol::Yellow, "Em andamento")
            } else {
                (Farol::Green, "No prazo")
            }
        }
        PriorityBucket::Later | PriorityBucket::Backlog => {
            if status == TaskStatus::InProgress {
                (Farol::Yellow, "Em andamento")
            } else {
                (Farol::Green, "No prazo")
            }
        }
        PriorityBucket::Completed => (Farol::Green, "Concluida"),
    }
}

pub fn task_farol(task: &Task, now: DateTime<Utc>) -> (Farol, &'static str) {
    if task.status == TaskStatus::Done {
        return (Farol::Green, "Concluída");
    }
    match task.due_at {
        Some(due_at) if due_at < now => (Farol::Red, "Atrasada"),
        Some(due_at) => {
            let today = now.with_timezone(&Local).date_naive();
            let due_date = due_at.with_timezone(&Local).date_naive();
            let days_until = (due_date - today).num_days();
            if days_until <= 0 {
                (Farol::Yellow, "Vence hoje")
            } else if days_until <= 2 {
                (Farol::Yellow, "Prazo próximo")
            } else if task.status == TaskStatus::InProgress {
                (Farol::Yellow, "Em andamento")
            } else {
                (Farol::Green, "No prazo")
            }
        }
        None => {
            if task.status == TaskStatus::InProgress {
                (Farol::Yellow, "Em andamento")
            } else {
                (Farol::Green, "No prazo")
            }
        }
    }
}

pub fn grade_farol(status: GradeStatus) -> (Farol, &'static str) {
    match status {
        GradeStatus::NoAssessments => (Farol::Neutral, "Sem notas"),
        GradeStatus::GuaranteedPass => (Farol::Green, "Aprovação garantida"),
        GradeStatus::Passed => (Farol::Green, "Aprovado"),
        GradeStatus::OnTrack => (Farol::Green, "No caminho"),
        GradeStatus::AtRisk => (Farol::Yellow, "Em alerta"),
        GradeStatus::Impossible => (Farol::Red, "Meta crítica"),
        GradeStatus::Failed => (Farol::Red, "Reprovado"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetOption {
    TechnicalWithProject,
    TechnicalContinuadasOnly,
    Custom,
}

impl PresetOption {
    pub const ALL: [PresetOption; 3] = [
        PresetOption::TechnicalWithProject,
        PresetOption::TechnicalContinuadasOnly,
        PresetOption::Custom,
    ];

    pub fn to_preset(self) -> GradingPreset {
        match self {
            PresetOption::TechnicalWithProject => GradingPreset::TechnicalWithProject,
            PresetOption::TechnicalContinuadasOnly => GradingPreset::TechnicalContinuadasOnly,
            PresetOption::Custom => GradingPreset::Custom,
        }
    }
}

impl fmt::Display for PresetOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PresetOption::TechnicalWithProject => write!(f, "Técnica c/ Projeto (40/60)"),
            PresetOption::TechnicalContinuadasOnly => {
                write!(f, "Técnica Só Continuadas (25/35/40)")
            }
            PresetOption::Custom => write!(f, "Personalizada"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssessmentKindOption {
    Group,
    Delivery,
    Quiz,
    Exam,
    Project,
    Other,
}

impl AssessmentKindOption {
    pub const ALL: [AssessmentKindOption; 6] = [
        AssessmentKindOption::Group,
        AssessmentKindOption::Delivery,
        AssessmentKindOption::Quiz,
        AssessmentKindOption::Exam,
        AssessmentKindOption::Project,
        AssessmentKindOption::Other,
    ];

    pub fn to_kind(self) -> AssessmentKind {
        match self {
            AssessmentKindOption::Group => AssessmentKind::Group,
            AssessmentKindOption::Delivery => AssessmentKind::Delivery,
            AssessmentKindOption::Quiz => AssessmentKind::Quiz,
            AssessmentKindOption::Exam => AssessmentKind::Exam,
            AssessmentKindOption::Project => AssessmentKind::Project,
            AssessmentKindOption::Other => AssessmentKind::Other,
        }
    }
}

impl fmt::Display for AssessmentKindOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", assessment_kind_label(self.to_kind()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKindOption {
    Exam,
    Project,
    Delivery,
    Study,
    Other,
}

impl TaskKindOption {
    pub const ALL: [TaskKindOption; 5] = [
        TaskKindOption::Exam,
        TaskKindOption::Project,
        TaskKindOption::Delivery,
        TaskKindOption::Study,
        TaskKindOption::Other,
    ];

    pub fn to_kind(self) -> TaskKind {
        match self {
            TaskKindOption::Exam => TaskKind::Exam,
            TaskKindOption::Project => TaskKind::Project,
            TaskKindOption::Delivery => TaskKind::Delivery,
            TaskKindOption::Study => TaskKind::Study,
            TaskKindOption::Other => TaskKind::Other,
        }
    }

    pub fn from_kind(kind: TaskKind) -> Self {
        match kind {
            TaskKind::Exam => TaskKindOption::Exam,
            TaskKind::Project => TaskKindOption::Project,
            TaskKind::Delivery => TaskKindOption::Delivery,
            TaskKind::Study => TaskKindOption::Study,
            TaskKind::Other => TaskKindOption::Other,
        }
    }
}

impl fmt::Display for TaskKindOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", task_kind_label(self.to_kind()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffortOption(pub u8);

impl EffortOption {
    pub const ALL: [EffortOption; 5] = [
        EffortOption(1),
        EffortOption(2),
        EffortOption(3),
        EffortOption(4),
        EffortOption(5),
    ];
}

impl fmt::Display for EffortOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let desc = match self.0 {
            1 => "1 - Muito leve",
            2 => "2 - Leve",
            3 => "3 - Médio",
            4 => "4 - Alto",
            _ => "5 - Intenso",
        };
        write!(f, "{desc}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskFilter {
    All,
    Todo,
    InProgress,
    Done,
    NoDueDate,
}

impl TaskFilter {
    pub fn to_api_status(self) -> Option<TaskStatus> {
        match self {
            TaskFilter::All | TaskFilter::NoDueDate => None,
            TaskFilter::Todo => Some(TaskStatus::Todo),
            TaskFilter::InProgress => Some(TaskStatus::InProgress),
            TaskFilter::Done => Some(TaskStatus::Done),
        }
    }

    pub fn matches_task(self, task: &Task) -> bool {
        match self {
            TaskFilter::All => true,
            TaskFilter::Todo => task.status == TaskStatus::Todo,
            TaskFilter::InProgress => task.status == TaskStatus::InProgress,
            TaskFilter::Done => task.status == TaskStatus::Done,
            TaskFilter::NoDueDate => task.due_at.is_none(),
        }
    }
}

#[derive(Debug, Clone, Eq)]
pub struct SubjectOption {
    pub id: Option<Uuid>,
    pub label: String,
}

impl PartialEq for SubjectOption {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl fmt::Display for SubjectOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label)
    }
}

#[derive(Debug, Clone, Eq)]
pub struct ParentAssessmentOption {
    pub id: Option<Uuid>,
    pub label: String,
}

impl PartialEq for ParentAssessmentOption {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl fmt::Display for ParentAssessmentOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label)
    }
}

pub fn assessment_kind_label(kind: AssessmentKind) -> &'static str {
    match kind {
        AssessmentKind::Group => "Grupo",
        AssessmentKind::Delivery => "Entrega",
        AssessmentKind::Quiz => "Questionário",
        AssessmentKind::Exam => "Prova",
        AssessmentKind::Project => "Projeto",
        AssessmentKind::Other => "Outro",
    }
}

pub fn task_kind_label(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Exam => "Prova",
        TaskKind::Project => "Projeto",
        TaskKind::Delivery => "Entrega",
        TaskKind::Study => "Estudo",
        TaskKind::Other => "Outro",
    }
}

pub fn task_status_label(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Todo => "A fazer",
        TaskStatus::InProgress => "Em andamento",
        TaskStatus::Done => "Concluída",
    }
}

pub fn next_task_status(status: TaskStatus) -> TaskStatus {
    match status {
        TaskStatus::Todo => TaskStatus::InProgress,
        TaskStatus::InProgress => TaskStatus::Done,
        TaskStatus::Done => TaskStatus::Todo,
    }
}

pub fn next_task_status_action_label(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Todo => "Iniciar",
        TaskStatus::InProgress => "Concluir",
        TaskStatus::Done => "Reabrir",
    }
}

pub fn parse_hex_color(hex: Option<&str>) -> Option<Color> {
    let raw = hex?.trim().strip_prefix('#')?;
    if raw.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some(Color::from_rgb8(r, g, b))
}

pub fn parse_f64_pt(raw: &str) -> Result<f64, String> {
    let normalized = raw.trim().replace(',', ".");
    if normalized.is_empty() {
        return Err("Valor numérico vazio.".to_string());
    }
    let val = normalized
        .parse::<f64>()
        .map_err(|_| format!("Número inválido: \"{raw}\""))?;
    if !val.is_finite() {
        return Err("Valor numérico inválido.".to_string());
    }
    Ok(val)
}

pub fn parse_optional_date(raw: &str) -> Result<Option<NaiveDate>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| format!("Data inválida \"{trimmed}\". Use o formato AAAA-MM-DD."))
}

pub fn parse_optional_due_at(raw: &str) -> Result<Option<DateTime<Utc>>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let naive_dt = NaiveDateTime::parse_from_str(trimmed, "%d/%m/%Y %H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M"))
        .or_else(|_| {
            NaiveDate::parse_from_str(trimmed, "%d/%m/%Y")
                .or_else(|_| NaiveDate::parse_from_str(trimmed, "%Y-%m-%d"))
                .and_then(|d| {
                    d.and_hms_opt(23, 59, 0)
                        .ok_or_else(|| NaiveDate::parse_from_str("x", "%Y-%m-%d").unwrap_err())
                })
        })
        .map_err(|_| {
            format!(
                "Prazo inválido \"{trimmed}\". Use DD/MM/AAAA HH:MM ou AAAA-MM-DD."
            )
        })?;

    let local_dt = naive_dt
        .and_local_timezone(Local)
        .earliest()
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|| naive_dt.and_utc());
    Ok(Some(local_dt))
}

pub fn format_date_br(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

pub fn format_datetime_br(dt: DateTime<Utc>) -> String {
    dt.with_timezone(&Local)
        .format("%d/%m/%Y %H:%M")
        .to_string()
}

pub fn preview_description(desc: &str) -> String {
    let sanitized = sanitize_display_text(desc);
    let first_line = sanitized
        .lines()
        .map(|l| l.replace('\t', " | "))
        .map(|l| l.trim().trim_matches('|').trim().to_string())
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let chars: Vec<char> = first_line.chars().collect();
    if chars.len() > 95 {
        let truncated: String = chars[..95].iter().collect();
        format!("{truncated}...")
    } else if sanitized.lines().filter(|l| !l.trim().is_empty()).count() > 1 {
        format!("{first_line}...")
    } else {
        first_line
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DescriptionBlock {
    Heading(String),
    ListItem { marker: String, text: String },
    Table(Vec<Vec<String>>),
    Paragraph(String),
}

fn split_table_row(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() >= 3 {
        let cells: Vec<String> = trimmed[1..trimmed.len() - 1]
            .split('|')
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .collect();
        if cells.len() >= 2 {
            return Some(cells);
        }
    }
    if trimmed.contains('\t') {
        let cells: Vec<String> = trimmed
            .split('\t')
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .collect();
        if cells.len() >= 2 {
            return Some(cells);
        }
    }
    None
}

fn split_list_item(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("- ") {
        let body = rest.trim();
        if !body.is_empty() {
            return Some(("-".to_string(), body.to_string()));
        }
    }
    let mut chars = trimmed.chars().peekable();
    let mut num = String::new();
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() && num.len() < 2 {
            num.push(c);
            chars.next();
        } else {
            break;
        }
    }
    if !num.is_empty() && matches!(chars.peek(), Some('.') | Some(')')) {
        let sep = chars.next().unwrap();
        if matches!(chars.peek(), Some(' ')) {
            let rest: String = chars.collect();
            let body = rest.trim();
            if !body.is_empty() {
                return Some((format!("{num}{sep}"), body.to_string()));
            }
        }
    }
    None
}

fn is_description_heading(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.len() > 78 {
        return false;
    }
    if split_list_item(trimmed).is_some() || split_table_row(trimmed).is_some() {
        return false;
    }
    if trimmed.ends_with(':') {
        return true;
    }
    let words = trimmed.split_whitespace().count();
    let ends_sentence = trimmed.ends_with('.') || trimmed.ends_with('?') || trimmed.ends_with('!');
    words <= 9 && !ends_sentence && trimmed.chars().next().is_some_and(char::is_uppercase)
}

/// Converte o texto da descrição em blocos estruturados (seções, listas, tabelas e parágrafos),
/// garantindo remoção defensiva de TABs e caracteres não suportados pela fonte.
pub fn parse_description_blocks(desc: &str) -> Vec<DescriptionBlock> {
    let sanitized = sanitize_display_text(desc);
    let mut lines: Vec<String> = Vec::new();
    for raw in sanitized.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            lines.push(String::new());
            continue;
        }
        // Defesa extra para tarefas antigas com grid numerado separado por TAB ("O que aconteceu?\t2. Diagnóstica")
        if trimmed.contains('\t') {
            let parts: Vec<&str> = trimmed
                .split('\t')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect();
            if parts.len() >= 2 && parts.iter().skip(1).any(|p| split_list_item(p).is_some()) {
                for p in parts {
                    lines.push(p.to_string());
                }
                continue;
            }
        }
        lines.push(trimmed.to_string());
    }

    let mut blocks: Vec<DescriptionBlock> = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = &lines[i];
        if line.is_empty() {
            i += 1;
            continue;
        }

        // Agrupa linhas tabulares consecutivas em uma única tabela visual
        if split_table_row(line).is_some() {
            let mut rows = Vec::new();
            while i < lines.len() {
                if let Some(cells) = split_table_row(&lines[i]) {
                    rows.push(cells);
                    i += 1;
                } else {
                    break;
                }
            }
            if rows.len() >= 2 {
                blocks.push(DescriptionBlock::Table(rows));
            } else if let Some(single) = rows.into_iter().next() {
                blocks.push(DescriptionBlock::Paragraph(single.join("  |  ")));
            }
            continue;
        }

        if let Some((marker, body)) = split_list_item(line) {
            blocks.push(DescriptionBlock::ListItem {
                marker,
                text: body.replace('\t', "  "),
            });
            i += 1;
            continue;
        }

        if is_description_heading(line) {
            blocks.push(DescriptionBlock::Heading(line.replace('\t', "  ")));
            i += 1;
            continue;
        }

        blocks.push(DescriptionBlock::Paragraph(line.replace('\t', "  ")));
        i += 1;
    }

    blocks
}

pub fn render_task_description<'a>(desc: &'a str, p: theme::Palette) -> Element<'a, Message> {
    let blocks = parse_description_blocks(desc);
    let mut col = Column::new().spacing(6).width(Length::Fill);

    for (idx, block) in blocks.into_iter().enumerate() {
        match block {
            DescriptionBlock::Heading(title) => {
                if idx > 0 {
                    col = col.push(Space::with_height(4));
                }
                col = col.push(
                    text(title)
                        .size(13)
                        .font(theme::font_semibold())
                        .color(p.text_primary),
                );
            }
            DescriptionBlock::ListItem { marker, text: body } => {
                let item_row = row![
                    Space::with_width(6),
                    text(marker)
                        .size(12)
                        .font(theme::font_semibold())
                        .color(p.text_muted),
                    text(body)
                        .size(13)
                        .color(p.text_primary)
                        .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Start);
                col = col.push(item_row);
            }
            DescriptionBlock::Table(rows) => {
                let mut table_col = Column::new().spacing(0).width(Length::Fill);
                for (row_idx, cells) in rows.into_iter().enumerate() {
                    if row_idx > 0 {
                        table_col = table_col.push(horizontal_rule(1));
                    }
                    let is_header = row_idx == 0;
                    let col_count = cells.len();
                    let mut r = Row::new().spacing(12).align_y(Alignment::Start);
                    for (col_idx, cell) in cells.into_iter().enumerate() {
                        let portion: u16 = match (col_count, col_idx) {
                            (3, 0) => 2,
                            (3, 1) => 3,
                            (3, 2) => 2,
                            (2, 0) => 2,
                            (2, 1) => 3,
                            _ => 1,
                        };
                        let cell_widget = if is_header || col_idx == 0 {
                            text(cell)
                                .size(12)
                                .font(theme::font_semibold())
                                .color(p.text_primary)
                                .width(Length::FillPortion(portion))
                        } else {
                            text(cell)
                                .size(12)
                                .color(p.text_muted)
                                .width(Length::FillPortion(portion))
                        };
                        r = r.push(cell_widget);
                    }
                    let row_container = container(r)
                        .padding([7, 10])
                        .width(Length::Fill)
                        .style(if is_header {
                            theme::subcard_style
                        } else {
                            theme::card_style
                        });
                    table_col = table_col.push(row_container);
                }

                if idx > 0 {
                    col = col.push(Space::with_height(4));
                }
                col = col.push(
                    container(table_col)
                        .width(Length::Fill)
                        .style(theme::card_style),
                );
                col = col.push(Space::with_height(4));
            }
            DescriptionBlock::Paragraph(body) => {
                col = col.push(text(body).size(13).color(p.text_primary));
            }
        }
    }

    container(col)
        .padding(14)
        .width(Length::Fill)
        .style(theme::subcard_style)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use std::fs;
    use std::path::Path;

    #[test]
    fn parses_hex_colors_safely() {
        let parsed = parse_hex_color(Some("#4B83FF")).expect("cor válida");
        assert!((parsed.r - (0x4B as f32 / 255.0)).abs() < 1e-4);
        assert!(parse_hex_color(Some("invalid")).is_none());
        assert!(parse_hex_color(None).is_none());
    }

    #[test]
    fn preview_description_truncates_multiline_and_long_text() {
        assert_eq!(preview_description("Linha 1\nLinha 2"), "Linha 1...");
        let long = "a".repeat(120);
        assert!(preview_description(&long).ends_with("..."));
        assert!(!preview_description("Col1\tCol2\nLinha 2").contains('\t'));
    }

    #[test]
    fn parse_description_blocks_builds_headings_lists_and_tables_without_tabs() {
        let sample = "\
Mini Desafio: As 4 Análises
Você acaba de entrar como analista.
1. Descritiva
O que aconteceu?\t2. Diagnóstica
A base de dados
| Arquivo | O que tem | Chave para juntar |
| olist_orders_dataset | Status do pedido | order_id |
";
        let blocks = parse_description_blocks(sample);
        assert!(matches!(blocks[0], DescriptionBlock::Heading(_)));
        assert!(matches!(blocks[1], DescriptionBlock::Paragraph(_)));
        assert!(matches!(
            blocks[2],
            DescriptionBlock::ListItem { ref marker, .. } if marker == "1."
        ));
        assert!(blocks.iter().any(|b| matches!(
            b,
            DescriptionBlock::ListItem { marker, text }
            if marker == "2." && text == "Diagnóstica"
        )));
        assert!(blocks.iter().any(|b| matches!(
            b,
            DescriptionBlock::Table(rows) if rows.len() == 2 && rows[0].len() == 3
        )));
    }

    #[test]
    fn parse_optional_due_at_accepts_br_and_iso_formats() {
        assert!(parse_optional_due_at("").unwrap().is_none());
        assert!(parse_optional_due_at("2026-12-18").unwrap().is_some());
        assert!(parse_optional_due_at("18/12/2026 23:59").unwrap().is_some());
        assert!(parse_optional_due_at("2026-12-18 19:30").unwrap().is_some());
        assert!(parse_optional_due_at("invalido").is_err());
    }

    #[test]
    fn parses_comma_and_dot_decimals() {
        assert!((parse_f64_pt("7,5").unwrap() - 7.5).abs() < 1e-6);
        assert!((parse_f64_pt("6.0").unwrap() - 6.0).abs() < 1e-6);
        assert!(parse_f64_pt("abc").is_err());
    }

    #[test]
    fn task_and_grade_farol_cover_traffic_light_states() {
        let now = Utc::now();
        let base = Task {
            id: Uuid::new_v4(),
            subject_id: None,
            assessment_id: None,
            title: "Entrega".to_string(),
            description: None,
            kind: TaskKind::Delivery,
            status: TaskStatus::Todo,
            due_at: Some(now - Duration::hours(3)),
            effort: 2,
            manual_boost: 0,
            external_source: None,
            external_id: None,
            external_url: None,
        };
        assert_eq!(task_farol(&base, now).0, Farol::Red);

        let mut soon = base.clone();
        soon.due_at = Some(now + Duration::hours(6));
        assert_eq!(task_farol(&soon, now).0, Farol::Yellow);

        let mut safe = base.clone();
        safe.due_at = Some(now + Duration::days(5));
        assert_eq!(task_farol(&safe, now).0, Farol::Green);

        let mut done = base;
        done.status = TaskStatus::Done;
        assert_eq!(task_farol(&done, now).0, Farol::Green);

        assert_eq!(grade_farol(GradeStatus::NoAssessments).0, Farol::Neutral);
        assert_eq!(grade_farol(GradeStatus::AtRisk).0, Farol::Yellow);
        assert_eq!(grade_farol(GradeStatus::Impossible).0, Farol::Red);
        assert_eq!(grade_farol(GradeStatus::OnTrack).0, Farol::Green);
    }

    fn collect_rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    collect_rs_files(&path, out);
                } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                    out.push(path);
                }
            }
        }
    }

    #[test]
    fn ui_sources_contain_no_unsupported_unicode_glyphs() {
        let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        collect_rs_files(&src_dir, &mut files);
        assert!(!files.is_empty());

        for file in files {
            let content = fs::read_to_string(&file).expect("read ui source file");
            for (line_idx, line) in content.lines().enumerate() {
                for ch in line.chars() {
                    assert!(
                        (ch as u32) <= 0x00FF,
                        "Caractere Unicode fora de ASCII/Latin-1 encontrado em {}:{}: '{}' (U+{:04X})",
                        file.display(),
                        line_idx + 1,
                        ch,
                        ch as u32
                    );
                }
            }
        }
    }
}
