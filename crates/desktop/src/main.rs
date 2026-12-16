#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod api;
mod moodle_sync;
mod storage;
mod ui;

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, Local, Utc};
use iced::widget::{
    button, column, container, horizontal_space, image, row, text, text_editor, Space,
};
use iced::{Alignment, Element, Length, Size, Task, Theme};
use shared::dto::{
    AuthResponse, BulkImportTasksResponse, CreateAssessmentRequest, CreateSemesterRequest,
    CreateSubjectRequest, CreateTaskRequest, LoginRequest, RegisterRequest, SessionInfo,
    SubjectAssessmentsResponse, SubjectDashboardItem, TodayDashboardResponse, UpdateTaskRequest,
    UserInfo,
};
use shared::grades::SubjectGradeSummary;
use shared::models::{
    Assessment, Semester, Subject, Task as StudyTask, TaskStatus, DEFAULT_PASSING_GRADE,
};
use shared::moodle_import::{
    is_only_url_paste, parse_moodle_text, ImportDuplicateStatus, ParsedMoodleTask,
};
use uuid::Uuid;

use crate::api::{ApiClient, ApiError};
use crate::moodle_sync::parser::{
    MoodleCompletionStatus, SyncItemState, SyncedMoodleItem, STALE_ACTIVITY_DAYS,
};
use crate::moodle_sync::{MoodleSyncOptions, MoodleSyncReport};
use crate::ui::{
    format_datetime_br, parse_f64_pt, parse_optional_date, parse_optional_due_at, theme,
    AssessmentKindOption, EffortOption, ParentAssessmentOption, PresetOption, SubjectOption,
    TaskFilter, TaskKindOption,
};

fn main() -> iced::Result {
    iced::application(App::title, App::update, App::view)
        .theme(App::theme)
        .window(iced::window::Settings {
            size: Size::new(1280.0, 840.0),
            min_size: Some(Size::new(920.0, 620.0)),
            icon: load_window_icon(),
            ..Default::default()
        })
        .run_with(App::new)
}

