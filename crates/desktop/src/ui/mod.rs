pub mod login;
pub mod subjects;
pub mod tasks;
pub mod theme;
pub mod today;

use std::fmt;

use chrono::{DateTime, Local, NaiveDate, Utc};
use iced::widget::image::Handle;
use iced::widget::{container, row, text, Space};
use iced::{Alignment, Color, Element, Length};
use shared::grades::GradeStatus;
use shared::models::{AssessmentKind, Task, TaskKind, TaskStatus};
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
        format!("{truncated}...")
    } else if desc.lines().filter(|l| !l.trim().is_empty()).count() > 1 {
        format!("{first_line}...")
    } else {
        first_line.to_string()
    }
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
