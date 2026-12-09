pub mod login;
pub mod subjects;
pub mod tasks;
pub mod theme;
pub mod today;

use std::fmt;

use chrono::{DateTime, Local, NaiveDate, Utc};
use iced::widget::image::Handle;
use iced::Color;
use shared::grades::GradeStatus;
use shared::models::{AssessmentKind, TaskKind, TaskStatus};
use shared::presets::GradingPreset;
use uuid::Uuid;

const DUCK_ICON_PNG: &[u8] = include_bytes!("../../assets/duck-icon.png");

pub fn app_logo_handle() -> Handle {
    Handle::from_bytes(DUCK_ICON_PNG)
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
            1 => "1 — Muito leve",
            2 => "2 — Leve",
            3 => "3 — Médio",
            4 => "4 — Alto",
            _ => "5 — Intenso",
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
}

impl TaskFilter {
    pub fn to_api_status(self) -> Option<TaskStatus> {
        match self {
            TaskFilter::All => None,
            TaskFilter::Todo => Some(TaskStatus::Todo),
            TaskFilter::InProgress => Some(TaskStatus::InProgress),
            TaskFilter::Done => Some(TaskStatus::Done),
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

pub fn grade_status_label(status: GradeStatus) -> &'static str {
    match status {
        GradeStatus::NoAssessments => "Sem avaliações",
        GradeStatus::GuaranteedPass => "Aprovação garantida",
        GradeStatus::Passed => "Aprovado",
        GradeStatus::OnTrack => "No caminho certo",
        GradeStatus::AtRisk => "Em alerta",
        GradeStatus::Impossible => "Meta inatingível",
        GradeStatus::Failed => "Reprovado",
    }
}

pub fn grade_status_color(status: GradeStatus) -> Color {
    match status {
        GradeStatus::NoAssessments => theme::TEXT_MUTED,
        GradeStatus::GuaranteedPass | GradeStatus::Passed => theme::ACCENT_GREEN,
        GradeStatus::OnTrack => theme::ACCENT_BLUE,
        GradeStatus::AtRisk => theme::ACCENT_AMBER,
        GradeStatus::Impossible | GradeStatus::Failed => theme::ACCENT_RED,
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

pub fn task_kind_color(kind: TaskKind) -> Color {
    match kind {
        TaskKind::Exam => theme::ACCENT_RED,
        TaskKind::Project => theme::ACCENT_PURPLE,
        TaskKind::Delivery => theme::ACCENT_GOLD,
        TaskKind::Study => theme::ACCENT_BLUE,
        TaskKind::Other => theme::TEXT_MUTED,
    }
}

pub fn task_status_label(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Todo => "A fazer",
        TaskStatus::InProgress => "Em andamento",
        TaskStatus::Done => "Concluída",
    }
}

pub fn task_status_color(status: TaskStatus) -> Color {
    match status {
        TaskStatus::Todo => theme::TEXT_MUTED,
        TaskStatus::InProgress => theme::ACCENT_AMBER,
        TaskStatus::Done => theme::ACCENT_GREEN,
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
    let Some(date) = parse_optional_date(raw)? else {
        return Ok(None);
    };
    let naive_dt = date
        .and_hms_opt(23, 59, 0)
        .ok_or_else(|| "Horário inválido para a data informada.".to_string())?;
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
    let first_line = desc
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let chars: Vec<char> = first_line.chars().collect();
    if chars.len() > 95 {
        let truncated: String = chars[..95].iter().collect();
        format!("{truncated}…")
    } else if desc.lines().filter(|l| !l.trim().is_empty()).count() > 1 {
        format!("{first_line}…")
    } else {
        first_line.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_colors_safely() {
        let parsed = parse_hex_color(Some("#4B83FF")).expect("cor válida");
        assert!((parsed.r - (0x4B as f32 / 255.0)).abs() < 1e-4);
        assert!(parse_hex_color(Some("invalid")).is_none());
        assert!(parse_hex_color(None).is_none());
    }

    #[test]
    fn preview_description_truncates_multiline_and_long_text() {
        assert_eq!(
            preview_description("Linha 1\nLinha 2"),
            "Linha 1…"
        );
        let long = "a".repeat(120);
        assert!(preview_description(&long).ends_with('…'));
    }

    #[test]
    fn parses_comma_and_dot_decimals() {
        assert!((parse_f64_pt("7,5").unwrap() - 7.5).abs() < 1e-6);
        assert!((parse_f64_pt("6.0").unwrap() - 6.0).abs() < 1e-6);
        assert!(parse_f64_pt("abc").is_err());
    }
}