fn load_window_icon() -> Option<iced::window::Icon> {
    let bytes = include_bytes!("../assets/duck-icon.png");
    let img = ::image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    iced::window::icon::from_rgba(img.into_raw(), w, h).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    RestoringSession,
    Auth,
    Main,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    Login,
    Register,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Today,
    Subjects,
    Tasks,
    Sessions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoodlePanelMode {
    AutoSync,
    PasteText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoodleSyncKind {
    FullSync,
    VerifyPending,
}

#[derive(Debug, Clone)]
pub struct MoodleImportDraft {
    pub selected: bool,
    pub parsed: ParsedMoodleTask,
    pub title_input: String,
    pub due_input: String,
    pub original_due_input: String,
    pub subject_id: Option<Uuid>,
    pub status: TaskStatus,
    pub external_source: Option<String>,
    pub external_id: Option<String>,
    pub external_url: Option<String>,
    pub update_summary: Option<String>,
    pub completion_status: MoodleCompletionStatus,
    pub completion_reason: Option<String>,
    pub is_stale_past: bool,
    pub is_from_auto_sync: bool,
}

pub struct App {
    pub(crate) screen: Screen,
    pub(crate) active_tab: Tab,
    pub(crate) api: Option<ApiClient>,
    pub(crate) current_user: Option<UserInfo>,

    pending_requests: usize,
    pub(crate) busy: bool,
    pub(crate) busy_message: String,
    pub(crate) error_message: Option<String>,
    pub(crate) info_message: Option<String>,

    // Auth form
    pub(crate) auth_mode: AuthMode,
    pub(crate) theme_is_light: bool,
    pub(crate) show_server_config: bool,
    pub(crate) server_url_input: String,
    pub(crate) email_input: String,
    pub(crate) password_input: String,
    pub(crate) display_name_input: String,
    pub(crate) device_name_input: String,
    pub(crate) health_status: Option<String>,

    // Loaded domain data
    pub(crate) today_dashboard: Option<TodayDashboardResponse>,
    pub(crate) semesters: Vec<Semester>,
    pub(crate) selected_semester_id: Option<Uuid>,
    pub(crate) subjects: Vec<SubjectDashboardItem>,
    pub(crate) opened_subject: Option<SubjectAssessmentsResponse>,
    pub(crate) subject_assessments_cache: HashMap<Uuid, SubjectAssessmentsResponse>,
    pub(crate) assessment_score_inputs: HashMap<Uuid, String>,
    pub(crate) grade_sim_active: bool,
    pub(crate) grade_sim_inputs: HashMap<Uuid, String>,
    pub(crate) tasks: Vec<StudyTask>,
    pub(crate) task_filter: TaskFilter,
    pub(crate) task_search_query: String,
    pub(crate) expanded_task_ids: HashSet<Uuid>,

    // Sessions management
    pub(crate) sessions: Vec<SessionInfo>,
    pub(crate) sessions_loaded: bool,

    // Inline task editing
    pub(crate) editing_task_id: Option<Uuid>,
    pub(crate) edit_task_title: String,
    pub(crate) edit_task_description: text_editor::Content,
    pub(crate) edit_task_kind: TaskKindOption,
    pub(crate) edit_task_effort: EffortOption,
    pub(crate) edit_task_due_date: String,
    pub(crate) edit_task_subject_id: Option<Uuid>,

    // Collapsible forms
    pub(crate) show_new_semester_form: bool,
    pub(crate) show_new_subject_form: bool,
    pub(crate) show_new_task_form: bool,
    pub(crate) show_moodle_import: bool,

    // Moodle sync & paste importer
    pub(crate) moodle_panel_mode: MoodlePanelMode,
    pub(crate) moodle_url_input: String,
    pub(crate) moodle_scan_courses: bool,
    pub(crate) moodle_fetch_descriptions: bool,
    pub(crate) moodle_include_old: bool,
    pub(crate) moodle_hide_no_due: bool,
    pub(crate) moodle_ephemeral_profile: bool,
    pub(crate) moodle_syncing: bool,
    pub(crate) moodle_import_editor: text_editor::Content,
    pub(crate) moodle_import_preview: Vec<MoodleImportDraft>,
    pub(crate) moodle_import_feedback: Option<String>,

    // New semester form
    pub(crate) new_semester_name: String,
    pub(crate) new_semester_starts_on: String,
    pub(crate) new_semester_ends_on: String,
    pub(crate) new_semester_active: bool,

    // New subject form
    pub(crate) new_subject_name: String,
    pub(crate) new_subject_code: String,
    pub(crate) new_subject_preset: PresetOption,
    pub(crate) new_subject_passing_grade: String,

    // New assessment form
    pub(crate) new_assessment_name: String,
    pub(crate) new_assessment_kind: AssessmentKindOption,
    pub(crate) new_assessment_parent_id: Option<Uuid>,
    pub(crate) new_assessment_weight: String,
    pub(crate) new_assessment_max_score: String,
    pub(crate) new_assessment_due_date: String,
    pub(crate) new_assessment_notes: String,

    // New task form
    pub(crate) new_task_title: String,
    pub(crate) new_task_description: String,
    pub(crate) new_task_kind: TaskKindOption,
    pub(crate) new_task_effort: EffortOption,
    pub(crate) new_task_due_date: String,
    pub(crate) new_task_subject_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub enum Message {
    // Session & auth
    SessionRestored(Result<(UserInfo, TodayDashboardResponse), ApiError>),
    AuthModeChanged(AuthMode),
    ToggleServerConfig,
    ServerUrlChanged(String),
    EmailChanged(String),
    PasswordChanged(String),
    DisplayNameChanged(String),
    DeviceNameChanged(String),
    CheckServerHealth,
    ServerHealthChecked(Result<(), ApiError>),
    SubmitAuth,
    AuthCompleted(Result<AuthResponse, ApiError>),
    LogoutPressed,
    LogoutCompleted,

    // Navigation & global actions
    SelectTab(Tab),
    ToggleTheme,
    RefreshAll,
    DismissBanner,

    // Loaded data
    TodayLoaded(Result<TodayDashboardResponse, ApiError>),
    SemestersLoaded(Result<Vec<Semester>, ApiError>),
    SubjectsLoaded(Result<Vec<SubjectDashboardItem>, ApiError>),
    SubjectAssessmentsLoaded(Result<SubjectAssessmentsResponse, ApiError>),
    TasksLoaded(Result<Vec<StudyTask>, ApiError>),

    // Semesters
    ToggleNewSemesterForm,
    SelectSemester(Uuid),
    NewSemesterNameChanged(String),
    NewSemesterStartsOnChanged(String),
    NewSemesterEndsOnChanged(String),
    NewSemesterActiveChanged(bool),
    CreateSemester,
    SemesterCreated(Result<Semester, ApiError>),

    // Subjects
    ToggleNewSubjectForm,
    NewSubjectNameChanged(String),
    NewSubjectCodeChanged(String),
    NewSubjectPresetChanged(PresetOption),
    NewSubjectPassingGradeChanged(String),
    CreateSubject,
    SubjectCreated(Result<SubjectDashboardItem, ApiError>),
    DeleteSubject(Uuid),
    SubjectDeleted(Uuid, Result<(), ApiError>),
    OpenSubject(Uuid),
    CloseSubjectDetail,

    // Assessments
    AssessmentScoreInputChanged(Uuid, String),
    SaveAssessmentScore(Uuid),
    ClearAssessmentScore(Uuid),
    AssessmentScoreUpdated(Uuid, Option<f64>, Result<SubjectGradeSummary, ApiError>),
    NewAssessmentNameChanged(String),
    NewAssessmentKindChanged(AssessmentKindOption),
    NewAssessmentParentChanged(ParentAssessmentOption),
    NewAssessmentWeightChanged(String),
    NewAssessmentMaxScoreChanged(String),
    NewAssessmentDueDateChanged(String),
    NewAssessmentNotesChanged(String),
    CreateAssessment,
    AssessmentCreated(Result<Assessment, ApiError>),
    DeleteAssessment(Uuid),
    AssessmentDeleted(Result<(), ApiError>),

    // Tasks
    ToggleNewTaskForm,
    ToggleTaskDetails(Uuid),
    TaskSearchChanged(String),
    TaskFilterChanged(TaskFilter),
    NewTaskTitleChanged(String),
    NewTaskDescriptionChanged(String),
    NewTaskKindChanged(TaskKindOption),
    NewTaskEffortChanged(EffortOption),
    NewTaskDueDateChanged(String),
    NewTaskSubjectChanged(SubjectOption),
    CreateTask,
    TaskCreated(Result<StudyTask, ApiError>),
    SetTaskStatus(Uuid, TaskStatus),
    TaskUpdated(Result<StudyTask, ApiError>),
    DeleteTask(Uuid),
    TaskDeleted(Uuid, Result<(), ApiError>),

    // Moodle sync & paste importer
    OpenMoodleSyncPanel,
    ToggleMoodleImport,
    SetMoodlePanelMode(MoodlePanelMode),
    MoodleUrlChanged(String),
    ToggleMoodleScanCourses(bool),
    ToggleMoodleFetchDescriptions(bool),
    ToggleMoodleIncludeOld(bool),
    ToggleMoodleHideNoDue(bool),
    ToggleMoodleEphemeralProfile(bool),
    StartMoodleSync,
    VerifyPendingMoodleTasks,
    OpenAndVerifyPendingMoodleTasks,
    MoodleSyncFinished(MoodleSyncKind, Result<MoodleSyncReport, String>),
    DisconnectMoodle,
    CompleteOldMoodleTasks,
    SelectAllNewMoodleItems,
    DeselectAllMoodleItems,
    OpenExternalUrl(String),
    MoodleImportEditorAction(text_editor::Action),
    ParseMoodleImport,
    ClearMoodleImport,
    ToggleMoodleImportItem(usize, bool),
    SetMoodleImportItemTitle(usize, String),
    SetMoodleImportItemDue(usize, String),
    SetMoodleImportItemSubject(usize, SubjectOption),
    ConfirmMoodleImport,
    MoodleImportCompleted(Result<BulkImportTasksResponse, ApiError>),

    // Grade simulator
    ToggleGradeSimulation,
    GradeSimInputChanged(Uuid, String),
    ResetGradeSimulation,

    // Inline task editing
    StartEditTask(Uuid),
    CancelEditTask,
    EditTaskTitleChanged(String),
    EditTaskDescAction(text_editor::Action),
    EditTaskKindChanged(TaskKindOption),
    EditTaskEffortChanged(EffortOption),
    EditTaskDueChanged(String),
    EditTaskSubjectChanged(SubjectOption),
    SaveEditTask,

    // Sessions management
    LoadSessions,
    SessionsLoaded(Result<Vec<SessionInfo>, ApiError>),
    RevokeSession(Uuid),
    SessionRevoked(Uuid, Result<(), ApiError>),
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let server_url = storage::initial_api_base_url();
        let device_name = storage::default_device_name();
        let theme_is_light = storage::load_theme_is_light();
        let moodle_url = storage::load_moodle_base_url().unwrap_or_default();

        let mut app = Self {
            screen: Screen::Auth,
            active_tab: Tab::Today,
            api: None,
            current_user: None,
            pending_requests: 0,
            busy: false,
            busy_message: String::new(),
            error_message: None,
            info_message: None,

            auth_mode: AuthMode::Login,
            theme_is_light,
            show_server_config: false,
            server_url_input: server_url.clone(),
            email_input: String::new(),
            password_input: String::new(),
            display_name_input: String::new(),
            device_name_input: device_name,
            health_status: None,

            today_dashboard: None,
            semesters: Vec::new(),
            selected_semester_id: None,
            subjects: Vec::new(),
            opened_subject: None,
            subject_assessments_cache: HashMap::new(),
            assessment_score_inputs: HashMap::new(),
            grade_sim_active: false,
            grade_sim_inputs: HashMap::new(),
            tasks: Vec::new(),
            task_filter: TaskFilter::All,
            task_search_query: String::new(),
            expanded_task_ids: HashSet::new(),

            sessions: Vec::new(),
            sessions_loaded: false,

            editing_task_id: None,
            edit_task_title: String::new(),
            edit_task_description: text_editor::Content::new(),
            edit_task_kind: TaskKindOption::Delivery,
            edit_task_effort: EffortOption(3),
            edit_task_due_date: String::new(),
            edit_task_subject_id: None,

            show_new_semester_form: false,
            show_new_subject_form: false,
            show_new_task_form: false,
            show_moodle_import: false,

            moodle_panel_mode: MoodlePanelMode::AutoSync,
            moodle_url_input: moodle_url,
            moodle_scan_courses: true,
            moodle_fetch_descriptions: true,
            moodle_include_old: false,
            moodle_hide_no_due: false,
            moodle_ephemeral_profile: false,
            moodle_syncing: false,
            moodle_import_editor: text_editor::Content::new(),
            moodle_import_preview: Vec::new(),
            moodle_import_feedback: None,

            new_semester_name: String::new(),
            new_semester_starts_on: String::new(),
            new_semester_ends_on: String::new(),
            new_semester_active: true,

            new_subject_name: String::new(),
            new_subject_code: String::new(),
            new_subject_preset: PresetOption::TechnicalWithProject,
            new_subject_passing_grade: format!("{DEFAULT_PASSING_GRADE:.1}"),

            new_assessment_name: String::new(),
            new_assessment_kind: AssessmentKindOption::Exam,
            new_assessment_parent_id: None,
            new_assessment_weight: "20".to_string(),
            new_assessment_max_score: "10.0".to_string(),
            new_assessment_due_date: String::new(),
            new_assessment_notes: String::new(),

            new_task_title: String::new(),
            new_task_description: String::new(),
            new_task_kind: TaskKindOption::Study,
            new_task_effort: EffortOption(2),
            new_task_due_date: String::new(),
            new_task_subject_id: None,
        };

        match storage::load_session_token() {
            Ok(Some(token)) => match ApiClient::new(&server_url, Some(token)) {
                Ok(client) => {
                    app.screen = Screen::RestoringSession;
                    app.api = Some(client.clone());
                    app.begin_requests(
                        1,
                        "Conectando ao servidor... pode levar alguns segundos se estiver acordando",
                    );
                    let task = Task::perform(
                        async move {
                            let user = client.me().await?;
                            let today = client.get_today().await?;
                            Ok((user, today))
                        },
                        Message::SessionRestored,
                    );
                    (app, task)
                }
                Err(err) => {
                    app.error_message = Some(err.to_string());
                    (app, Task::none())
                }
            },
            Ok(None) => (app, Task::none()),
            Err(err) => {
                app.error_message = Some(err);
                (app, Task::none())
            }
        }
    }

    fn title(&self) -> String {
        match self.screen {
            Screen::RestoringSession | Screen::Auth => "Central Duck Studing - Entrar".to_string(),
            Screen::Main => match self.active_tab {
                Tab::Today => "Central Duck Studing - Hoje".to_string(),
                Tab::Subjects => "Central Duck Studing - Disciplinas".to_string(),
                Tab::Tasks => "Central Duck Studing - Tarefas".to_string(),
                Tab::Sessions => "Central Duck Studing - Sessões".to_string(),
            },
        }
    }

    fn theme(&self) -> Theme {
        if self.theme_is_light {
            Theme::Light
        } else {
            Theme::Dark
        }
    }

    fn begin_requests(&mut self, count: usize, message: impl Into<String>) {
        self.pending_requests = self.pending_requests.saturating_add(count);
        self.busy = self.pending_requests > 0;
        self.busy_message = message.into();
    }

    fn finish_request(&mut self) {
        self.pending_requests = self.pending_requests.saturating_sub(1);
        self.busy = self.pending_requests > 0;
        if !self.busy {
            self.busy_message.clear();
        }
    }

    fn clear_session_state(&mut self) {
        self.api = None;
        self.current_user = None;
        self.today_dashboard = None;
        self.semesters.clear();
        self.selected_semester_id = None;
        self.subjects.clear();
        self.opened_subject = None;
        self.subject_assessments_cache.clear();
        self.assessment_score_inputs.clear();
        self.grade_sim_active = false;
        self.grade_sim_inputs.clear();
        self.tasks.clear();
        self.task_search_query.clear();
        self.expanded_task_ids.clear();
        self.sessions.clear();
        self.sessions_loaded = false;
        self.editing_task_id = None;
        self.edit_task_title.clear();
        self.edit_task_description = text_editor::Content::new();
        self.edit_task_due_date.clear();
        self.edit_task_subject_id = None;
        self.show_new_semester_form = false;
        self.show_new_subject_form = false;
        self.show_new_task_form = false;
        self.show_moodle_import = false;
        self.moodle_import_editor = text_editor::Content::new();
        self.moodle_import_preview.clear();
        self.moodle_import_feedback = None;
        self.pending_requests = 0;
        self.busy = false;
        self.busy_message.clear();
        self.password_input.clear();
        self.screen = Screen::Auth;
    }

    fn set_opened_subject(&mut self, detail: SubjectAssessmentsResponse) {
        self.assessment_score_inputs.clear();
        for a in &detail.assessments {
            if let Some(score) = a.score {
                self.assessment_score_inputs
                    .insert(a.id, format_score_input(score));
            }
        }
        self.grade_sim_active = false;
        self.grade_sim_inputs.clear();
        self.new_assessment_parent_id = None;
        self.subject_assessments_cache
            .insert(detail.subject.id, detail.clone());
        self.opened_subject = Some(detail);
    }

    fn handle_api_error(&mut self, err: ApiError) {
        if err.is_unauthorized() {
            let _ = storage::clear_session_token();
            self.clear_session_state();
            self.info_message = None;
            self.error_message = Some(err.to_string());
        } else {
            self.error_message = Some(err.to_string());
        }
    }

    fn refresh_workspace(&mut self) -> Task<Message> {
        let Some(client) = self.api.clone() else {
            return Task::none();
        };

        let mut tasks = Vec::new();

        let c_today = client.clone();
        tasks.push(Task::perform(
            async move { c_today.get_today().await },
            Message::TodayLoaded,
        ));

        let c_sem = client.clone();
        tasks.push(Task::perform(
            async move { c_sem.list_semesters().await },
            Message::SemestersLoaded,
        ));

        let selected_sem = self.selected_semester_id;
        let c_sub = client.clone();
        tasks.push(Task::perform(
            async move { c_sub.list_subjects(selected_sem).await },
            Message::SubjectsLoaded,
        ));

        let status_filter = self.task_filter.to_api_status();
        let c_tasks = client.clone();
        tasks.push(Task::perform(
            async move { c_tasks.list_tasks(None, status_filter).await },
            Message::TasksLoaded,
        ));

        if let Some(opened) = &self.opened_subject {
            let sid = opened.subject.id;
            let c_open = client;
            tasks.push(Task::perform(
                async move { c_open.list_subject_assessments(sid).await },
                Message::SubjectAssessmentsLoaded,
            ));
        }

        self.begin_requests(tasks.len(), "Sincronizando dados com o servidor...");
        Task::batch(tasks)
    }

    fn refresh_opened_subject_and_today(&mut self, subject_id: Option<Uuid>) -> Task<Message> {
        let Some(client) = self.api.clone() else {
            return Task::none();
        };

        let mut tasks = Vec::new();
        let c_today = client.clone();
        tasks.push(Task::perform(
            async move { c_today.get_today().await },
            Message::TodayLoaded,
        ));

        if let Some(sid) = subject_id {
            tasks.push(Task::perform(
                async move { client.list_subject_assessments(sid).await },
                Message::SubjectAssessmentsLoaded,
            ));
        }

        self.begin_requests(tasks.len(), "Atualizando avaliações...");
        Task::batch(tasks)
    }

    pub(crate) fn pending_moodle_counts(&self) -> (usize, usize) {
        count_pending_moodle_tasks(self.today_dashboard.as_ref(), &self.tasks)
    }

    fn collect_known_subjects(&self) -> Vec<Subject> {
        let mut seen_subjects = HashSet::new();
        let mut all_subjects: Vec<Subject> = Vec::new();
        for item in &self.subjects {
            if seen_subjects.insert(item.subject.id) {
                all_subjects.push(item.subject.clone());
            }
        }
        if let Some(today) = &self.today_dashboard {
            for item in &today.subjects {
                if seen_subjects.insert(item.subject.id) {
                    all_subjects.push(item.subject.clone());
                }
            }
        }
        all_subjects
    }

    fn fallback_unfiltered_tasks(&self) -> Vec<StudyTask> {
        if let Some(today) = &self.today_dashboard {
            today
                .prioritized_tasks
                .iter()
                .map(|item| item.task.clone())
                .collect()
        } else {
            self.tasks.clone()
        }
    }

    fn infer_moodle_base_url_from_tasks(&self) -> Option<String> {
        let tasks = self.fallback_unfiltered_tasks();
        for task in tasks {
            if task.external_source.as_deref() != Some("moodle") {
                continue;
            }
            let Some(raw_url) = task.external_url.as_deref() else {
                continue;
            };
            if let Ok(valid) = storage::validate_moodle_base_url(raw_url) {
                return Some(valid);
            }
        }
        None
    }

    fn launch_moodle_sync(&mut self, kind: MoodleSyncKind) -> Task<Message> {
        if self.moodle_syncing || self.busy {
            return Task::none();
        }
        self.error_message = None;
        self.info_message = None;

        if self.moodle_url_input.trim().is_empty() {
            if let Some(inferred) = self.infer_moodle_base_url_from_tasks() {
                self.moodle_url_input = inferred;
            }
        }

        let normalized_url = match storage::validate_moodle_base_url(&self.moodle_url_input) {
            Ok(u) => u,
            Err(msg) => {
                self.error_message = Some(msg);
                return Task::none();
            }
        };
        self.moodle_url_input = normalized_url.clone();

        let all_subjects = self.collect_known_subjects();
        let fallback_tasks = self.fallback_unfiltered_tasks();
        let api_client = self.api.clone();
        let options = MoodleSyncOptions {
            moodle_base_url: normalized_url,
            scan_courses: self.moodle_scan_courses,
            fetch_new_descriptions: self.moodle_fetch_descriptions,
            include_old_activities: self.moodle_include_old,
            ephemeral_profile: self.moodle_ephemeral_profile,
        };
        let reference_local = Local::now().fixed_offset();

        self.moodle_syncing = true;
        let (feedback, busy_msg) = match kind {
            MoodleSyncKind::FullSync => (
                "Sincronizando com o Moodle... Se a sessão tiver expirado, uma janela segura do navegador será aberta para o Login Microsoft.",
                "Sincronizando atividades do Moodle...",
            ),
            MoodleSyncKind::VerifyPending => (
                "Verificando prazos e conclusão das tarefas pendentes no Moodle... Se a sessão tiver expirado, uma janela segura do navegador será aberta para o Login Microsoft.",
                "Verificando pendentes no Moodle...",
            ),
        };
        self.moodle_import_feedback = Some(feedback.to_string());
        self.begin_requests(1, busy_msg);

        Task::perform(
            async move {
                let existing_tasks = match api_client {
                    Some(client) => match client.list_tasks(None, None).await {
                        Ok(all) => all,
                        Err(err) if err.is_unauthorized() => return Err(err.to_string()),
                        Err(_) => fallback_tasks,
                    },
                    None => fallback_tasks,
                };

                match kind {
                    MoodleSyncKind::FullSync => {
                        moodle_sync::sync_moodle(
                            options,
                            reference_local,
                            all_subjects,
                            existing_tasks,
                        )
                        .await
                    }
                    MoodleSyncKind::VerifyPending => {
                        moodle_sync::verify_pending_moodle_tasks(
                            options,
                            reference_local,
                            all_subjects,
                            existing_tasks,
                        )
                        .await
                    }
                }
            },
            move |res| Message::MoodleSyncFinished(kind, res),
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SessionRestored(result) => {
                self.finish_request();
                match result {
                    Ok((user, today)) => {
                        self.current_user = Some(user);
                        self.selected_semester_id =
                            today.active_semester.as_ref().map(|s| s.id);
                        self.subjects = today.subjects.clone();
                        self.today_dashboard = Some(today);
                        self.screen = Screen::Main;
                        self.error_message = None;

                        let Some(client) = self.api.clone() else {
                            return Task::none();
                        };
                        let status_filter = self.task_filter.to_api_status();
                        let c_sem = client.clone();
                        let c_tasks = client;
                        self.begin_requests(2, "Carregando semestres e tarefas...");
                        Task::batch([
                            Task::perform(
                                async move { c_sem.list_semesters().await },
                                Message::SemestersLoaded,
                            ),
                            Task::perform(
                                async move { c_tasks.list_tasks(None, status_filter).await },
                                Message::TasksLoaded,
                            ),
                        ])
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        self.screen = Screen::Auth;
                        Task::none()
                    }
                }
            }

            Message::AuthModeChanged(mode) => {
                self.auth_mode = mode;
                self.error_message = None;
                self.info_message = None;
                Task::none()
            }
            Message::ToggleServerConfig => {
                self.show_server_config = !self.show_server_config;
                Task::none()
            }
            Message::ServerUrlChanged(val) => {
                self.server_url_input = val;
                self.health_status = None;
                Task::none()
            }
            Message::EmailChanged(val) => {
                self.email_input = val;
                Task::none()
            }
            Message::PasswordChanged(val) => {
                self.password_input = val;
                Task::none()
            }
            Message::DisplayNameChanged(val) => {
                self.display_name_input = val;
                Task::none()
            }
            Message::DeviceNameChanged(val) => {
                self.device_name_input = val;
                Task::none()
            }

            Message::CheckServerHealth => {
                self.error_message = None;
                self.info_message = None;
                self.health_status = None;
                let client = match ApiClient::new(&self.server_url_input, None) {
                    Ok(c) => c,
                    Err(err) => {
                        self.error_message = Some(err.to_string());
                        return Task::none();
                    }
                };
                self.begin_requests(
                    1,
                    "Conectando ao servidor... pode levar alguns segundos se estiver acordando",
                );
                Task::perform(
                    async move { client.health().await },
                    Message::ServerHealthChecked,
                )
            }
            Message::ServerHealthChecked(result) => {
                self.finish_request();
                match result {
                    Ok(()) => {
                        let _ = storage::save_api_base_url(&self.server_url_input);
                        self.health_status = Some("Servidor online e respondendo!".to_string());
                    }
                    Err(err) => {
                        self.error_message = Some(err.to_string());
                    }
                }
                Task::none()
            }

            Message::SubmitAuth => {
                if self.busy {
                    return Task::none();
                }
                self.error_message = None;
                self.info_message = None;

                let email = self.email_input.trim().to_string();
                if email.is_empty() || !email.contains('@') {
                    self.error_message = Some("Informe um endereço de e-mail válido.".to_string());
                    return Task::none();
                }
                if self.auth_mode == AuthMode::Register {
                    if self.password_input.chars().count() < 10 {
                        self.error_message =
                            Some("A senha deve ter pelo menos 10 caracteres.".to_string());
                        return Task::none();
                    }
                } else if self.password_input.is_empty() {
                    self.error_message = Some("Informe sua senha.".to_string());
                    return Task::none();
                }

                let client = match ApiClient::new(&self.server_url_input, None) {
                    Ok(c) => c,
                    Err(err) => {
                        self.error_message = Some(err.to_string());
                        return Task::none();
                    }
                };

                let device_name = {
                    let trimmed = self.device_name_input.trim();
                    if trimmed.is_empty() {
                        storage::default_device_name()
                    } else {
                        trimmed.to_string()
                    }
                };

                let password = self.password_input.clone();
                let mode = self.auth_mode;
                let display_name = {
                    let trimmed = self.display_name_input.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                };

                self.api = Some(client.clone());
                self.begin_requests(
                    1,
                    "Conectando ao servidor... pode levar alguns segundos se estiver acordando",
                );

                Task::perform(
                    async move {
                        match mode {
                            AuthMode::Login => {
                                let req = LoginRequest {
                                    email,
                                    password,
                                    device_name,
                                };
                                client.login(&req).await
                            }
                            AuthMode::Register => {
                                let req = RegisterRequest {
                                    email,
                                    password,
                                    display_name,
                                    device_name,
                                };
                                client.register(&req).await
                            }
                        }
                    },
                    Message::AuthCompleted,
                )
            }

            Message::AuthCompleted(result) => {
                self.finish_request();
                match result {
                    Ok(auth) => {
                        let _ = storage::save_api_base_url(&self.server_url_input);
                        if let Err(keyring_err) = storage::save_session_token(&auth.token) {
                            self.error_message = Some(format!(
                                "Login realizado, mas não foi possível salvar o token no cofre do SO: {keyring_err}"
                            ));
                        } else {
                            self.error_message = None;
                        }

                        let base_client = match &self.api {
                            Some(c) => c.with_token(Some(auth.token)),
                            None => match ApiClient::new(&self.server_url_input, Some(auth.token)) {
                                Ok(c) => c,
                                Err(err) => {
                                    self.error_message = Some(err.to_string());
                                    return Task::none();
                                }
                            },
                        };

                        self.password_input.clear();
                        self.api = Some(base_client);
                        self.current_user = Some(auth.user);
                        self.screen = Screen::Main;
                        self.active_tab = Tab::Today;
                        self.info_message = Some("Sessão iniciada com sucesso.".to_string());

                        self.refresh_workspace()
                    }
                    Err(err) => {
                        self.error_message = Some(err.to_string());
                        Task::none()
                    }
                }
            }

            Message::LogoutPressed => {
                let maybe_client = self.api.clone();
                self.begin_requests(1, "Encerrando sessão...");
                Task::perform(
                    async move {
                        if let Some(client) = maybe_client {
                            let _ = client.logout().await;
                        }
                        let _ = storage::clear_session_token();
                    },
                    |_| Message::LogoutCompleted,
                )
            }

            Message::LogoutCompleted => {
                self.clear_session_state();
                self.error_message = None;
                self.info_message = Some("Sessão encerrada com segurança.".to_string());
                Task::none()
            }

            Message::SelectTab(tab) => {
                self.active_tab = tab;
                self.error_message = None;
                self.info_message = None;
                if tab != Tab::Subjects {
                    self.opened_subject = None;
                    self.grade_sim_active = false;
                    self.grade_sim_inputs.clear();
                }
                if tab != Tab::Tasks {
                    self.editing_task_id = None;
                }
                if tab == Tab::Sessions && !self.sessions_loaded {
                    if let Some(client) = self.api.clone() {
                        self.begin_requests(1, "Carregando sessões...");
                        return Task::perform(
                            async move { client.list_sessions().await },
                            Message::SessionsLoaded,
                        );
                    }
                }
                Task::none()
            }

            Message::ToggleTheme => {
                self.theme_is_light = !self.theme_is_light;
                storage::save_theme_is_light(self.theme_is_light);
                Task::none()
            }

            Message::RefreshAll => {
                self.error_message = None;
                self.info_message = None;
                self.subject_assessments_cache.clear();
                self.refresh_workspace()
            }

            Message::DismissBanner => {
                self.error_message = None;
                self.info_message = None;
                Task::none()
            }

            Message::TodayLoaded(result) => {
                self.finish_request();
                match result {
                    Ok(today) => {
                        let active_sem_id = today.active_semester.as_ref().map(|s| s.id);
                        if self.selected_semester_id.is_none() {
                            self.selected_semester_id = active_sem_id;
                        }
                        if active_sem_id.is_some() && self.selected_semester_id == active_sem_id {
                            self.subjects = today.subjects.clone();
                        }
                        self.today_dashboard = Some(today);
                    }
                    Err(err) => self.handle_api_error(err),
                }
                Task::none()
            }

            Message::SemestersLoaded(result) => {
                self.finish_request();
                match result {
                    Ok(semesters) => {
                        let prev_selected = self.selected_semester_id;
                        let valid_selection = prev_selected
                            .filter(|id| semesters.iter().any(|s| s.id == *id))
                            .or_else(|| {
                                semesters
                                    .iter()
                                    .find(|s| s.is_active)
                                    .or_else(|| semesters.first())
                                    .map(|s| s.id)
                            });
                        self.semesters = semesters;
                        self.selected_semester_id = valid_selection;

                        if valid_selection != prev_selected {
                            if let Some(client) = self.api.clone() {
                                self.begin_requests(1, "Carregando disciplinas...");
                                return Task::perform(
                                    async move { client.list_subjects(valid_selection).await },
                                    Message::SubjectsLoaded,
                                );
                            }
                        }
                    }
                    Err(err) => self.handle_api_error(err),
                }
                Task::none()
            }

            Message::SubjectsLoaded(result) => {
                self.finish_request();
                match result {
                    Ok(subjects) => {
                        self.subjects = subjects;
                    }
                    Err(err) => self.handle_api_error(err),
                }
                Task::none()
            }

            Message::SubjectAssessmentsLoaded(result) => {
                self.finish_request();
                match result {
                    Ok(detail) => {
                        self.set_opened_subject(detail);
                    }
                    Err(err) => self.handle_api_error(err),
                }
                Task::none()
            }

            Message::TasksLoaded(result) => {
                self.finish_request();
                match result {
                    Ok(tasks) => {
                        self.tasks = tasks;
                    }
                    Err(err) => self.handle_api_error(err),
                }
                Task::none()
            }

            // Semesters
            Message::ToggleNewSemesterForm => {
                self.show_new_semester_form = !self.show_new_semester_form;
                Task::none()
            }
            Message::SelectSemester(semester_id) => {
                self.selected_semester_id = Some(semester_id);
                self.opened_subject = None;
                self.error_message = None;
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                self.begin_requests(1, "Carregando disciplinas do semestre...");
                Task::perform(
                    async move { client.list_subjects(Some(semester_id)).await },
                    Message::SubjectsLoaded,
                )
            }
            Message::NewSemesterNameChanged(v) => {
                self.new_semester_name = v;
                Task::none()
            }
            Message::NewSemesterStartsOnChanged(v) => {
                self.new_semester_starts_on = v;
                Task::none()
            }
            Message::NewSemesterEndsOnChanged(v) => {
                self.new_semester_ends_on = v;
                Task::none()
            }
            Message::NewSemesterActiveChanged(v) => {
                self.new_semester_active = v;
                Task::none()
            }
            Message::CreateSemester => {
                if self.busy {
                    return Task::none();
                }
                self.error_message = None;
                self.info_message = None;
                let name = self.new_semester_name.trim().to_string();
                if name.is_empty() {
                    self.error_message = Some("Informe o nome do semestre.".to_string());
                    return Task::none();
                }
                let starts_on = match parse_optional_date(&self.new_semester_starts_on) {
                    Ok(d) => d,
                    Err(msg) => {
                        self.error_message = Some(format!("Data de início: {msg}"));
                        return Task::none();
                    }
                };
                let ends_on = match parse_optional_date(&self.new_semester_ends_on) {
                    Ok(d) => d,
                    Err(msg) => {
                        self.error_message = Some(format!("Data de término: {msg}"));
                        return Task::none();
                    }
                };
                if let (Some(start), Some(end)) = (starts_on, ends_on) {
                    if end < start {
                        self.error_message = Some(
                            "A data de término deve ser igual ou posterior à data de início."
                                .to_string(),
                        );
                        return Task::none();
                    }
                }
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                let payload = CreateSemesterRequest {
                    name,
                    starts_on,
                    ends_on,
                    is_active: self.new_semester_active,
                };
                self.begin_requests(1, "Criando semestre...");
                Task::perform(
                    async move { client.create_semester(&payload).await },
                    Message::SemesterCreated,
                )
            }
            Message::SemesterCreated(result) => {
                self.finish_request();
                match result {
                    Ok(semester) => {
                        self.new_semester_name.clear();
                        self.new_semester_starts_on.clear();
                        self.new_semester_ends_on.clear();
                        self.show_new_semester_form = false;
                        self.selected_semester_id = Some(semester.id);
                        self.info_message =
                            Some(format!("Semestre \"{}\" criado.", semester.name));
                        self.refresh_workspace()
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }

            // Subjects
            Message::ToggleNewSubjectForm => {
                self.show_new_subject_form = !self.show_new_subject_form;
                Task::none()
            }
            Message::NewSubjectNameChanged(v) => {
                self.new_subject_name = v;
                Task::none()
            }
            Message::NewSubjectCodeChanged(v) => {
                self.new_subject_code = v;
                Task::none()
            }
            Message::NewSubjectPresetChanged(v) => {
                self.new_subject_preset = v;
                Task::none()
            }
            Message::NewSubjectPassingGradeChanged(v) => {
                self.new_subject_passing_grade = v;
                Task::none()
            }
            Message::CreateSubject => {
                self.error_message = None;
                self.info_message = None;

                let Some(semester_id) = self.selected_semester_id else {
                    self.error_message =
                        Some("Crie ou selecione um semestre antes de adicionar disciplinas.".to_string());
                    return Task::none();
                };
                let name = self.new_subject_name.trim().to_string();
                if name.is_empty() {
                    self.error_message = Some("Informe o nome da disciplina.".to_string());
                    return Task::none();
                }
                let passing_grade = match parse_f64_pt(&self.new_subject_passing_grade) {
                    Ok(v) if (0.0..=10.0).contains(&v) => v,
                    _ => {
                        self.error_message =
                            Some("A média de aprovação deve estar entre 0,0 e 10,0.".to_string());
                        return Task::none();
                    }
                };
                let code = {
                    let trimmed = self.new_subject_code.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                };

                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                let payload = CreateSubjectRequest {
                    semester_id,
                    name,
                    code,
                    passing_grade,
                    color_hex: None,
                    preset: Some(self.new_subject_preset.to_preset()),
                };
                self.begin_requests(1, "Criando disciplina...");
                Task::perform(
                    async move { client.create_subject(&payload).await },
                    Message::SubjectCreated,
                )
            }
            Message::SubjectCreated(result) => {
                self.finish_request();
                match result {
                    Ok(item) => {
                        self.new_subject_name.clear();
                        self.new_subject_code.clear();
                        self.show_new_subject_form = false;
                        self.info_message =
                            Some(format!("Disciplina \"{}\" criada.", item.subject.name));
                        self.refresh_workspace()
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }
            Message::DeleteSubject(id) => {
                self.error_message = None;
                self.info_message = None;
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                self.begin_requests(1, "Excluindo disciplina...");
                Task::perform(
                    async move { (id, client.delete_subject(id).await) },
                    |(id, res)| Message::SubjectDeleted(id, res),
                )
            }
            Message::SubjectDeleted(id, result) => {
                self.finish_request();
                match result {
                    Ok(()) => {
                        self.subject_assessments_cache.remove(&id);
                        if self
                            .opened_subject
                            .as_ref()
                            .is_some_and(|d| d.subject.id == id)
                        {
                            self.opened_subject = None;
                        }
                        self.info_message = Some("Disciplina excluída.".to_string());
                        self.refresh_workspace()
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }
            Message::OpenSubject(subject_id) => {
                self.active_tab = Tab::Subjects;
                self.error_message = None;
                self.info_message = None;
                if let Some(cached) = self.subject_assessments_cache.get(&subject_id).cloned() {
                    self.set_opened_subject(cached);
                    return Task::none();
                }
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                self.begin_requests(1, "Carregando avaliações da disciplina...");
                Task::perform(
                    async move { client.list_subject_assessments(subject_id).await },
                    Message::SubjectAssessmentsLoaded,
                )
            }
            Message::CloseSubjectDetail => {
                self.opened_subject = None;
                self.grade_sim_active = false;
                self.grade_sim_inputs.clear();
                self.error_message = None;
                Task::none()
            }

            // Assessments
            Message::AssessmentScoreInputChanged(id, val) => {
                self.assessment_score_inputs.insert(id, val);
                Task::none()
            }
            Message::SaveAssessmentScore(id) => {
                if self.busy {
                    return Task::none();
                }
                self.error_message = None;
                self.info_message = None;
                let raw = self
                    .assessment_score_inputs
                    .get(&id)
                    .map(String::as_str)
                    .unwrap_or("")
                    .trim();

                let score_opt = if raw.is_empty() {
                    None
                } else {
                    match parse_f64_pt(raw) {
                        Ok(v) if v >= 0.0 => Some(v),
                        Ok(_) => {
                            self.error_message =
                                Some("A nota não pode ser negativa.".to_string());
                            return Task::none();
                        }
                        Err(msg) => {
                            self.error_message = Some(msg);
                            return Task::none();
                        }
                    }
                };

                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                self.begin_requests(1, "Salvando nota...");
                Task::perform(
                    async move {
                        let res = client.update_assessment_score(id, score_opt).await;
                        (id, score_opt, res)
                    },
                    |(id, score_opt, res)| Message::AssessmentScoreUpdated(id, score_opt, res),
                )
            }
            Message::ClearAssessmentScore(id) => {
                self.error_message = None;
                self.info_message = None;
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                self.begin_requests(1, "Limpando nota...");
                Task::perform(
                    async move {
                        let res = client.update_assessment_score(id, None).await;
                        (id, None, res)
                    },
                    |(id, score_opt, res)| Message::AssessmentScoreUpdated(id, score_opt, res),
                )
            }
            Message::AssessmentScoreUpdated(id, new_score, result) => {
                self.finish_request();
                match result {
                    Ok(summary) => {
                        let mut updated_subject_id = None;
                        if let Some(detail) = &mut self.opened_subject {
                            detail.grade_summary = summary.clone();
                            if let Some(a) = detail.assessments.iter_mut().find(|a| a.id == id) {
                                a.score = new_score;
                            }
                            updated_subject_id = Some(detail.subject.id);
                            self.subject_assessments_cache
                                .insert(detail.subject.id, detail.clone());
                        }
                        if let Some(subject_id) = updated_subject_id {
                            apply_grade_summary_locally(
                                &mut self.subjects,
                                &mut self.today_dashboard,
                                subject_id,
                                &summary,
                            );
                        }
                        match new_score {
                            Some(val) => {
                                self.assessment_score_inputs
                                    .insert(id, format_score_input(val));
                                self.info_message = Some("Nota atualizada.".to_string());
                            }
                            None => {
                                self.assessment_score_inputs.remove(&id);
                                self.info_message = Some("Nota removida.".to_string());
                            }
                        }
                        Task::none()
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }
            Message::NewAssessmentNameChanged(v) => {
                self.new_assessment_name = v;
                Task::none()
            }
            Message::NewAssessmentKindChanged(v) => {
                self.new_assessment_kind = v;
                Task::none()
            }
            Message::NewAssessmentParentChanged(opt) => {
                self.new_assessment_parent_id = opt.id;
                Task::none()
            }
            Message::NewAssessmentWeightChanged(v) => {
                self.new_assessment_weight = v;
                Task::none()
            }
            Message::NewAssessmentMaxScoreChanged(v) => {
                self.new_assessment_max_score = v;
                Task::none()
            }
            Message::NewAssessmentDueDateChanged(v) => {
                self.new_assessment_due_date = v;
                Task::none()
            }
            Message::NewAssessmentNotesChanged(v) => {
                self.new_assessment_notes = v;
                Task::none()
            }
            Message::CreateAssessment => {
                self.error_message = None;
                self.info_message = None;
                let Some(detail) = &self.opened_subject else {
                    return Task::none();
                };
                let subject_id = detail.subject.id;
                let next_sort = detail
                    .assessments
                    .iter()
                    .map(|a| a.sort_order)
                    .max()
                    .unwrap_or(0)
                    + 1;

                let name = self.new_assessment_name.trim().to_string();
                if name.is_empty() {
                    self.error_message = Some("Informe o nome da avaliação.".to_string());
                    return Task::none();
                }
                let weight = match parse_f64_pt(&self.new_assessment_weight) {
                    Ok(v) if v >= 0.0 => v,
                    _ => {
                        self.error_message =
                            Some("Informe um peso numérico maior ou igual a zero.".to_string());
                        return Task::none();
                    }
                };
                let max_score = match parse_f64_pt(&self.new_assessment_max_score) {
                    Ok(v) if v > 0.0 => v,
                    _ => {
                        self.error_message =
                            Some("A nota máxima deve ser maior que zero.".to_string());
                        return Task::none();
                    }
                };
                let due_date = match parse_optional_date(&self.new_assessment_due_date) {
                    Ok(d) => d,
                    Err(msg) => {
                        self.error_message = Some(msg);
                        return Task::none();
                    }
                };
                let notes = {
                    let trimmed = self.new_assessment_notes.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                };

                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                let payload = CreateAssessmentRequest {
                    subject_id,
                    parent_id: self.new_assessment_parent_id,
                    name,
                    kind: self.new_assessment_kind.to_kind(),
                    weight,
                    max_score,
                    score: None,
                    due_date,
                    notes,
                    sort_order: next_sort,
                };
                self.begin_requests(1, "Adicionando avaliação...");
                Task::perform(
                    async move { client.create_assessment(&payload).await },
                    Message::AssessmentCreated,
                )
            }
            Message::AssessmentCreated(result) => {
                self.finish_request();
                match result {
                    Ok(created) => {
                        self.subject_assessments_cache.remove(&created.subject_id);
                        self.new_assessment_name.clear();
                        self.new_assessment_due_date.clear();
                        self.new_assessment_notes.clear();
                        self.info_message =
                            Some(format!("Avaliação \"{}\" adicionada.", created.name));
                        self.refresh_opened_subject_and_today(Some(created.subject_id))
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }
            Message::DeleteAssessment(id) => {
                self.error_message = None;
                self.info_message = None;
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                self.begin_requests(1, "Excluindo avaliação...");
                Task::perform(
                    async move { client.delete_assessment(id).await },
                    Message::AssessmentDeleted,
                )
            }
            Message::AssessmentDeleted(result) => {
                self.finish_request();
                match result {
                    Ok(()) => {
                        let opened_id = self.opened_subject.as_ref().map(|d| d.subject.id);
                        if let Some(sid) = opened_id {
                            self.subject_assessments_cache.remove(&sid);
                        }
                        self.info_message = Some("Avaliação excluída.".to_string());
                        self.refresh_opened_subject_and_today(opened_id)
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }

            // Tasks
            Message::ToggleNewTaskForm => {
                self.show_new_task_form = !self.show_new_task_form;
                if self.show_new_task_form {
                    self.show_moodle_import = false;
                }
                Task::none()
            }
            Message::ToggleTaskDetails(id) => {
                if !self.expanded_task_ids.remove(&id) {
                    self.expanded_task_ids.insert(id);
                }
                Task::none()
            }
            Message::TaskSearchChanged(q) => {
                self.task_search_query = q;
                Task::none()
            }
            Message::TaskFilterChanged(filter) => {
                self.task_filter = filter;
                self.error_message = None;
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                let status = filter.to_api_status();
                self.begin_requests(1, "Filtrando tarefas...");
                Task::perform(
                    async move { client.list_tasks(None, status).await },
                    Message::TasksLoaded,
                )
            }
            Message::NewTaskTitleChanged(v) => {
                self.new_task_title = v;
                Task::none()
            }
            Message::NewTaskDescriptionChanged(v) => {
                self.new_task_description = v;
                Task::none()
            }
            Message::NewTaskKindChanged(v) => {
                self.new_task_kind = v;
                Task::none()
            }
            Message::NewTaskEffortChanged(v) => {
                self.new_task_effort = v;
                Task::none()
            }
            Message::NewTaskDueDateChanged(v) => {
                self.new_task_due_date = v;
                Task::none()
            }
            Message::NewTaskSubjectChanged(opt) => {
                self.new_task_subject_id = opt.id;
                Task::none()
            }
            Message::CreateTask => {
                if self.busy {
                    return Task::none();
                }
                self.error_message = None;
                self.info_message = None;
                let title = self.new_task_title.trim().to_string();
                if title.is_empty() {
                    self.error_message = Some("Informe o título da tarefa.".to_string());
                    return Task::none();
                }
                let due_at = match parse_optional_due_at(&self.new_task_due_date) {
                    Ok(dt) => dt,
                    Err(msg) => {
                        self.error_message = Some(msg);
                        return Task::none();
                    }
                };
                let description = {
                    let trimmed = self.new_task_description.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                };

                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                let payload = CreateTaskRequest {
                    subject_id: self.new_task_subject_id,
                    assessment_id: None,
                    title,
                    description,
                    kind: self.new_task_kind.to_kind(),
                    status: TaskStatus::Todo,
                    due_at,
                    effort: self.new_task_effort.0,
                    manual_boost: 0,
                    external_source: None,
                    external_id: None,
                    external_url: None,
                };
                self.begin_requests(1, "Criando tarefa...");
                Task::perform(
                    async move { client.create_task(&payload).await },
                    Message::TaskCreated,
                )
            }
            Message::TaskCreated(result) => {
                self.finish_request();
                match result {
                    Ok(created) => {
                        self.new_task_title.clear();
                        self.new_task_description.clear();
                        self.new_task_due_date.clear();
                        self.show_new_task_form = false;
                        self.info_message = Some(format!("Tarefa \"{}\" criada.", created.title));
                        self.refresh_workspace()
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }
            Message::SetTaskStatus(id, new_status) => {
                self.error_message = None;
                self.info_message = None;
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                let payload = UpdateTaskRequest {
                    subject_id: None,
                    assessment_id: None,
                    title: None,
                    description: None,
                    kind: None,
                    status: Some(new_status),
                    due_at: None,
                    effort: None,
                    manual_boost: None,
                };
                self.begin_requests(1, "Atualizando status da tarefa...");
                Task::perform(
                    async move { client.update_task(id, &payload).await },
                    Message::TaskUpdated,
                )
            }
            Message::TaskUpdated(result) => {
                self.finish_request();
                match result {
                    Ok(updated) => {
                        let was_editing = self.editing_task_id == Some(updated.id);
                        if was_editing {
                            self.editing_task_id = None;
                        }
                        apply_task_update_locally(
                            &mut self.tasks,
                            &mut self.today_dashboard,
                            self.task_filter,
                            &updated,
                        );
                        self.info_message = Some(if was_editing {
                            "Tarefa atualizada.".to_string()
                        } else {
                            "Status da tarefa atualizado.".to_string()
                        });
                        if let Some(client) = self.api.clone() {
                            self.begin_requests(1, "Atualizando painel...");
                            Task::perform(
                                async move { client.get_today().await },
                                Message::TodayLoaded,
                            )
                        } else {
                            Task::none()
                        }
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }
            Message::DeleteTask(id) => {
                self.error_message = None;
                self.info_message = None;
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                self.begin_requests(1, "Excluindo tarefa...");
                Task::perform(
                    async move { (id, client.delete_task(id).await) },
                    |(id, res)| Message::TaskDeleted(id, res),
                )
            }
            Message::TaskDeleted(id, result) => {
                self.finish_request();
                match result {
                    Ok(()) => {
                        remove_task_locally(&mut self.tasks, &mut self.today_dashboard, id);
                        self.expanded_task_ids.remove(&id);
                        self.info_message = Some("Tarefa excluída.".to_string());
                        Task::none()
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }

            // Moodle sync & paste importer
            Message::OpenMoodleSyncPanel => {
                self.active_tab = Tab::Tasks;
                self.show_moodle_import = true;
                self.moodle_panel_mode = MoodlePanelMode::AutoSync;
                self.show_new_task_form = false;
                self.error_message = None;
                if self.tasks.is_empty() {
                    if let Some(client) = self.api.clone() {
                        self.begin_requests(1, "Carregando tarefas...");
                        return Task::perform(
                            async move { client.list_tasks(None, None).await },
                            Message::TasksLoaded,
                        );
                    }
                }
                Task::none()
            }
            Message::ToggleMoodleImport => {
                self.show_moodle_import = !self.show_moodle_import;
                if self.show_moodle_import {
                    self.show_new_task_form = false;
                }
                self.error_message = None;
                Task::none()
            }
            Message::SetMoodlePanelMode(mode) => {
                self.moodle_panel_mode = mode;
                self.error_message = None;
                Task::none()
            }
            Message::MoodleUrlChanged(val) => {
                self.moodle_url_input = val;
                Task::none()
            }
            Message::ToggleMoodleScanCourses(v) => {
                self.moodle_scan_courses = v;
                Task::none()
            }
            Message::ToggleMoodleFetchDescriptions(v) => {
                self.moodle_fetch_descriptions = v;
                Task::none()
            }
            Message::ToggleMoodleIncludeOld(v) => {
                self.moodle_include_old = v;
                Task::none()
            }
            Message::ToggleMoodleHideNoDue(v) => {
                self.moodle_hide_no_due = v;
                if v {
                    for d in &mut self.moodle_import_preview {
                        if draft_has_no_due(d) {
                            d.selected = false;
                        }
                    }
                }
                Task::none()
            }
            Message::ToggleMoodleEphemeralProfile(v) => {
                self.moodle_ephemeral_profile = v;
                Task::none()
            }
            Message::StartMoodleSync => self.launch_moodle_sync(MoodleSyncKind::FullSync),
            Message::VerifyPendingMoodleTasks => {
                self.launch_moodle_sync(MoodleSyncKind::VerifyPending)
            }
            Message::OpenAndVerifyPendingMoodleTasks => {
                self.active_tab = Tab::Tasks;
                self.show_moodle_import = true;
                self.moodle_panel_mode = MoodlePanelMode::AutoSync;
                self.show_new_task_form = false;
                self.launch_moodle_sync(MoodleSyncKind::VerifyPending)
            }
            Message::MoodleSyncFinished(kind, result) => {
                self.moodle_syncing = false;
                self.finish_request();
                match result {
                    Ok(report) => {
                        self.moodle_url_input = report.normalized_base_url;
                        let mode_label = if report.used_silent_session {
                            "sessão silenciosa"
                        } else {
                            "login Microsoft concluído"
                        };

                        let hidden_note = if report.hidden_old_count > 0 {
                            format!(", {} antigas (>14d) ocultadas", report.hidden_old_count)
                        } else {
                            String::new()
                        };

                        if report.items.is_empty() {
                            self.moodle_import_preview.clear();
                            self.moodle_import_feedback = Some(match kind {
                                MoodleSyncKind::VerifyPending => format!(
                                    "Verificação concluída ({mode_label}): nenhuma tarefa pendente do Moodle encontrada para verificar."
                                ),
                                MoodleSyncKind::FullSync => format!(
                                    "Sincronização concluída ({mode_label}, {} cursos verificados{hidden_note}): nenhuma atividade recente/pendente encontrada.",
                                    report.courses_scanned
                                ),
                            });
                            return Task::none();
                        }

                        let mut drafts = build_import_drafts_from_report(report.items);
                        if self.moodle_hide_no_due {
                            for d in &mut drafts {
                                if draft_has_no_due(d) {
                                    d.selected = false;
                                }
                            }
                        }
                        let updated_count = drafts
                            .iter()
                            .filter(|d| d.update_summary.is_some())
                            .count();
                        self.moodle_import_preview = drafts;

                        self.moodle_import_feedback = Some(match kind {
                            MoodleSyncKind::VerifyPending => {
                                if updated_count == 0 {
                                    format!(
                                        "Verificação concluída ({mode_label}, {} pendentes verificadas, {} páginas lidas): nenhuma alteração de prazo ou conclusão encontrada.",
                                        report.existing_pending_checked,
                                        report.details_fetched
                                    )
                                } else {
                                    format!(
                                        "Verificação concluída ({mode_label}, {} pendentes verificadas, {} páginas lidas): {} atualizações encontradas. Revise e confirme abaixo.",
                                        report.existing_pending_checked,
                                        report.details_fetched,
                                        updated_count
                                    )
                                }
                            }
                            MoodleSyncKind::FullSync => format!(
                                "Sincronização concluída ({mode_label}): {} no Painel, {} no calendário, {} nos {} cursos, {} páginas verificadas{hidden_note}.",
                                report.timeline_found,
                                report.calendar_events_found,
                                report.course_activities_found,
                                report.courses_scanned,
                                report.details_fetched
                            ),
                        });
                        Task::none()
                    }
                    Err(err) => {
                        self.error_message = Some(err);
                        self.moodle_import_feedback = None;
                        Task::none()
                    }
                }
            }
            Message::DisconnectMoodle => {
                self.error_message = None;
                let cookie_res = storage::clear_moodle_cookies();
                let profile_res = storage::clear_moodle_browser_profile();
                match (cookie_res, profile_res) {
                    (Ok(()), Ok(())) => {
                        self.moodle_import_preview.clear();
                        self.moodle_import_feedback = Some(
                            "Sessão do Moodle e perfil local do navegador removidos com segurança."
                                .to_string(),
                        );
                        self.info_message = Some("Moodle desconectado deste dispositivo.".to_string());
                    }
                    (Err(e), _) | (_, Err(e)) => {
                        self.error_message = Some(e);
                    }
                }
                Task::none()
            }
            Message::CompleteOldMoodleTasks => {
                if self.busy {
                    return Task::none();
                }
                self.error_message = None;
                self.info_message = None;

                let cutoff = Utc::now() - Duration::days(STALE_ACTIVITY_DAYS);
                let items: Vec<CreateTaskRequest> = self
                    .tasks
                    .iter()
                    .filter(|t| {
                        t.external_source.as_deref() == Some("moodle")
                            && t.status != TaskStatus::Done
                            && t.due_at.is_some_and(|dt| dt < cutoff)
                    })
                    .map(|t| CreateTaskRequest {
                        subject_id: t.subject_id,
                        assessment_id: t.assessment_id,
                        title: t.title.clone(),
                        description: t.description.clone(),
                        kind: t.kind,
                        status: TaskStatus::Done,
                        due_at: t.due_at,
                        effort: t.effort,
                        manual_boost: t.manual_boost,
                        external_source: t.external_source.clone(),
                        external_id: t.external_id.clone(),
                        external_url: t.external_url.clone(),
                    })
                    .collect();

                if items.is_empty() {
                    self.info_message =
                        Some("Nenhuma tarefa antiga do Moodle pendente para concluir.".to_string());
                    return Task::none();
                }

                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                let count = items.len();
                self.begin_requests(
                    1,
                    format!("Concluindo {count} tarefas antigas do Moodle em lotes..."),
                );
                Task::perform(
                    async move { client.bulk_import_tasks_chunked(items, true).await },
                    Message::MoodleImportCompleted,
                )
            }
            Message::SelectAllNewMoodleItems => {
                select_recommended_moodle_drafts(
                    &mut self.moodle_import_preview,
                    self.moodle_hide_no_due,
                );
                Task::none()
            }
            Message::DeselectAllMoodleItems => {
                for d in &mut self.moodle_import_preview {
                    d.selected = false;
                }
                Task::none()
            }
            Message::OpenExternalUrl(url) => {
                if let Err(err) = storage::open_external_https_url(&url) {
                    self.error_message = Some(err);
                }
                Task::none()
            }
            Message::MoodleImportEditorAction(action) => {
                self.moodle_import_editor.perform(action);
                Task::none()
            }
            Message::ParseMoodleImport => {
                self.error_message = None;
                self.info_message = None;
                let raw = self.moodle_import_editor.text();
                if raw.trim().is_empty() {
                    self.moodle_import_preview.clear();
                    self.moodle_import_feedback = Some(
                        "Cole primeiro o texto copiado da Linha do tempo, Próximos eventos ou da página da atividade no Moodle."
                            .to_string(),
                    );
                    return Task::none();
                }

                if is_only_url_paste(&raw) {
                    self.moodle_import_preview.clear();
                    self.moodle_import_feedback = Some(
                        "Você colou um link. Como o Moodle da SPTech bloqueia acesso externo por URL, abra a atividade no navegador, selecione o conteúdo (Ctrl+A), copie (Ctrl+C) e cole o texto aqui."
                            .to_string(),
                    );
                    return Task::none();
                }

                let all_subjects = self.collect_known_subjects();
                let known_tasks = self.fallback_unfiltered_tasks();

                let parsed = parse_moodle_text(
                    &raw,
                    Local::now().fixed_offset(),
                    &all_subjects,
                    &known_tasks,
                );

                if parsed.is_empty() {
                    self.moodle_import_preview.clear();
                    self.moodle_import_feedback = Some(
                        "Nenhuma tarefa com data/horário reconhecível foi encontrada. Tente copiar o bloco completo com datas e títulos."
                            .to_string(),
                    );
                    return Task::none();
                }

                self.moodle_import_preview = parsed
                    .into_iter()
                    .map(|p| {
                        let is_new = matches!(p.duplicate_status, ImportDuplicateStatus::New);
                        let subject_id = p.matched_subject_id;
                        let title_input = p.title.clone();
                        let due_input = p.due_at.map(format_datetime_br).unwrap_or_default();
                        MoodleImportDraft {
                            selected: is_new,
                            parsed: p,
                            title_input,
                            original_due_input: due_input.clone(),
                            due_input,
                            subject_id,
                            status: TaskStatus::Todo,
                            external_source: None,
                            external_id: None,
                            external_url: None,
                            update_summary: None,
                            completion_status: MoodleCompletionStatus::Unknown,
                            completion_reason: None,
                            is_stale_past: false,
                            is_from_auto_sync: false,
                        }
                    })
                    .collect();
                self.moodle_import_feedback = None;
                Task::none()
            }
            Message::ClearMoodleImport => {
                self.moodle_import_editor = text_editor::Content::new();
                self.moodle_import_preview.clear();
                self.moodle_import_feedback = None;
                Task::none()
            }
            Message::ToggleMoodleImportItem(idx, checked) => {
                if let Some(draft) = self.moodle_import_preview.get_mut(idx) {
                    draft.selected = checked;
                }
                Task::none()
            }
            Message::SetMoodleImportItemTitle(idx, title) => {
                if let Some(draft) = self.moodle_import_preview.get_mut(idx) {
                    draft.title_input = title;
                }
                Task::none()
            }
            Message::SetMoodleImportItemDue(idx, due) => {
                if let Some(draft) = self.moodle_import_preview.get_mut(idx) {
                    draft.due_input = due;
                }
                Task::none()
            }
            Message::SetMoodleImportItemSubject(idx, option) => {
                if let Some(draft) = self.moodle_import_preview.get_mut(idx) {
                    draft.subject_id = option.id;
                }
                Task::none()
            }
            Message::ConfirmMoodleImport => {
                if self.busy {
                    return Task::none();
                }
                self.error_message = None;
                self.info_message = None;

                let mut items: Vec<CreateTaskRequest> = Vec::new();
                for d in self.moodle_import_preview.iter().filter(|d| d.selected) {
                    let title = d.title_input.trim().to_string();
                    if title.is_empty() {
                        self.error_message = Some(
                            "Preencha o título de todas as tarefas selecionadas antes de importar."
                                .to_string(),
                        );
                        return Task::none();
                    }
                    let due_at = match resolve_draft_due_at(d) {
                        Ok(dt) => dt,
                        Err(msg) => {
                            self.error_message = Some(format!("Tarefa \"{title}\": {msg}"));
                            return Task::none();
                        }
                    };
                    items.push(CreateTaskRequest {
                        subject_id: d.subject_id,
                        assessment_id: None,
                        title,
                        description: d.parsed.description.clone(),
                        kind: d.parsed.kind,
                        status: d.status,
                        due_at,
                        effort: d.parsed.effort,
                        manual_boost: 0,
                        external_source: d.external_source.clone(),
                        external_id: d.external_id.clone(),
                        external_url: d.external_url.clone(),
                    });
                }

                if items.is_empty() {
                    self.error_message =
                        Some("Marque pelo menos uma tarefa na prévia para importar.".to_string());
                    return Task::none();
                }

                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                let update_existing = self
                    .moodle_import_preview
                    .iter()
                    .any(|d| d.selected && (d.update_summary.is_some() || d.external_id.is_some()));
                let total_items = items.len();
                self.begin_requests(
                    1,
                    format!("Sincronizando {total_items} tarefas do Moodle em lotes..."),
                );
                Task::perform(
                    async move {
                        client
                            .bulk_import_tasks_chunked(items, update_existing)
                            .await
                    },
                    Message::MoodleImportCompleted,
                )
            }
            Message::MoodleImportCompleted(result) => {
                self.finish_request();
                match result {
                    Ok(res) => {
                        let created_count = res.created.len();
                        let updated_count = res.updated.len();
                        for task in res.created.iter().chain(res.updated.iter()) {
                            apply_task_update_locally(
                                &mut self.tasks,
                                &mut self.today_dashboard,
                                self.task_filter,
                                task,
                            );
                        }
                        sort_tasks_by_due_date(&mut self.tasks);
                        self.moodle_import_editor = text_editor::Content::new();
                        self.moodle_import_preview.clear();
                        self.moodle_import_feedback = None;
                        self.show_moodle_import = false;

                        let mut summary_parts = Vec::new();
                        if created_count == 1 {
                            summary_parts.push("1 nova".to_string());
                        } else if created_count > 1 {
                            summary_parts.push(format!("{created_count} novas"));
                        }
                        if updated_count == 1 {
                            summary_parts.push("1 atualizada".to_string());
                        } else if updated_count > 1 {
                            summary_parts.push(format!("{updated_count} atualizadas"));
                        }
                        if res.skipped_duplicates > 0 {
                            summary_parts.push(format!("{} sem alteração", res.skipped_duplicates));
                        }
                        let msg = if summary_parts.is_empty() {
                            "Sincronização com o Moodle concluída.".to_string()
                        } else {
                            format!("Moodle sincronizado: {}.", summary_parts.join(", "))
                        };
                        self.info_message = Some(msg);

                        if let Some(client) = self.api.clone() {
                            let status_filter = self.task_filter.to_api_status();
                            let c_today = client.clone();
                            self.begin_requests(2, "Atualizando painel e tarefas...");
                            Task::batch([
                                Task::perform(
                                    async move { c_today.get_today().await },
                                    Message::TodayLoaded,
                                ),
                                Task::perform(
                                    async move { client.list_tasks(None, status_filter).await },
                                    Message::TasksLoaded,
                                ),
                            ])
                        } else {
                            Task::none()
                        }
                    }
                    Err(err) => {
                        self.handle_api_error(err);
                        Task::none()
                    }
                }
            }

            // Grade simulator
            Message::ToggleGradeSimulation => {
                self.grade_sim_active = !self.grade_sim_active;
                if self.grade_sim_active {
                    self.grade_sim_inputs = self.assessment_score_inputs.clone();
                } else {
                    self.grade_sim_inputs.clear();
                }
                Task::none()
            }
            Message::GradeSimInputChanged(id, val) => {
                self.grade_sim_inputs.insert(id, val);
                Task::none()
            }
            Message::ResetGradeSimulation => {
                self.grade_sim_inputs = self.assessment_score_inputs.clone();
                Task::none()
            }

            // Inline task editing
            Message::StartEditTask(id) => {
                self.error_message = None;
                self.info_message = None;
                if let Some(task) = self.tasks.iter().find(|t| t.id == id).cloned() {
                    self.editing_task_id = Some(id);
                    self.edit_task_title = task.title;
                    self.edit_task_description = text_editor::Content::with_text(
                        task.description.as_deref().unwrap_or(""),
                    );
                    self.edit_task_kind = TaskKindOption::from_kind(task.kind);
                    self.edit_task_effort = EffortOption(task.effort.clamp(1, 5));
                    self.edit_task_due_date =
                        task.due_at.map(format_datetime_br).unwrap_or_default();
                    self.edit_task_subject_id = task.subject_id;
                }
                Task::none()
            }
            Message::CancelEditTask => {
                self.editing_task_id = None;
                self.error_message = None;
                Task::none()
            }
            Message::EditTaskTitleChanged(v) => {
                self.edit_task_title = v;
                Task::none()
            }
            Message::EditTaskDescAction(action) => {
                self.edit_task_description.perform(action);
                Task::none()
            }
            Message::EditTaskKindChanged(k) => {
                self.edit_task_kind = k;
                Task::none()
            }
            Message::EditTaskEffortChanged(e) => {
                self.edit_task_effort = e;
                Task::none()
            }
            Message::EditTaskDueChanged(v) => {
                self.edit_task_due_date = v;
                Task::none()
            }
            Message::EditTaskSubjectChanged(opt) => {
                self.edit_task_subject_id = opt.id;
                Task::none()
            }
            Message::SaveEditTask => {
                if self.busy {
                    return Task::none();
                }
                let Some(id) = self.editing_task_id else {
                    return Task::none();
                };
                self.error_message = None;
                self.info_message = None;

                let title = self.edit_task_title.trim().to_string();
                if title.is_empty() {
                    self.error_message =
                        Some("O título da tarefa não pode ficar vazio.".to_string());
                    return Task::none();
                }

                let due_at = match parse_optional_due_at(&self.edit_task_due_date) {
                    Ok(dt) => dt,
                    Err(msg) => {
                        self.error_message = Some(msg);
                        return Task::none();
                    }
                };

                let raw_desc = self.edit_task_description.text();
                let desc_opt = (!raw_desc.trim().is_empty()).then(|| raw_desc.trim().to_string());

                let Some(client) = self.api.clone() else {
                    return Task::none();
                };

                let payload = UpdateTaskRequest {
                    subject_id: Some(self.edit_task_subject_id),
                    assessment_id: None,
                    title: Some(title),
                    description: Some(desc_opt),
                    kind: Some(self.edit_task_kind.to_kind()),
                    status: None,
                    due_at: Some(due_at),
                    effort: Some(self.edit_task_effort.0),
                    manual_boost: None,
                };

                self.begin_requests(1, "Salvando alterações da tarefa...");
                Task::perform(
                    async move { client.update_task(id, &payload).await },
                    Message::TaskUpdated,
                )
            }

            // Sessions management
            Message::LoadSessions => {
                self.error_message = None;
                self.info_message = None;
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                self.begin_requests(1, "Carregando sessões...");
                Task::perform(
                    async move { client.list_sessions().await },
                    Message::SessionsLoaded,
                )
            }
            Message::SessionsLoaded(result) => {
                self.finish_request();
                match result {
                    Ok(list) => {
                        self.sessions = list;
                        self.sessions_loaded = true;
                    }
                    Err(err) => self.handle_api_error(err),
                }
                Task::none()
            }
            Message::RevokeSession(id) => {
                self.error_message = None;
                self.info_message = None;
                let Some(client) = self.api.clone() else {
                    return Task::none();
                };
                self.begin_requests(1, "Revogando sessão...");
                Task::perform(
                    async move { (id, client.revoke_session(id).await) },
                    |(id, res)| Message::SessionRevoked(id, res),
                )
            }
            Message::SessionRevoked(id, result) => {
                self.finish_request();
                match result {
                    Ok(()) => {
                        self.sessions.retain(|s| s.id != id);
                        self.info_message = Some("Sessão revogada com sucesso.".to_string());
                    }
                    Err(err) => self.handle_api_error(err),
                }
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        match self.screen {
            Screen::RestoringSession => ui::login::view_restoring(self),
            Screen::Auth => ui::login::view_auth(self),
            Screen::Main => self.view_main(),
        }
    }

    fn view_main(&self) -> Element<'_, Message> {
        let p = theme::palette_from_flag(self.theme_is_light);

        let user_label = match &self.current_user {
            Some(user) => user
                .display_name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&user.email)
                .to_string(),
            None => "Usuário".to_string(),
        };
        let user_email = self
            .current_user
            .as_ref()
            .map(|u| u.email.as_str())
            .unwrap_or("");
        let server_label = self
            .api
            .as_ref()
            .map(|c| c.base_url())
            .unwrap_or(self.server_url_input.as_str());

        let pending_count = self
            .today_dashboard
            .as_ref()
            .map(|d| {
                d.prioritized_tasks
                    .iter()
                    .filter(|t| t.task.status != TaskStatus::Done)
                    .count()
            })
            .unwrap_or_else(|| {
                self.tasks
                    .iter()
                    .filter(|t| t.status != TaskStatus::Done)
                    .count()
            });

        let nav_today = nav_item(
            "Hoje",
            Some(pending_count),
            self.active_tab == Tab::Today,
            Tab::Today,
            p,
        );

        let nav_subjects = nav_item(
            "Disciplinas",
            Some(self.subjects.len()),
            self.active_tab == Tab::Subjects,
            Tab::Subjects,
            p,
        );

        let nav_tasks = nav_item(
            "Tarefas",
            Some(self.tasks.len()),
            self.active_tab == Tab::Tasks,
            Tab::Tasks,
            p,
        );

        let nav_sessions = nav_item(
            "Sessões",
            self.sessions_loaded.then_some(self.sessions.len()),
            self.active_tab == Tab::Sessions,
            Tab::Sessions,
            p,
        );

        let theme_btn_label = if self.theme_is_light {
            "Modo Escuro"
        } else {
            "Modo Claro"
        };
        let theme_btn = button(
            row![
                horizontal_space(),
                text(theme_btn_label).size(12),
                horizontal_space()
            ]
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(theme::secondary_button)
        .on_press(Message::ToggleTheme);

        let refresh_btn = button(
            row![
                horizontal_space(),
                text(if self.busy {
                    "Sincronizando..."
                } else {
                    "Sincronizar"
                })
                .size(12),
                horizontal_space()
            ]
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(theme::secondary_button)
        .on_press_maybe((!self.busy).then_some(Message::RefreshAll));

        let logout_btn = button(
            row![horizontal_space(), text("Sair").size(12), horizontal_space()]
                .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(theme::danger_button)
        .on_press_maybe((!self.busy).then_some(Message::LogoutPressed));

        let brand = row![
            image(ui::app_logo_handle()).width(32).height(32),
            column![
                text("Central Duck")
                    .size(16)
                    .font(theme::font_bold())
                    .color(p.text_primary),
                text("Studing").size(11).color(p.text_muted),
            ]
            .spacing(1),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let sidebar = container(
            column![
                brand,
                Space::with_height(6),
                nav_today,
                nav_subjects,
                nav_tasks,
                nav_sessions,
                Space::with_height(Length::Fill),
                container(
                    column![
                        text(user_label)
                            .size(13)
                            .font(theme::font_semibold())
                            .color(p.text_primary),
                        text(user_email).size(11).color(p.text_muted),
                        text(server_label).size(10).color(p.text_muted),
                    ]
                    .spacing(2),
                )
                .padding(10)
                .width(Length::Fill)
                .style(theme::card_style),
                theme_btn,
                refresh_btn,
                logout_btn,
            ]
            .spacing(7)
            .padding(16)
            .height(Length::Fill),
        )
        .width(Length::Fixed(232.0))
        .height(Length::Fill)
        .style(theme::sidebar_style);

        let mut right_col = column![].width(Length::Fill).height(Length::Fill);

        if let Some(err) = &self.error_message {
            right_col = right_col.push(
                container(
                    row![
                        text(err)
                            .size(12)
                            .color(p.farol_red)
                            .width(Length::Fill),
                        button(text("Fechar").size(12))
                            .padding([4, 8])
                            .style(theme::ghost_button)
                            .on_press(Message::DismissBanner),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([8, 20])
                .width(Length::Fill)
                .style(theme::banner_style(theme::Farol::Red)),
            );
        }

        if let Some(info) = &self.info_message {
            right_col = right_col.push(
                container(
                    row![
                        text(info)
                            .size(12)
                            .color(p.farol_green)
                            .width(Length::Fill),
                        button(text("Fechar").size(12))
                            .padding([4, 8])
                            .style(theme::ghost_button)
                            .on_press(Message::DismissBanner),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([8, 20])
                .width(Length::Fill)
                .style(theme::banner_style(theme::Farol::Green)),
            );
        }

        let tab_content = match self.active_tab {
            Tab::Today => ui::today::view(self),
            Tab::Subjects => ui::subjects::view(self),
            Tab::Tasks => ui::tasks::view(self),
            Tab::Sessions => ui::sessions::view(self),
        };

        right_col = right_col.push(tab_content);

        container(
            row![sidebar, right_col]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::app_background)
        .into()
    }
}

fn nav_item<'a>(
    label: &'a str,
    count: Option<usize>,
    active: bool,
    tab: Tab,
    p: theme::Palette,
) -> Element<'a, Message> {
    let mut content = row![text(label).size(14).width(Length::Fill)].align_y(Alignment::Center);
    if let Some(n) = count {
        content = content.push(
            text(n.to_string())
                .size(12)
                .color(if active { p.text_primary } else { p.text_muted }),
        );
    }

    button(content)
        .padding([10, 12])
        .width(Length::Fill)
        .style(theme::nav_button_style(active))
        .on_press(Message::SelectTab(tab))
        .into()
}

fn format_score_input(value: f64) -> String {
    let formatted = format!("{value:.2}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

fn apply_grade_summary_locally(
    subjects: &mut [SubjectDashboardItem],
    today_dashboard: &mut Option<TodayDashboardResponse>,
    subject_id: Uuid,
    summary: &SubjectGradeSummary,
) {
    for item in subjects.iter_mut() {
        if item.subject.id == subject_id {
            item.grade_summary = summary.clone();
        }
    }
    if let Some(today) = today_dashboard.as_mut() {
        for item in today.subjects.iter_mut() {
            if item.subject.id == subject_id {
                item.grade_summary = summary.clone();
            }
        }
    }
}

fn apply_task_update_locally(
    tasks: &mut Vec<StudyTask>,
    today_dashboard: &mut Option<TodayDashboardResponse>,
    filter: TaskFilter,
    updated: &StudyTask,
) {
    if filter.matches_task(updated) {
        if let Some(existing) = tasks.iter_mut().find(|t| t.id == updated.id) {
            *existing = updated.clone();
        } else {
            tasks.push(updated.clone());
        }
    } else {
        tasks.retain(|t| t.id != updated.id);
    }

    if let Some(today) = today_dashboard.as_mut() {
        for item in today.prioritized_tasks.iter_mut() {
            if item.task.id == updated.id {
                item.task = updated.clone();
            }
        }
    }
}

fn remove_task_locally(
    tasks: &mut Vec<StudyTask>,
    today_dashboard: &mut Option<TodayDashboardResponse>,
    task_id: Uuid,
) {
    tasks.retain(|t| t.id != task_id);
    if let Some(today) = today_dashboard.as_mut() {
        today.prioritized_tasks.retain(|item| item.task.id != task_id);
    }
}

fn sort_tasks_by_due_date(tasks: &mut [StudyTask]) {
    tasks.sort_by(|a, b| match (a.due_at, b.due_at) {
        (Some(da), Some(db)) => da.cmp(&db).then_with(|| a.title.cmp(&b.title)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.title.cmp(&b.title),
    });
}

fn count_pending_moodle_tasks(
    today: Option<&TodayDashboardResponse>,
    fallback_tasks: &[StudyTask],
) -> (usize, usize) {
    let mut pending_with_url = 0usize;
    let mut missing_due = 0usize;

    let mut visit = |task: &StudyTask| {
        if task.external_source.as_deref() == Some("moodle")
            && task.status != TaskStatus::Done
            && task
                .external_url
                .as_deref()
                .is_some_and(|u| !u.trim().is_empty())
        {
            pending_with_url += 1;
            if task.due_at.is_none() {
                missing_due += 1;
            }
        }
    };

    if let Some(dashboard) = today {
        for item in &dashboard.prioritized_tasks {
            visit(&item.task);
        }
    } else {
        for task in fallback_tasks {
            visit(task);
        }
    }

    (pending_with_url, missing_due)
}

fn build_import_drafts_from_report(items: Vec<SyncedMoodleItem>) -> Vec<MoodleImportDraft> {
    items
        .into_iter()
        .map(|item| {
            let is_completed_in_moodle =
                item.completion_status == MoodleCompletionStatus::Completed;
            let (selected, dup_status, update_summary) = match item.state {
                SyncItemState::New => (
                    !is_completed_in_moodle && !item.is_stale_past,
                    ImportDuplicateStatus::New,
                    None,
                ),
                SyncItemState::Updated {
                    existing_task_id,
                    changes,
                } => (
                    true,
                    ImportDuplicateStatus::Duplicate { existing_task_id },
                    Some(changes.join(", ")),
                ),
                SyncItemState::Unchanged { existing_task_id } => (
                    false,
                    ImportDuplicateStatus::Duplicate { existing_task_id },
                    None,
                ),
            };
            let title_input = item.title.clone();
            let due_input = item.due_at.map(format_datetime_br).unwrap_or_default();
            let subject_id = item.matched_subject_id;
            let parsed = ParsedMoodleTask {
                title: item.title,
                description: item.description,
                kind: item.kind,
                due_at: item.due_at,
                effort: item.effort,
                raw_course: item.raw_course,
                matched_subject_id: subject_id,
                duplicate_status: dup_status,
            };
            MoodleImportDraft {
                selected,
                parsed,
                title_input,
                original_due_input: due_input.clone(),
                due_input,
                subject_id,
                status: item.status,
                external_source: Some("moodle".to_string()),
                external_id: Some(item.external_id),
                external_url: item.external_url,
                update_summary,
                completion_status: item.completion_status,
                completion_reason: item.completion_reason,
                is_stale_past: item.is_stale_past,
                is_from_auto_sync: true,
            }
        })
        .collect()
}

pub(crate) fn draft_has_no_due(draft: &MoodleImportDraft) -> bool {
    draft.due_input.trim().is_empty() && draft.parsed.due_at.is_none()
}

fn select_recommended_moodle_drafts(drafts: &mut [MoodleImportDraft], hide_no_due: bool) {
    for d in drafts {
        if hide_no_due && draft_has_no_due(d) {
            d.selected = false;
            continue;
        }
        let is_update = d.update_summary.is_some();
        let is_new_actionable = matches!(d.parsed.duplicate_status, ImportDuplicateStatus::New)
            && d.completion_status != MoodleCompletionStatus::Completed
            && !d.is_stale_past;
        d.selected = is_update || is_new_actionable;
    }
}

fn resolve_draft_due_at(draft: &MoodleImportDraft) -> Result<Option<DateTime<Utc>>, String> {
    if draft.due_input.trim() == draft.original_due_input.trim() {
        return Ok(draft.parsed.due_at);
    }
    parse_optional_due_at(&draft.due_input)
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use shared::dto::{SubjectDashboardItem, TodayDashboardResponse};
    use shared::grades::{GradeStatus, SubjectGradeSummary};
    use shared::models::{Subject, Task as StudyTask, TaskKind, TaskStatus};
    use shared::priority::{PrioritizedTask, PriorityBucket};
    use std::collections::HashMap;
    use uuid::Uuid;

    use crate::moodle_sync::parser::{
        ActivityOrigin, MoodleCompletionStatus, SyncItemState, SyncedMoodleItem,
    };
    use crate::ui::TaskFilter;

    use super::{
        apply_grade_summary_locally, apply_task_update_locally, build_import_drafts_from_report,
        count_pending_moodle_tasks, load_window_icon, remove_task_locally, resolve_draft_due_at,
        select_recommended_moodle_drafts, sort_tasks_by_due_date,
    };

    fn sample_summary(status: GradeStatus, avg: Option<f64>) -> SubjectGradeSummary {
        SubjectGradeSummary {
            passing_grade: 6.0,
            earned_points: avg.unwrap_or(0.0) * 0.5,
            completed_weight: 0.5,
            remaining_weight: 0.5,
            current_average: avg,
            projected_minimum: avg.unwrap_or(0.0) * 0.5,
            projected_maximum: 10.0,
            needed_average_on_remaining: Some(5.0),
            status,
            nodes: Vec::new(),
            leaf_effective_weights: HashMap::new(),
        }
    }

    fn sample_task(id: Uuid, status: TaskStatus) -> StudyTask {
        StudyTask {
            id,
            subject_id: None,
            assessment_id: None,
            title: "Entrega".to_string(),
            description: None,
            kind: TaskKind::Delivery,
            status,
            due_at: None,
            effort: 2,
            manual_boost: 0,
            external_source: None,
            external_id: None,
            external_url: None,
        }
    }

    #[test]
    fn embedded_window_icon_decodes_cleanly() {
        assert!(load_window_icon().is_some());
    }

    #[test]
    fn apply_grade_summary_updates_subjects_and_today_in_place() {
        let subject_id = Uuid::new_v4();
        let subject = Subject {
            id: subject_id,
            semester_id: Uuid::new_v4(),
            name: "Linguagem de Programação".to_string(),
            code: Some("1CCOA".to_string()),
            passing_grade: 6.0,
            color_hex: None,
        };
        let initial = sample_summary(GradeStatus::AtRisk, Some(4.5));
        let updated = sample_summary(GradeStatus::OnTrack, Some(8.2));

        let mut subjects = vec![SubjectDashboardItem {
            subject: subject.clone(),
            grade_summary: initial.clone(),
        }];
        let mut today = Some(TodayDashboardResponse {
            generated_at: Utc::now(),
            active_semester: None,
            prioritized_tasks: Vec::new(),
            subjects: vec![SubjectDashboardItem {
                subject,
                grade_summary: initial,
            }],
        });

        apply_grade_summary_locally(&mut subjects, &mut today, subject_id, &updated);

        assert_eq!(subjects[0].grade_summary.status, GradeStatus::OnTrack);
        assert_eq!(subjects[0].grade_summary.current_average, Some(8.2));
        let today_ref = today.as_ref().unwrap();
        assert_eq!(today_ref.subjects[0].grade_summary.status, GradeStatus::OnTrack);
    }

    #[test]
    fn apply_task_update_and_remove_update_local_lists_without_refetch() {
        let id = Uuid::new_v4();
        let todo = sample_task(id, TaskStatus::Todo);
        let done = sample_task(id, TaskStatus::Done);

        let mut tasks = vec![todo.clone()];
        let mut today = Some(TodayDashboardResponse {
            generated_at: Utc::now(),
            active_semester: None,
            prioritized_tasks: vec![PrioritizedTask {
                task: todo,
                score: 50.0,
                bucket: PriorityBucket::Today,
                reasons: Vec::new(),
            }],
            subjects: Vec::new(),
        });

        // Quando o filtro é Todo, marcar como Done remove da lista filtrada e atualiza Today
        apply_task_update_locally(&mut tasks, &mut today, TaskFilter::Todo, &done);
        assert!(tasks.is_empty());
        assert_eq!(today.as_ref().unwrap().prioritized_tasks[0].task.status, TaskStatus::Done);

        // Quando o filtro é All, mantém na lista e remove_task_locally limpa tudo
        apply_task_update_locally(&mut tasks, &mut today, TaskFilter::All, &done);
        assert_eq!(tasks.len(), 1);
        remove_task_locally(&mut tasks, &mut today, id);
        assert!(tasks.is_empty());
        assert!(today.as_ref().unwrap().prioritized_tasks.is_empty());
    }

    fn sample_synced_item(
        external_id: &str,
        due_at: Option<chrono::DateTime<Utc>>,
        completion_status: MoodleCompletionStatus,
        is_stale_past: bool,
        state: SyncItemState,
    ) -> SyncedMoodleItem {
        let completed = completion_status == MoodleCompletionStatus::Completed;
        SyncedMoodleItem {
            external_id: external_id.to_string(),
            external_url: Some(format!("https://moodle.exemplo.edu.br/mod/assign/view.php?id={external_id}")),
            title: format!("Atividade {external_id}"),
            description: None,
            kind: TaskKind::Delivery,
            status: if completed || is_stale_past {
                TaskStatus::Done
            } else {
                TaskStatus::Todo
            },
            due_at,
            effort: 3,
            raw_course: Some("Algoritmos".to_string()),
            matched_subject_id: None,
            module_type: "assign".to_string(),
            submitted_in_moodle: completed,
            completion_status,
            completion_reason: completed.then(|| "Enviado para avaliação".to_string()),
            is_stale_past,
            origin: ActivityOrigin::CoursePage,
            state,
        }
    }

    #[test]
    fn build_import_drafts_and_recommended_selection_respect_completion_and_updates() {
        let existing_id = Uuid::new_v4();
        let unchanged_id = Uuid::new_v4();
        let due_59 = Utc.with_ymd_and_hms(2026, 12, 20, 23, 59, 59).unwrap();

        let items = vec![
            sample_synced_item(
                "1",
                Some(due_59),
                MoodleCompletionStatus::Pending,
                false,
                SyncItemState::New,
            ),
            sample_synced_item(
                "2",
                Some(due_59),
                MoodleCompletionStatus::Completed,
                false,
                SyncItemState::New,
            ),
            sample_synced_item(
                "3",
                Some(due_59),
                MoodleCompletionStatus::Completed,
                false,
                SyncItemState::Updated {
                    existing_task_id: existing_id,
                    changes: vec![
                        "Prazo definido: 20/12/2026 20:59".to_string(),
                        "Concluída no Moodle (marcar concluída)".to_string(),
                    ],
                },
            ),
            sample_synced_item(
                "4",
                Some(due_59),
                MoodleCompletionStatus::Pending,
                false,
                SyncItemState::Unchanged {
                    existing_task_id: unchanged_id,
                },
            ),
        ];

        let mut drafts = build_import_drafts_from_report(items);
        assert_eq!(drafts.len(), 4);
        assert!(drafts[0].selected);
        assert_eq!(drafts[0].completion_status, MoodleCompletionStatus::Pending);
        assert!(!drafts[1].selected);
        assert_eq!(drafts[1].completion_status, MoodleCompletionStatus::Completed);
        assert!(drafts[2].selected);
        assert!(drafts[2].update_summary.as_deref().unwrap().contains("Concluída no Moodle"));
        assert!(!drafts[3].selected);

        // Desmarcar tudo e depois acionar selecao recomendada deve marcar apenas nova pendente e atualizada
        for d in &mut drafts {
            d.selected = false;
        }
        select_recommended_moodle_drafts(&mut drafts, false);
        assert!(drafts[0].selected);
        assert!(!drafts[1].selected);
        assert!(drafts[2].selected);
        assert!(!drafts[3].selected);

        // Com filtro hide_no_due ativo, rascunhos sem prazo ficam desmarcados
        let mut undated_drafts = build_import_drafts_from_report(vec![
            sample_synced_item("20", None, MoodleCompletionStatus::Pending, false, SyncItemState::New),
            sample_synced_item("21", Some(due_59), MoodleCompletionStatus::Pending, false, SyncItemState::New),
        ]);
        select_recommended_moodle_drafts(&mut undated_drafts, true);
        assert!(!undated_drafts[0].selected);
        assert!(undated_drafts[1].selected);

        // TaskFilter::NoDueDate filtra apenas tarefas sem prazo
        let no_due = sample_task(Uuid::new_v4(), TaskStatus::Todo);
        let mut with_due = sample_task(Uuid::new_v4(), TaskStatus::Todo);
        with_due.due_at = Some(due_59);
        assert!(TaskFilter::NoDueDate.matches_task(&no_due));
        assert!(!TaskFilter::NoDueDate.matches_task(&with_due));
    }

    #[test]
    fn resolve_draft_due_at_preserves_original_seconds_unless_user_edits() {
        let due_59 = Utc.with_ymd_and_hms(2026, 12, 20, 23, 59, 59).unwrap();
        let items = vec![sample_synced_item(
            "10",
            Some(due_59),
            MoodleCompletionStatus::Pending,
            false,
            SyncItemState::New,
        )];
        let mut draft = build_import_drafts_from_report(items).pop().unwrap();

        // Sem edicao manual, mantem exatamente o timestamp original (com :59)
        assert_eq!(resolve_draft_due_at(&draft).unwrap(), Some(due_59));

        // Quando o usuario limpa o campo, vira None
        draft.due_input.clear();
        assert_eq!(resolve_draft_due_at(&draft).unwrap(), None);

        // Quando o usuario edita manualmente, faz parse do novo valor
        draft.due_input = "2026-12-25 18:00".to_string();
        assert!(resolve_draft_due_at(&draft).unwrap().is_some());
    }

    #[test]
    fn sort_tasks_by_due_date_orders_dated_tasks_before_undated() {
        let t_later = Utc.with_ymd_and_hms(2026, 12, 25, 12, 0, 0).unwrap();
        let t_sooner = Utc.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap();

        let mut a = sample_task(Uuid::new_v4(), TaskStatus::Todo);
        a.title = "Sem prazo".to_string();
        let mut b = sample_task(Uuid::new_v4(), TaskStatus::Todo);
        b.title = "Depois".to_string();
        b.due_at = Some(t_later);
        let mut c = sample_task(Uuid::new_v4(), TaskStatus::Todo);
        c.title = "Antes".to_string();
        c.due_at = Some(t_sooner);

        let mut list = vec![a, b, c];
        sort_tasks_by_due_date(&mut list);
        assert_eq!(list[0].title, "Antes");
        assert_eq!(list[1].title, "Depois");
        assert_eq!(list[2].title, "Sem prazo");
    }

    #[test]
    fn count_pending_moodle_tasks_uses_unfiltered_today_dashboard() {
        let mut t1 = sample_task(Uuid::new_v4(), TaskStatus::Todo);
        t1.external_source = Some("moodle".to_string());
        t1.external_url = Some("https://moodle.exemplo.edu.br/mod/assign/view.php?id=1".to_string());
        t1.due_at = None;

        let mut t2 = sample_task(Uuid::new_v4(), TaskStatus::InProgress);
        t2.external_source = Some("moodle".to_string());
        t2.external_url = Some("https://moodle.exemplo.edu.br/mod/quiz/view.php?id=2".to_string());
        t2.due_at = Some(Utc::now());

        let mut t3 = sample_task(Uuid::new_v4(), TaskStatus::Done);
        t3.external_source = Some("moodle".to_string());
        t3.external_url = Some("https://moodle.exemplo.edu.br/mod/assign/view.php?id=3".to_string());

        let today = TodayDashboardResponse {
            generated_at: Utc::now(),
            active_semester: None,
            prioritized_tasks: vec![t1, t2, t3]
                .into_iter()
                .map(|task| PrioritizedTask {
                    task,
                    score: 10.0,
                    bucket: PriorityBucket::Backlog,
                    reasons: Vec::new(),
                })
                .collect(),
            subjects: Vec::new(),
        };

        // Mesmo que a lista filtrada na aba Tarefas esteja vazia, usa o painel completo
        let (pending_total, missing_due) = count_pending_moodle_tasks(Some(&today), &[]);
        assert_eq!(pending_total, 2);
        assert_eq!(missing_due, 1);
    }
}
