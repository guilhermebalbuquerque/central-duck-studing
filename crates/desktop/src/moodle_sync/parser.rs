use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, FixedOffset, Utc};
use scraper::{ElementRef, Html, Selector};
use serde::Deserialize;
use serde_json::Value;
use shared::models::{Subject, Task, TaskKind, TaskStatus};
use shared::moodle_import::{
    clean_moodle_title, default_effort_for_kind, extract_datetime_from_fragment, infer_task_kind,
    match_subject, normalize_for_match, parse_datetime_inline,
};
use url::Url;
use uuid::Uuid;

pub const STALE_ACTIVITY_DAYS: i64 = 14;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoodleCourse {
    pub id: u64,
    pub fullname: String,
    pub shortname: Option<String>,
    pub view_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityOrigin {
    Timeline,
    Calendar,
    CoursePage,
    Both,
    ExistingDb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoodleCompletionStatus {
    Completed,
    Pending,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CompletionSignals {
    pub overall_done: bool,
    pub action_condition_done: bool,
    pub has_pending_student_action: bool,
    pub only_view_done: bool,
    pub has_any_signal: bool,
}

impl CompletionSignals {
    pub fn is_completed(&self) -> bool {
        if self.has_pending_student_action {
            return false;
        }
        self.action_condition_done || (self.overall_done && !self.only_view_done)
    }

    pub fn to_completion_status(&self) -> MoodleCompletionStatus {
        if self.is_completed() {
            MoodleCompletionStatus::Completed
        } else if self.has_pending_student_action || (self.has_any_signal && !self.only_view_done) {
            MoodleCompletionStatus::Pending
        } else {
            MoodleCompletionStatus::Unknown
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CourseModuleState {
    pub cmid: u64,
    pub has_completion: bool,
    /// 0 = incomplete, 1 = complete, 2 = complete_pass, 3 = complete_fail
    pub completion_state: u8,
    pub is_overall_complete: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MoodleActivity {
    pub external_id: String,
    pub cmid: Option<u64>,
    pub external_url: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub course_id: Option<u64>,
    pub course_name: Option<String>,
    pub module_type: String,
    pub due_at: Option<DateTime<Utc>>,
    pub submitted_or_done: bool,
    pub completion_status: MoodleCompletionStatus,
    pub completion_reason: Option<String>,
    pub origin: ActivityOrigin,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActivityDetail {
    pub description: Option<String>,
    pub due_at: Option<DateTime<Utc>>,
    pub submitted: bool,
    pub completion_status: MoodleCompletionStatus,
    pub completion_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncItemState {
    New,
    Updated {
        existing_task_id: Uuid,
        changes: Vec<String>,
    },
    Unchanged {
        existing_task_id: Uuid,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct SyncedMoodleItem {
    pub external_id: String,
    pub external_url: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub kind: TaskKind,
    pub status: TaskStatus,
    pub due_at: Option<DateTime<Utc>>,
    pub effort: u8,
    pub raw_course: Option<String>,
    pub matched_subject_id: Option<Uuid>,
    pub module_type: String,
    pub submitted_in_moodle: bool,
    pub completion_status: MoodleCompletionStatus,
    pub completion_reason: Option<String>,
    pub is_stale_past: bool,
    pub origin: ActivityOrigin,
    pub state: SyncItemState,
}

/// Compara dois prazos em granularidade de minuto para evitar falsos diffs (:59 vs :00).
pub fn due_at_differs(a: Option<DateTime<Utc>>, b: Option<DateTime<Utc>>) -> bool {
    match (a, b) {
        (Some(da), Some(db)) => da.timestamp().div_euclid(60) != db.timestamp().div_euclid(60),
        (None, None) => false,
        _ => true,
    }
}

/// Extrai o `sesskey` de uma página HTML autenticada do Moodle (3.x e 4.x).
pub fn extract_sesskey_from_html(html: &str) -> Option<String> {
    for marker in ["\"sesskey\":\"", "'sesskey':'", "sesskey="] {
        if let Some(idx) = html.find(marker) {
            let rest = &html[idx + marker.len()..];
            let token: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if (6..=64).contains(&token.len()) {
                return Some(token);
            }
        }
    }
    None
}

/// Extrai `M.cfg.wwwroot` do HTML do Moodle, validando que permanece em `https://` no mesmo host.
pub fn extract_wwwroot_from_html(html: &str, expected_base_url: &str) -> Option<String> {
    for (marker, quote) in [("\"wwwroot\":\"", '"'), ("'wwwroot':'", '\'')] {
        if let Some(idx) = html.find(marker) {
            let rest = &html[idx + marker.len()..];
            let raw: String = rest.chars().take_while(|&c| c != quote).collect();
            let unescaped = raw.replace("\\/", "/");
            if let Some(safe) = resolve_same_host_https_url(expected_base_url, &unescaped) {
                return Some(safe.trim_end_matches('/').to_string());
            }
        }
    }
    None
}

/// Detecta páginas de bloqueio WAF / CAPTCHA para abortar imediatamente sem insistir.
pub fn looks_like_captcha_or_waf(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("cf-turnstile")
        || lower.contains("g-recaptcha")
        || lower.contains("hcaptcha")
        || lower.contains("challenge-platform")
        || lower.contains("attention required! | cloudflare")
        || lower.contains("just a moment...")
}

/// Detecta se o HTML retornado é uma página de login do Moodle ou Microsoft Entra ID.
pub fn looks_like_login_page(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("login.microsoftonline.com")
        || lower.contains("id=\"login\"")
        || lower.contains("action=\"/login/index.php\"")
        || (lower.contains("name=\"username\"") && lower.contains("name=\"password\""))
}

#[derive(Debug, Deserialize)]
struct AjaxEnvelope<T> {
    #[serde(default)]
    error: bool,
    data: Option<T>,
    exception: Option<AjaxException>,
}

#[derive(Debug, Deserialize)]
struct AjaxException {
    #[serde(default)]
    errorcode: String,
    #[serde(default)]
    message: String,
}

#[derive(Debug, Deserialize)]
struct TimelineData {
    #[serde(default)]
    events: Vec<TimelineEvent>,
}

#[derive(Debug, Deserialize)]
struct TimelineEvent {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    modulename: Option<String>,
    #[serde(default)]
    eventtype: Option<String>,
    #[serde(default)]
    instance: Option<u64>,
    #[serde(default)]
    timestart: Option<i64>,
    #[serde(default)]
    timesort: Option<i64>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    course: Option<TimelineCourse>,
    #[serde(default)]
    action: Option<TimelineAction>,
}

#[derive(Debug, Deserialize)]
struct TimelineCourse {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    fullname: String,
    #[serde(default)]
    shortname: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TimelineAction {
    #[serde(default)]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MonthlyCalendarData {
    #[serde(default)]
    weeks: Vec<MonthlyWeek>,
}

#[derive(Debug, Deserialize)]
struct MonthlyWeek {
    #[serde(default)]
    days: Vec<MonthlyDay>,
}

#[derive(Debug, Deserialize)]
struct MonthlyDay {
    #[serde(default)]
    events: Vec<TimelineEvent>,
}

#[derive(Debug, Deserialize)]
struct CoursesData {
    #[serde(default)]
    courses: Vec<AjaxCourse>,
}

#[derive(Debug, Deserialize)]
struct AjaxCourse {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    fullname: String,
    #[serde(default)]
    shortname: Option<String>,
    #[serde(default)]
    viewurl: Option<String>,
}

/// Interpreta a resposta JSON do método `core_calendar_get_action_events_by_timesort`.
pub fn parse_timeline_ajax_json(
    raw_json: &str,
    base_url: &str,
) -> Result<Vec<MoodleActivity>, String> {
    let envelope: AjaxEnvelope<TimelineData> = parse_single_or_array_envelope(raw_json, 0)?;
    if envelope.error {
        let code = envelope
            .exception
            .as_ref()
            .map(|e| e.errorcode.as_str())
            .unwrap_or("");
        let msg = envelope
            .exception
            .as_ref()
            .map(|e| e.message.as_str())
            .unwrap_or("erro desconhecido no AJAX do Moodle");
        if is_session_expired_errorcode(code) {
            return Err(format!("SESSION_EXPIRED:{code}"));
        }
        return Err(format!("Moodle retornou erro ao ler o Painel: {msg}"));
    }

    let Some(data) = envelope.data else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for ev in data.events {
        if let Some(act) = timeline_event_to_activity(ev, base_url, ActivityOrigin::Timeline, false)
        {
            out.push(act);
        }
    }

    Ok(out)
}

/// Interpreta a resposta JSON de `core_calendar_get_calendar_monthly_view` (Moodle 3.4+/4.x).
/// Aceita estritamente `eventtype` em `due | close | expectcompletionon | submission`,
/// ignorando `open`, `gradingdue`, `user` e `site`.
pub fn parse_monthly_calendar_ajax_json(
    raw_json: &str,
    base_url: &str,
    envelope_index: usize,
) -> Result<Vec<MoodleActivity>, String> {
    let envelope: AjaxEnvelope<MonthlyCalendarData> =
        parse_single_or_array_envelope(raw_json, envelope_index)?;
    if envelope.error {
        let code = envelope
            .exception
            .as_ref()
            .map(|e| e.errorcode.as_str())
            .unwrap_or("");
        if is_session_expired_errorcode(code) {
            return Err(format!("SESSION_EXPIRED:{code}"));
        }
        return Ok(Vec::new());
    }

    let Some(data) = envelope.data else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();
    for week in data.weeks {
        for day in week.days {
            for ev in day.events {
                if let Some(act) =
                    timeline_event_to_activity(ev, base_url, ActivityOrigin::Calendar, true)
                {
                    if seen_ids.insert(act.external_id.clone()) {
                        out.push(act);
                    }
                }
            }
        }
    }

    Ok(out)
}

fn timeline_event_to_activity(
    ev: TimelineEvent,
    base_url: &str,
    origin: ActivityOrigin,
    require_due_eventtype: bool,
) -> Option<MoodleActivity> {
    if require_due_eventtype {
        let ev_type = ev
            .eventtype
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let allowed = matches!(
            ev_type.as_str(),
            "due" | "close" | "expectcompletionon" | "submission"
        );
        if !allowed {
            return None;
        }
    }

    let title = clean_moodle_title(&ev.name);
    if title.is_empty() {
        return None;
    }

    let raw_url = ev
        .action
        .as_ref()
        .and_then(|a| a.url.as_deref())
        .or(ev.url.as_deref());
    let external_url = raw_url.and_then(|u| resolve_same_host_https_url(base_url, u));
    if raw_url.is_some() && external_url.is_none() && require_due_eventtype {
        // Rejeita eventos de calendário cujo link aponte para fora do host HTTPS do Moodle.
        return None;
    }

    let cmid = external_url.as_deref().and_then(extract_cmid_from_url);

    let external_id = if let Some(cid) = cmid {
        format!("cmid:{cid}")
    } else if let Some(inst) = ev.instance.filter(|&i| i > 0) {
        let modname = ev.modulename.as_deref().unwrap_or("activity");
        format!("{modname}:{inst}")
    } else {
        format!("event:{}", ev.id)
    };

    let due_ts = if origin == ActivityOrigin::Calendar {
        ev.timestart.or(ev.timesort)
    } else {
        ev.timesort.or(ev.timestart)
    };
    let due_at = due_ts
        .filter(|&ts| ts > 0)
        .and_then(|ts| DateTime::<Utc>::from_timestamp(ts, 0));

    let description = ev
        .description
        .as_deref()
        .map(strip_html_to_clean_text)
        .filter(|s| !s.is_empty());

    let (course_id, course_name) = match ev.course {
        Some(c) => {
            let name = if !c.fullname.trim().is_empty() {
                Some(c.fullname.trim().to_string())
            } else {
                c.shortname
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            };
            (Some(c.id), name)
        }
        None => (None, None),
    };

    let module_type = ev
        .modulename
        .filter(|m| !m.trim().is_empty())
        .or_else(|| external_url.as_deref().and_then(extract_modtype_from_url))
        .unwrap_or_else(|| "assign".to_string())
        .to_ascii_lowercase();

    Some(MoodleActivity {
        external_id,
        cmid,
        external_url,
        title,
        description,
        course_id,
        course_name,
        module_type,
        due_at,
        submitted_or_done: false,
        completion_status: MoodleCompletionStatus::Unknown,
        completion_reason: None,
        origin,
    })
}

/// Interpreta a resposta JSON de `core_course_get_state` (Moodle 4.x).
/// O campo `data` pode vir como string JSON serializada (padrão do Moodle 4.x) ou objeto JSON direto.
pub fn parse_course_state_ajax_json(
    raw_json: &str,
    envelope_index: usize,
) -> Result<HashMap<u64, CourseModuleState>, String> {
    let envelope: AjaxEnvelope<Value> = parse_single_or_array_envelope(raw_json, envelope_index)?;
    if envelope.error {
        let code = envelope
            .exception
            .as_ref()
            .map(|e| e.errorcode.as_str())
            .unwrap_or("");
        if is_session_expired_errorcode(code) {
            return Err(format!("SESSION_EXPIRED:{code}"));
        }
        return Ok(HashMap::new());
    }

    let Some(raw_data) = envelope.data else {
        return Ok(HashMap::new());
    };

    let state_obj: Value = match raw_data {
        Value::String(s) => match serde_json::from_str::<Value>(&s) {
            Ok(v) => v,
            Err(_) => return Ok(HashMap::new()),
        },
        other @ Value::Object(_) => other,
        _ => return Ok(HashMap::new()),
    };

    let mut map = HashMap::new();
    let Some(cms) = state_obj.get("cm").and_then(Value::as_array) else {
        return Ok(map);
    };

    for cm in cms {
        let Some(cmid) = cm.get("id").and_then(json_value_as_u64).filter(|&id| id > 0) else {
            continue;
        };
        let has_completion = cm
            .get("hascompletion")
            .and_then(json_value_as_bool)
            .unwrap_or(false);
        let completion_state = cm
            .get("completionstate")
            .and_then(json_value_as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(0);
        let is_overall_complete = cm.get("isoverallcomplete").and_then(json_value_as_bool);

        map.insert(
            cmid,
            CourseModuleState {
                cmid,
                has_completion,
                completion_state,
                is_overall_complete,
            },
        );
    }

    Ok(map)
}

fn json_value_as_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn json_value_as_bool(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_u64().map(|x| x != 0),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn is_session_expired_errorcode(code: &str) -> bool {
    matches!(
        code,
        "servicerequireslogin" | "invalidsesskey" | "requireloginerror"
    )
}

/// Interpreta a resposta JSON de `core_course_get_enrolled_courses_by_timeline_classification`.
pub fn parse_courses_ajax_json(
    raw_json: &str,
    base_url: &str,
    envelope_index: usize,
) -> Result<Vec<MoodleCourse>, String> {
    let envelope: AjaxEnvelope<CoursesData> =
        parse_single_or_array_envelope(raw_json, envelope_index)?;
    if envelope.error {
        let code = envelope
            .exception
            .as_ref()
            .map(|e| e.errorcode.as_str())
            .unwrap_or("");
        if is_session_expired_errorcode(code) {
            return Err(format!("SESSION_EXPIRED:{code}"));
        }
        return Ok(Vec::new());
    }

    let Some(data) = envelope.data else {
        return Ok(Vec::new());
    };

    let mut courses = Vec::new();
    let mut seen_ids = HashSet::new();
    for c in data.courses {
        if c.id == 0 || !seen_ids.insert(c.id) {
            continue;
        }
        let fullname = c.fullname.trim().to_string();
        if fullname.is_empty() {
            continue;
        }
        let default_url = format!("{}/course/view.php?id={}", base_url.trim_end_matches('/'), c.id);
        let view_url = c
            .viewurl
            .as_deref()
            .and_then(|u| resolve_same_host_https_url(base_url, u))
            .unwrap_or(default_url);
        courses.push(MoodleCourse {
            id: c.id,
            fullname,
            shortname: c
                .shortname
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            view_url,
        });
    }

    Ok(courses)
}

fn parse_single_or_array_envelope<T: for<'de> Deserialize<'de>>(
    raw_json: &str,
    index: usize,
) -> Result<AjaxEnvelope<T>, String> {
    let trimmed = raw_json.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err("Resposta vazia do endpoint AJAX do Moodle.".to_string());
    }
    if trimmed.starts_with('<') {
        return Err("O endpoint AJAX do Moodle retornou HTML em vez de JSON.".to_string());
    }
    if trimmed.starts_with('[') {
        let arr: Vec<Value> = serde_json::from_str(trimmed)
            .map_err(|err| format!("Resposta AJAX inválida do Moodle: {err}"))?;
        let val = arr
            .get(index)
            .ok_or_else(|| "Resposta AJAX do Moodle incompleta.".to_string())?;
        serde_json::from_value(val.clone())
            .map_err(|err| format!("Formato inesperado na resposta AJAX do Moodle: {err}"))
    } else {
        serde_json::from_str(trimmed)
            .map_err(|err| format!("Resposta JSON inválida do Moodle: {err}"))
    }
}

/// Fallback HTML: interpreta `/calendar/view.php?view=upcoming` quando o endpoint AJAX não retorna JSON.
pub fn parse_upcoming_calendar_html(
    html: &str,
    base_url: &str,
    reference_local: DateTime<FixedOffset>,
) -> Vec<MoodleActivity> {
    let doc = Html::parse_document(html);
    let Ok(event_sel) = Selector::parse("div.event, [data-type='event'], .calendarwrapper .card")
    else {
        return Vec::new();
    };
    let title_sel = Selector::parse("h3.name, .card-header h3, .card-title").ok();
    let mod_link_sel = Selector::parse("a[href*='/mod/']").ok();
    let course_link_sel = Selector::parse("a[href*='course/view.php']").ok();
    let date_row_sel = Selector::parse(
        ".description-content, .col-11, .dimmed_text, a[href*='calendar/view.php']",
    )
    .ok();

    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();

    for card in doc.select(&event_sel) {
        let raw_title = card
            .value()
            .attr("data-event-title")
            .map(str::to_string)
            .or_else(|| {
                title_sel
                    .as_ref()
                    .and_then(|sel| card.select(sel).next())
                    .map(clean_element_text_excluding_sr)
            })
            .unwrap_or_default();
        let title = clean_moodle_title(&raw_title);
        if title.is_empty() {
            continue;
        }

        let external_url = mod_link_sel
            .as_ref()
            .and_then(|sel| card.select(sel).next())
            .and_then(|a| a.value().attr("href"))
            .and_then(|h| resolve_same_host_https_url(base_url, h));
        let cmid = external_url.as_deref().and_then(extract_cmid_from_url);

        let event_id = card
            .value()
            .attr("data-event-id")
            .and_then(|v| v.parse::<u64>().ok());

        let external_id = if let Some(cid) = cmid {
            format!("cmid:{cid}")
        } else if let Some(eid) = event_id {
            format!("event:{eid}")
        } else {
            continue;
        };
        if !seen_ids.insert(external_id.clone()) {
            continue;
        }

        let (course_id, course_name) = course_link_sel
            .as_ref()
            .and_then(|sel| card.select(sel).next())
            .map(|a| {
                let cid = a
                    .value()
                    .attr("href")
                    .and_then(|h| resolve_same_host_https_url(base_url, h))
                    .and_then(|u| extract_query_u64(&u, "id"));
                let cname = clean_element_text_excluding_sr(a);
                (cid, (!cname.is_empty()).then_some(cname))
            })
            .unwrap_or((None, None));

        let mut due_at = card
            .value()
            .attr("data-event-timestart")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|&ts| ts > 0)
            .and_then(|ts| DateTime::<Utc>::from_timestamp(ts, 0));

        if due_at.is_none() {
            if let Some(sel) = &date_row_sel {
                for el in card.select(sel) {
                    let txt = collapse_spaces(&el.text().collect::<Vec<_>>().join(" "));
                    if let Some(dt) = parse_datetime_inline(&txt, reference_local)
                        .or_else(|| extract_datetime_from_fragment(&txt, reference_local))
                    {
                        due_at = Some(dt);
                        break;
                    }
                }
            }
        }

        let module_type = external_url
            .as_deref()
            .and_then(extract_modtype_from_url)
            .unwrap_or_else(|| "assign".to_string());

        out.push(MoodleActivity {
            external_id,
            cmid,
            external_url,
            title,
            description: None,
            course_id,
            course_name,
            module_type,
            due_at,
            submitted_or_done: false,
            completion_status: MoodleCompletionStatus::Unknown,
            completion_reason: None,
            origin: ActivityOrigin::Timeline,
        });
    }

    out
}

/// Fallback: extrai links de cursos diretamente do HTML de `/my/` ou `/my/courses.php`.
pub fn parse_courses_from_dashboard_html(html: &str, base_url: &str) -> Vec<MoodleCourse> {
    let doc = Html::parse_document(html);
    let Ok(link_sel) = Selector::parse("a[href*='course/view.php']") else {
        return Vec::new();
    };

    let mut courses = Vec::new();
    let mut seen_ids = HashSet::new();

    for el in doc.select(&link_sel) {
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        let Some(full_url) = resolve_same_host_https_url(base_url, href) else {
            continue;
        };
        let Some(course_id) = extract_query_u64(&full_url, "id") else {
            continue;
        };
        if course_id == 0 || !seen_ids.insert(course_id) {
            continue;
        }
        let name = clean_element_text_excluding_sr(el);
        if name.len() < 3 {
            continue;
        }
        courses.push(MoodleCourse {
            id: course_id,
            fullname: name,
            shortname: None,
            view_url: full_url,
        });
    }

    courses
}

/// Faz parsing da página de um curso (`/course/view.php?id=...`) extraindo atividades acionáveis
/// (`assign`, `quiz`, `workshop`, `lesson`, `vpl`, `lti` ou fóruns com prazo explícito).
pub fn parse_course_page_html(
    html: &str,
    course: &MoodleCourse,
    base_url: &str,
    reference_local: DateTime<FixedOffset>,
) -> Vec<MoodleActivity> {
    let doc = Html::parse_document(html);
    let Ok(activity_sel) = Selector::parse("li.activity") else {
        return Vec::new();
    };
    let link_sel = Selector::parse("a.aalink, .activityname a, .activityinstance a").ok();
    let dates_sel = Selector::parse(".activity-dates, [data-region='activity-dates']").ok();
    let alt_content_sel = Selector::parse(".contentafterlink, .activity-altcontent").ok();

    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();

    for li in doc.select(&activity_sel) {
        let classes = li.value().attr("class").unwrap_or("");
        let module_type = extract_modtype_from_classes(classes);

        let link_el = link_sel.as_ref().and_then(|sel| li.select(sel).next());
        let href = link_el.and_then(|a| a.value().attr("href"));
        let external_url = href.and_then(|h| resolve_same_host_https_url(base_url, h));

        let inferred_mod = module_type
            .or_else(|| external_url.as_deref().and_then(extract_modtype_from_url))
            .unwrap_or_else(|| "other".to_string());

        let mut due_at = dates_sel
            .as_ref()
            .and_then(|sel| li.select(sel).next())
            .and_then(|dates_el| extract_due_date_from_block(dates_el, reference_local));

        if due_at.is_none() {
            if let Some(sel) = &alt_content_sel {
                for alt in li.select(sel) {
                    if let Some(dt) =
                        extract_explicit_due_date_from_element(alt, reference_local)
                    {
                        due_at = Some(dt);
                        break;
                    }
                }
            }
        }

        let is_actionable = matches!(
            inferred_mod.as_str(),
            "assign" | "quiz" | "workshop" | "lesson" | "vpl" | "lti"
        ) || (inferred_mod == "forum" && due_at.is_some());

        if !is_actionable {
            continue;
        }

        let cmid = li
            .value()
            .attr("data-id")
            .and_then(|v| v.parse::<u64>().ok())
            .or_else(|| {
                li.value()
                    .attr("id")
                    .and_then(|id| id.strip_prefix("module-"))
                    .and_then(|v| v.parse::<u64>().ok())
            })
            .or_else(|| external_url.as_deref().and_then(extract_cmid_from_url));

        let Some(cid) = cmid else {
            continue;
        };
        let external_id = format!("cmid:{cid}");
        if !seen_ids.insert(external_id.clone()) {
            continue;
        }

        let raw_title = link_el
            .map(clean_element_text_excluding_sr)
            .unwrap_or_default();
        let title = clean_moodle_title(&raw_title);
        if title.is_empty() {
            continue;
        }

        let signals = parse_completion_signals(li);
        let completion_status = signals.to_completion_status();
        let submitted_or_done = completion_status == MoodleCompletionStatus::Completed;

        out.push(MoodleActivity {
            external_id,
            cmid: Some(cid),
            external_url,
            title,
            description: None,
            course_id: Some(course.id),
            course_name: Some(course.fullname.clone()),
            module_type: inferred_mod,
            due_at,
            submitted_or_done,
            completion_status,
            completion_reason: if submitted_or_done {
                Some("Concluída no curso".to_string())
            } else {
                None
            },
            origin: ActivityOrigin::CoursePage,
        });
    }

    out
}

/// Extrai sinais estruturados de conclusão de um elemento `li.activity` ou cabeçalho de atividade,
/// evitando falsos positivos de "Feito: Visualizar" quando uma entrega/tentativa ainda está pendente.
pub fn parse_completion_signals(container: ElementRef<'_>) -> CompletionSignals {
    let mut signals = CompletionSignals::default();

    // 1. Botões manuais (Moodle 4.x) e atributos `data-completion-state`
    if let Ok(sel) = Selector::parse("[data-toggletype], [data-completion-state]") {
        for el in container.select(&sel) {
            if let Some(tt) = el.value().attr("data-toggletype") {
                signals.has_any_signal = true;
                if tt == "manual:undo" {
                    signals.overall_done = true;
                }
            }
            if let Some(state) = el.value().attr("data-completion-state") {
                signals.has_any_signal = true;
                if matches!(state, "1" | "2" | "3") {
                    signals.overall_done = true;
                }
            }
        }
    }

    // 2. Dropdown de conclusão (Moodle 4.3-4.5)
    if let Ok(sel) = Selector::parse(
        ".completion-dropdown button, [data-region='completion-info'] button.dropdown-toggle",
    ) {
        for btn in container.select(&sel) {
            let classes = btn.value().attr("class").unwrap_or("").to_ascii_lowercase();
            let text = collapse_spaces(&btn.text().collect::<Vec<_>>().join(" "));
            let norm = normalize_for_match(&text);
            if classes.contains("btn-success")
                || classes.contains("btn-subtle-success")
                || classes.contains("alert-success")
            {
                signals.has_any_signal = true;
                signals.overall_done = true;
            } else if norm.contains("pendente")
                || norm.contains("a fazer")
                || norm.contains("to do")
            {
                signals.has_any_signal = true;
            }
        }
    }

    // 3. Pílulas / itens individuais de condições automáticas (Moodle 4.x Bootstrap 4 e 5)
    if let Ok(sel) = Selector::parse(
        ".automatic-completion-conditions > *, [data-region='completionrequirements'] > *, .completion-dialog li, .completion-info .badge, [data-region='completion-info'] .badge",
    ) {
        for pill in container.select(&sel) {
            let classes = pill.value().attr("class").unwrap_or("").to_ascii_lowercase();
            let text = collapse_spaces(&pill.text().collect::<Vec<_>>().join(" "));
            let norm = normalize_for_match(&text);
            if norm.is_empty() {
                continue;
            }

            let is_pending = norm.starts_with("pendente")
                || norm.starts_with("a fazer")
                || norm.starts_with("to do")
                || norm.contains("marcar como feito")
                || norm.contains("nao concluido")
                || norm.contains("nao enviado")
                || norm.contains("not completed");

            if is_pending {
                signals.has_any_signal = true;
                if is_student_action_condition_text(&norm) && !is_grade_only_condition_text(&norm) {
                    signals.has_pending_student_action = true;
                }
                continue;
            }

            let has_done_class = classes.contains("alert-success")
                || classes.contains("bg-success")
                || classes.contains("text-bg-success")
                || classes.contains("badge-success")
                || classes.contains("text-success")
                || classes.contains("btn-success")
                || classes.contains("btn-subtle-success");

            let has_done_prefix = norm == "feito"
                || norm.starts_with("feito ")
                || norm == "done"
                || norm.starts_with("done ")
                || norm == "concluido"
                || norm.starts_with("concluido ")
                || norm.starts_with("enviado")
                || norm.starts_with("avaliado");

            if has_done_prefix || has_done_class {
                signals.has_any_signal = true;
                if is_view_only_condition_text(&norm) {
                    signals.only_view_done = true;
                } else if is_action_or_grade_condition_text(&norm) {
                    signals.action_condition_done = true;
                } else {
                    signals.overall_done = true;
                }
            }
        }
    }

    // 4. Ícones clássicos de conclusão (Moodle 3.x / temas antigos)
    if let Ok(sel) =
        Selector::parse("img[src*='completion-'], .autocompletion img, .togglecompletion img")
    {
        for img in container.select(&sel) {
            let src = img.value().attr("src").unwrap_or("").to_ascii_lowercase();
            let alt = img.value().attr("alt").unwrap_or("");
            let title = img.value().attr("title").unwrap_or("");
            let meta_norm = normalize_for_match(&format!("{alt} {title}"));

            if src.contains("completion-auto-y")
                || src.contains("completion-auto-pass")
                || src.contains("completion-auto-fail")
                || src.contains("completion-manual-y")
            {
                signals.has_any_signal = true;
                signals.overall_done = true;
            } else if src.contains("completion-auto-n") || src.contains("completion-manual-n") {
                signals.has_any_signal = true;
            } else if !meta_norm.is_empty() {
                let is_neg = meta_norm.contains("nao concluido")
                    || meta_norm.contains("not completed")
                    || meta_norm.contains("marcar como concluido")
                    || meta_norm.contains("mark as complete");
                if is_neg {
                    signals.has_any_signal = true;
                } else if meta_norm.contains("concluido") || meta_norm.contains("completed") {
                    signals.has_any_signal = true;
                    signals.overall_done = true;
                }
            }
        }
    }

    signals
}

fn is_student_action_condition_text(norm: &str) -> bool {
    norm.contains("envio")
        || norm.contains("enviar")
        || norm.contains("submet")
        || norm.contains("tentativa")
        || norm.contains("responder")
        || norm.contains("concluir")
        || norm.contains("submit")
        || norm.contains("attempt")
        || norm.contains("post")
        || norm.contains("reply")
}

fn is_grade_only_condition_text(norm: &str) -> bool {
    (norm.contains("receber uma nota")
        || norm.contains("receber nota")
        || norm.contains("receive a grade")
        || norm.contains("nota de aprovacao")
        || norm.contains("passing grade"))
        && !norm.contains("envio")
        && !norm.contains("enviar")
        && !norm.contains("tentativa")
        && !norm.contains("submit")
        && !norm.contains("attempt")
}

fn is_action_or_grade_condition_text(norm: &str) -> bool {
    is_student_action_condition_text(norm)
        || norm.contains("nota")
        || norm.contains("avaliac")
        || norm.contains("grade")
        || norm.contains("pass")
}

fn is_view_only_condition_text(norm: &str) -> bool {
    (norm.contains("visualizar") || norm.contains("ver") || norm.contains("view"))
        && !is_action_or_grade_condition_text(norm)
}

/// Dispatcher unificado para qualquer página de atividade `/mod/<type>/view.php?id=...`.
pub fn parse_activity_detail_html(
    html: &str,
    module_type: &str,
    reference_local: DateTime<FixedOffset>,
) -> ActivityDetail {
    match module_type.trim().to_ascii_lowercase().as_str() {
        "assign" => parse_assign_detail_html(html, reference_local),
        "quiz" => parse_quiz_detail_html(html, reference_local),
        "workshop" => parse_workshop_detail_html(html, reference_local),
        "vpl" => parse_vpl_detail_html(html, reference_local),
        "lesson" => parse_lesson_detail_html(html, reference_local),
        _ => parse_generic_detail_html(html, reference_local),
    }
}

/// Extrai enunciado formatado, data de vencimento e status real de envio de `/mod/assign/view.php?id=...`.
pub fn parse_assign_detail_html(
    html: &str,
    reference_local: DateTime<FixedOffset>,
) -> ActivityDetail {
    let doc = Html::parse_document(html);
    let description = extract_activity_description(&doc);
    let mut due_at = extract_activity_header_due_date(&doc, reference_local);
    let mut cutoff_fallback: Option<DateTime<Utc>> = None;

    let mut completed_reason: Option<String> = None;
    let mut saw_explicit_pending = false;

    // 1. Classes CSS independentes de idioma usadas pelo mod_assign (Moodle 3.x e 4.x)
    if let Ok(sel) = Selector::parse(
        "td.submissionstatussubmitted, td.submissiongraded, td.earlysubmission, td.latesubmission",
    ) {
        if let Some(el) = doc.select(&sel).next() {
            let cls = el.value().attr("class").unwrap_or("").to_ascii_lowercase();
            let reason = if cls.contains("submissiongraded") {
                "Avaliada no Moodle"
            } else {
                "Enviada para avaliação"
            };
            completed_reason = Some(reason.to_string());
        }
    }
    if let Ok(sel) = Selector::parse("td.submissionstatusdraft") {
        if doc.select(&sel).next().is_some() {
            saw_explicit_pending = true;
        }
    }

    // 2. Tabela de status de envio (pares th + td)
    if let Ok(tr_sel) = Selector::parse(".submissionstatustable tr, table.generaltable tr") {
        let th_sel = Selector::parse("th").ok();
        let td_sel = Selector::parse("td").ok();

        for tr in doc.select(&tr_sel) {
            let th_text = th_sel
                .as_ref()
                .and_then(|s| tr.select(s).next())
                .map(|el| collapse_spaces(&el.text().collect::<Vec<_>>().join(" ")))
                .unwrap_or_default();
            let td_text = td_sel
                .as_ref()
                .map(|s| {
                    tr.select(s)
                        .map(|el| collapse_spaces(&el.text().collect::<Vec<_>>().join(" ")))
                        .filter(|t| !t.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let full_row = collapse_spaces(&tr.text().collect::<Vec<_>>().join(" "));

            let th_norm = normalize_for_match(&th_text);
            let td_norm = normalize_for_match(&td_text);
            let row_norm = normalize_for_match(&full_row);

            if th_norm.contains("status de envio")
                || th_norm.contains("submission status")
                || (th_norm.is_empty() && row_norm.contains("status de envio"))
            {
                let target = if !td_norm.is_empty() { &td_norm } else { &row_norm };
                let is_neg = target.contains("nao enviado")
                    || target.contains("nenhuma tentativa")
                    || target.contains("rascunho")
                    || target.contains("draft")
                    || target.contains("no attempt")
                    || target.contains("nothing has been submitted");
                if is_neg {
                    saw_explicit_pending = true;
                } else if target.contains("enviado para avaliacao")
                    || target.contains("submitted for grading")
                    || target.contains("enviado")
                    || target.contains("submetido")
                {
                    completed_reason.get_or_insert_with(|| "Enviada para avaliação".to_string());
                }
            } else if th_norm.contains("status da avaliacao")
                || th_norm.contains("grading status")
            {
                let is_neg = td_norm.contains("nao avaliado") || td_norm.contains("not graded");
                if !is_neg && (td_norm.contains("avaliado") || td_norm.contains("graded")) {
                    completed_reason.get_or_insert_with(|| "Avaliada no Moodle".to_string());
                }
            } else if th_norm.contains("tempo restante") || th_norm.contains("time remaining") {
                if td_norm.contains("a tarefa foi enviada")
                    || td_norm.contains("assignment was submitted")
                {
                    completed_reason.get_or_insert_with(|| "Enviada no Moodle".to_string());
                }
            }

            // Datas na tabela (prioriza Data de entrega/Vencimento; usa Data limite apenas como fallback)
            let is_primary_due_row = th_norm.contains("data de entrega")
                || th_norm.contains("vencimento")
                || th_norm.contains("due date")
                || th_norm == "prazo";
            let is_cutoff_row =
                th_norm.contains("data limite") || th_norm.contains("cut off date");

            if due_at.is_none() && (is_primary_due_row || is_cutoff_row) {
                let candidate_text = if !td_text.is_empty() {
                    td_text.as_str()
                } else {
                    full_row.as_str()
                };
                if let Some(dt) = parse_datetime_inline(candidate_text, reference_local)
                    .or_else(|| extract_datetime_from_fragment(candidate_text, reference_local))
                {
                    if is_primary_due_row {
                        due_at = Some(dt);
                    } else if cutoff_fallback.is_none() {
                        cutoff_fallback = Some(dt);
                    }
                }
            }
        }
    }

    // 3. Bloco de feedback/nota (caso o professor tenha lançado nota offline sem envio de arquivo)
    if completed_reason.is_none() {
        if let Ok(sel) = Selector::parse(".feedback table.generaltable tr, .feedbacktable tr") {
            let th_sel = Selector::parse("th").ok();
            let td_sel = Selector::parse("td").ok();
            for tr in doc.select(&sel) {
                let th_norm = th_sel
                    .as_ref()
                    .and_then(|s| tr.select(s).next())
                    .map(|el| normalize_for_match(&el.text().collect::<Vec<_>>().join(" ")))
                    .unwrap_or_default();
                let td_text = td_sel
                    .as_ref()
                    .and_then(|s| tr.select(s).next())
                    .map(|el| collapse_spaces(&el.text().collect::<Vec<_>>().join(" ")))
                    .unwrap_or_default();
                if (th_norm == "nota" || th_norm == "grade")
                    && td_text.chars().any(|c| c.is_ascii_digit())
                {
                    completed_reason = Some("Avaliada no Moodle".to_string());
                    break;
                }
            }
        }
    }

    // 4. Cabeçalho de conclusão da atividade (Moodle 4.x)
    let header_status = extract_header_completion_status(&doc);
    if completed_reason.is_none() && header_status == MoodleCompletionStatus::Completed {
        completed_reason = Some("Concluída no Moodle".to_string());
    }

    if due_at.is_none() {
        due_at = cutoff_fallback;
    }

    let (submitted, completion_status) = if completed_reason.is_some() {
        (true, MoodleCompletionStatus::Completed)
    } else if saw_explicit_pending || header_status == MoodleCompletionStatus::Pending {
        (false, MoodleCompletionStatus::Pending)
    } else {
        (false, MoodleCompletionStatus::Unknown)
    };

    ActivityDetail {
        description,
        due_at,
        submitted,
        completion_status,
        completion_reason: completed_reason,
    }
}

/// Extrai prazo de fechamento e status real de tentativas de `/mod/quiz/view.php?id=...`.
pub fn parse_quiz_detail_html(
    html: &str,
    reference_local: DateTime<FixedOffset>,
) -> ActivityDetail {
    let doc = Html::parse_document(html);
    let description = extract_activity_description(&doc);
    let mut due_at = extract_activity_header_due_date(&doc, reference_local);

    let mut has_quiz_page_markers = false;

    // 1. Datas em `.quizinfo` (ex.: "Este questionário será fechado em sexta-feira, 18 dez. 2026, 23:59.")
    if let Ok(sel) = Selector::parse(".quizinfo p, .box.quizinfo p, .quizinfo div") {
        for el in doc.select(&sel) {
            has_quiz_page_markers = true;
            if due_at.is_some() {
                continue;
            }
            let text = collapse_spaces(&el.text().collect::<Vec<_>>().join(" "));
            let norm = normalize_for_match(&text);
            let is_closing = norm.contains("fecha")
                || norm.contains("fechado")
                || norm.contains("fechou")
                || norm.contains("encerramento")
                || norm.contains("encerra")
                || norm.contains("closes")
                || norm.contains("closed");
            let is_opening = norm.contains("abre")
                || norm.contains("aberto")
                || norm.contains("abriu")
                || norm.contains("opens")
                || norm.contains("opened");
            if is_closing && !is_opening {
                if let Some(dt) = extract_datetime_from_fragment(&text, reference_local) {
                    due_at = Some(dt);
                }
            }
        }
    }

    // 2. Tabela de resumo de tentativas (`table.quizattemptsummary`)
    let mut has_finished_attempt = false;
    let mut has_in_progress_attempt = false;
    if let Ok(sel) =
        Selector::parse("table.quizattemptsummary tbody tr, table.generaltable.quizattemptsummary tr")
    {
        for tr in doc.select(&sel) {
            has_quiz_page_markers = true;
            let row_text = collapse_spaces(&tr.text().collect::<Vec<_>>().join(" "));
            let norm = normalize_for_match(&row_text);
            if norm.is_empty() || norm.starts_with("tentativa estado") || norm.starts_with("attempt state")
            {
                continue;
            }
            if norm.contains("em andamento") || norm.contains("in progress") {
                has_in_progress_attempt = true;
            } else if !norm.contains("nunca enviada")
                && !norm.contains("never submitted")
                && (norm.contains("finalizada")
                    || norm.contains("finalizado")
                    || norm.contains("terminada")
                    || norm.contains("finished")
                    || norm.contains("enviada"))
            {
                has_finished_attempt = true;
            }
        }
    }

    // 3. Nota final exibida no feedback do questionário
    let mut has_final_grade = false;
    if let Ok(sel) = Selector::parse("#feedback, .quizgradefeedback, .quizinfo, #region-main h3") {
        for el in doc.select(&sel) {
            let text = collapse_spaces(&el.text().collect::<Vec<_>>().join(" "));
            let norm = normalize_for_match(&text);
            if (norm.contains("sua nota final")
                || norm.contains("your final grade")
                || norm.contains("nota mais alta")
                || norm.contains("highest grade"))
                && text.chars().any(|c| c.is_ascii_digit())
            {
                has_final_grade = true;
                break;
            }
        }
    }

    if let Ok(sel) = Selector::parse(".quizattempt, .quizstartbuttondiv") {
        if doc.select(&sel).next().is_some() {
            has_quiz_page_markers = true;
        }
    }

    let header_status = extract_header_completion_status(&doc);

    let (submitted, completion_status, completion_reason) =
        if (has_finished_attempt && !has_in_progress_attempt) || has_final_grade {
            (
                true,
                MoodleCompletionStatus::Completed,
                Some(if has_finished_attempt {
                    "Tentativa finalizada".to_string()
                } else {
                    "Questionário avaliado".to_string()
                }),
            )
        } else if header_status == MoodleCompletionStatus::Completed && !has_in_progress_attempt {
            (
                true,
                MoodleCompletionStatus::Completed,
                Some("Concluída no Moodle".to_string()),
            )
        } else if has_in_progress_attempt {
            (
                false,
                MoodleCompletionStatus::Pending,
                Some("Tentativa em andamento".to_string()),
            )
        } else if has_quiz_page_markers || header_status == MoodleCompletionStatus::Pending {
            (false, MoodleCompletionStatus::Pending, None)
        } else {
            (false, MoodleCompletionStatus::Unknown, None)
        };

    ActivityDetail {
        description,
        due_at,
        submitted,
        completion_status,
        completion_reason,
    }
}

/// Extrai prazo e status de envio de `/mod/workshop/view.php?id=...`.
pub fn parse_workshop_detail_html(
    html: &str,
    reference_local: DateTime<FixedOffset>,
) -> ActivityDetail {
    let doc = Html::parse_document(html);
    let description = extract_activity_description(&doc);
    let mut due_at = extract_activity_header_due_date(&doc, reference_local);
    let mut completed_reason: Option<String> = None;
    let mut has_markers = false;

    if let Ok(sel) = Selector::parse(".userplan li, .userplan .task") {
        for el in doc.select(&sel) {
            has_markers = true;
            let text = collapse_spaces(&el.text().collect::<Vec<_>>().join(" "));
            let norm = normalize_for_match(&text);
            let classes = el.value().attr("class").unwrap_or("").to_ascii_lowercase();

            if due_at.is_none()
                && (norm.contains("prazo de envio")
                    || norm.contains("fim dos envios")
                    || norm.contains("submissions deadline")
                    || norm.contains("prazo de avaliacao"))
            {
                if let Some(dt) = extract_datetime_from_fragment(&text, reference_local) {
                    due_at = Some(dt);
                }
            }

            if classes.contains("completed")
                && (norm.contains("envio")
                    || norm.contains("enviar")
                    || norm.contains("submit")
                    || norm.contains("submission"))
            {
                completed_reason = Some("Envio de laboratório concluído".to_string());
            }
        }
    }

    if completed_reason.is_none() {
        if let Ok(sel) = Selector::parse(".submission-full, .ownsubmission") {
            if doc.select(&sel).next().is_some() {
                completed_reason = Some("Envio registrado".to_string());
            }
        }
    }

    let header_status = extract_header_completion_status(&doc);
    if completed_reason.is_none() && header_status == MoodleCompletionStatus::Completed {
        completed_reason = Some("Concluída no Moodle".to_string());
    }

    let (submitted, completion_status) = if completed_reason.is_some() {
        (true, MoodleCompletionStatus::Completed)
    } else if has_markers || header_status == MoodleCompletionStatus::Pending {
        (false, MoodleCompletionStatus::Pending)
    } else {
        (false, MoodleCompletionStatus::Unknown)
    };

    ActivityDetail {
        description,
        due_at,
        submitted,
        completion_status,
        completion_reason: completed_reason,
    }
}

/// Extrai prazo e status de submissão de `/mod/vpl/view.php?id=...`.
pub fn parse_vpl_detail_html(
    html: &str,
    reference_local: DateTime<FixedOffset>,
) -> ActivityDetail {
    let doc = Html::parse_document(html);
    let description = extract_activity_description(&doc);
    let mut due_at = extract_activity_header_due_date(&doc, reference_local);
    let mut completed_reason: Option<String> = None;
    let mut has_markers = false;

    if let Ok(sel) = Selector::parse("#region-main p, #region-main div, #region-main tr, .vpl_info")
    {
        for el in doc.select(&sel) {
            let text = collapse_spaces(&el.text().collect::<Vec<_>>().join(" "));
            if text.is_empty() || text.len() > 320 {
                continue;
            }
            let norm = normalize_for_match(&text);

            if due_at.is_none()
                && (norm.contains("disponivel ate")
                    || norm.contains("data de entrega")
                    || norm.contains("vencimento")
                    || norm.contains("due date")
                    || norm.contains("available until"))
            {
                has_markers = true;
                if let Some(dt) = extract_due_date_from_line(&text, reference_local) {
                    due_at = Some(dt);
                }
            }

            let is_neg = norm.contains("nao enviado")
                || norm.contains("nenhum envio")
                || norm.contains("no submission")
                || norm.contains("not submitted");
            if is_neg {
                has_markers = true;
            } else if norm.contains("submetido em")
                || norm.contains("enviado em")
                || norm.contains("submitted on")
                || norm.contains("ultimo envio")
            {
                completed_reason.get_or_insert_with(|| "Enviada no VPL".to_string());
            } else if (norm.starts_with("nota ") || norm.starts_with("grade "))
                && !norm.contains("nao avaliado")
                && !norm.contains("not graded")
                && text.chars().any(|c| c.is_ascii_digit())
            {
                completed_reason.get_or_insert_with(|| "Avaliada no VPL".to_string());
            }
        }
    }

    let header_status = extract_header_completion_status(&doc);
    if completed_reason.is_none() && header_status == MoodleCompletionStatus::Completed {
        completed_reason = Some("Concluída no Moodle".to_string());
    }

    let (submitted, completion_status) = if completed_reason.is_some() {
        (true, MoodleCompletionStatus::Completed)
    } else if has_markers || header_status == MoodleCompletionStatus::Pending {
        (false, MoodleCompletionStatus::Pending)
    } else {
        (false, MoodleCompletionStatus::Unknown)
    };

    ActivityDetail {
        description,
        due_at,
        submitted,
        completion_status,
        completion_reason: completed_reason,
    }
}

/// Extrai prazo e status de conclusão de `/mod/lesson/view.php?id=...`.
pub fn parse_lesson_detail_html(
    html: &str,
    reference_local: DateTime<FixedOffset>,
) -> ActivityDetail {
    let doc = Html::parse_document(html);
    let description = extract_activity_description(&doc);
    let mut due_at = extract_activity_header_due_date(&doc, reference_local);
    let mut completed_reason: Option<String> = None;

    if let Ok(sel) = Selector::parse("#region-main p, #region-main div, .box") {
        for el in doc.select(&sel) {
            let text = collapse_spaces(&el.text().collect::<Vec<_>>().join(" "));
            if text.is_empty() || text.len() > 360 {
                continue;
            }
            let norm = normalize_for_match(&text);
            if due_at.is_none()
                && (norm.contains("fechamento")
                    || norm.contains("prazo")
                    || norm.contains("deadline")
                    || norm.contains("closes"))
            {
                if let Some(dt) = extract_due_date_from_line(&text, reference_local) {
                    due_at = Some(dt);
                }
            }
            if norm.contains("voce concluiu esta licao")
                || norm.contains("you have completed this lesson")
                || norm.contains("end of lesson reached")
                || norm.contains("sua nota e")
            {
                completed_reason = Some("Lição concluída".to_string());
            }
        }
    }

    let header_status = extract_header_completion_status(&doc);
    if completed_reason.is_none() && header_status == MoodleCompletionStatus::Completed {
        completed_reason = Some("Concluída no Moodle".to_string());
    }

    let (submitted, completion_status) = if completed_reason.is_some() {
        (true, MoodleCompletionStatus::Completed)
    } else if header_status == MoodleCompletionStatus::Pending {
        (false, MoodleCompletionStatus::Pending)
    } else {
        (false, MoodleCompletionStatus::Unknown)
    };

    ActivityDetail {
        description,
        due_at,
        submitted,
        completion_status,
        completion_reason: completed_reason,
    }
}

fn parse_generic_detail_html(
    html: &str,
    reference_local: DateTime<FixedOffset>,
) -> ActivityDetail {
    let doc = Html::parse_document(html);
    let description = extract_activity_description(&doc);
    let due_at = extract_activity_header_due_date(&doc, reference_local);
    let completion_status = extract_header_completion_status(&doc);
    let submitted = completion_status == MoodleCompletionStatus::Completed;
    let completion_reason = if submitted {
        Some("Concluída no Moodle".to_string())
    } else {
        None
    };

    ActivityDetail {
        description,
        due_at,
        submitted,
        completion_status,
        completion_reason,
    }
}

fn extract_activity_description(doc: &Html) -> Option<String> {
    for sel_str in [
        ".activity-description",
        "#intro",
        "[data-region='activity-description']",
    ] {
        if let Ok(sel) = Selector::parse(sel_str) {
            if let Some(el) = doc.select(&sel).next() {
                let text = format_html_element_as_structured_text(el);
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    None
}

fn extract_activity_header_due_date(
    doc: &Html,
    reference_local: DateTime<FixedOffset>,
) -> Option<DateTime<Utc>> {
    Selector::parse(".activity-dates, [data-region='activity-dates']")
        .ok()
        .and_then(|sel| doc.select(&sel).next())
        .and_then(|el| extract_due_date_from_block(el, reference_local))
}

fn extract_header_completion_status(doc: &Html) -> MoodleCompletionStatus {
    for sel_str in [
        ".activity-header",
        "[data-region='activity-information']",
        ".completion-info",
    ] {
        if let Ok(sel) = Selector::parse(sel_str) {
            if let Some(el) = doc.select(&sel).next() {
                let status = parse_completion_signals(el).to_completion_status();
                if status != MoodleCompletionStatus::Unknown {
                    return status;
                }
            }
        }
    }
    MoodleCompletionStatus::Unknown
}

/// Mescla atividades do Painel, calendário mensal, páginas de cursos, estado AJAX dos módulos
/// e semeia tarefas Moodle pendentes já salvas no banco que ainda não apareceram na coleta.
pub fn merge_and_seed_activities(
    timeline_items: Vec<MoodleActivity>,
    calendar_items: Vec<MoodleActivity>,
    course_items: Vec<MoodleActivity>,
    course_states: &HashMap<u64, CourseModuleState>,
    existing_tasks: &[Task],
    subjects: &[Subject],
    base_url: &str,
) -> Vec<MoodleActivity> {
    let mut merged: Vec<MoodleActivity> = Vec::new();
    let mut index_by_ext_id: HashMap<String, usize> = HashMap::new();

    for item in timeline_items
        .into_iter()
        .chain(calendar_items.into_iter())
        .chain(course_items.into_iter())
    {
        if let Some(&idx) = index_by_ext_id.get(&item.external_id) {
            let cur = &mut merged[idx];
            cur.origin = merge_origins(cur.origin, item.origin);
            if cur.due_at.is_none() && item.due_at.is_some() {
                cur.due_at = item.due_at;
            }
            if cur.external_url.is_none() && item.external_url.is_some() {
                cur.external_url = item.external_url;
            }
            if cur.cmid.is_none() && item.cmid.is_some() {
                cur.cmid = item.cmid;
            }
            if cur.course_id.is_none() && item.course_id.is_some() {
                cur.course_id = item.course_id;
            }
            if cur.course_name.is_none() && item.course_name.is_some() {
                cur.course_name = item.course_name;
            }
            if cur.description.is_none() && item.description.is_some() {
                cur.description = item.description;
            }
            if cur.module_type == "other" && item.module_type != "other" {
                cur.module_type = item.module_type;
            }
            merge_completion_into(
                cur,
                item.completion_status,
                item.submitted_or_done,
                item.completion_reason,
            );
        } else {
            let idx = merged.len();
            index_by_ext_id.insert(item.external_id.clone(), idx);
            merged.push(item);
        }
    }

    // Aplica estado de conclusão do AJAX `core_course_get_state` (Moodle 4.x)
    for act in &mut merged {
        if let Some(cid) = act.cmid {
            if let Some(state) = course_states.get(&cid) {
                apply_course_state_to_activity(act, *state);
            }
        }
    }

    // Semeia tarefas Moodle pendentes já salvas no banco que não apareceram na coleta acima
    let existing_seeded =
        seed_pending_existing_tasks(existing_tasks, subjects, base_url, &[]);
    for seeded in existing_seeded {
        let already_present = index_by_ext_id.contains_key(&seeded.external_id)
            || merged.iter().any(|m| {
                let m_subj = m
                    .course_name
                    .as_deref()
                    .and_then(|c| match_subject(c, subjects));
                let s_subj = seeded
                    .course_name
                    .as_deref()
                    .and_then(|c| match_subject(c, subjects));
                normalize_for_match(&m.title) == normalize_for_match(&seeded.title)
                    && match (m_subj, s_subj) {
                        (Some(a), Some(b)) => a == b,
                        _ => true,
                    }
            });
        if !already_present {
            let idx = merged.len();
            index_by_ext_id.insert(seeded.external_id.clone(), idx);
            merged.push(seeded);
        }
    }

    merged
}

/// Constrói a lista de `MoodleActivity` a partir das tarefas Moodle ainda pendentes no banco,
/// validando que `external_url` permanece no mesmo host HTTPS e enriquecendo com datas do calendário.
pub fn seed_pending_existing_tasks(
    existing_tasks: &[Task],
    subjects: &[Subject],
    base_url: &str,
    calendar_items: &[MoodleActivity],
) -> Vec<MoodleActivity> {
    let mut cal_by_ext: HashMap<&str, &MoodleActivity> = HashMap::new();
    for item in calendar_items {
        cal_by_ext.insert(item.external_id.as_str(), item);
    }

    let subject_name_by_id: HashMap<Uuid, String> = subjects
        .iter()
        .map(|s| (s.id, s.name.clone()))
        .collect();

    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();

    for task in existing_tasks {
        if task.status == TaskStatus::Done {
            continue;
        }
        let safe_url = task
            .external_url
            .as_deref()
            .and_then(|u| resolve_same_host_https_url(base_url, u));
        let is_moodle_task = task.external_source.as_deref() == Some("moodle")
            || safe_url
                .as_deref()
                .is_some_and(|u| u.contains("/mod/"));
        if !is_moodle_task {
            continue;
        }
        let Some(url) = safe_url else {
            continue;
        };
        if !url.contains("/mod/") {
            continue;
        }

        let cmid = extract_cmid_from_url(&url);
        let external_id = task
            .external_id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| cmid.map(|id| format!("cmid:{id}")))
            .unwrap_or_else(|| format!("task:{}", task.id));

        if !seen_ids.insert(external_id.clone()) {
            continue;
        }

        let module_type = extract_modtype_from_url(&url).unwrap_or_else(|| "assign".to_string());
        let course_name = task
            .subject_id
            .and_then(|sid| subject_name_by_id.get(&sid).cloned());

        let mut due_at = task.due_at;
        let mut description = task.description.clone();
        if let Some(cal) = cal_by_ext.get(external_id.as_str()) {
            if due_at.is_none() && cal.due_at.is_some() {
                due_at = cal.due_at;
            }
            if description.is_none() && cal.description.is_some() {
                description = cal.description.clone();
            }
        }

        out.push(MoodleActivity {
            external_id,
            cmid,
            external_url: Some(url),
            title: task.title.clone(),
            description,
            course_id: None,
            course_name,
            module_type,
            due_at,
            submitted_or_done: false,
            completion_status: MoodleCompletionStatus::Unknown,
            completion_reason: None,
            origin: ActivityOrigin::ExistingDb,
        });
    }

    out
}

fn merge_origins(a: ActivityOrigin, b: ActivityOrigin) -> ActivityOrigin {
    use ActivityOrigin::*;
    match (a, b) {
        (Both, _) | (_, Both) => Both,
        (Timeline, CoursePage) | (CoursePage, Timeline) => Both,
        (Timeline, Calendar) | (Calendar, Timeline) => Timeline,
        (CoursePage, Calendar) | (Calendar, CoursePage) => CoursePage,
        (ExistingDb, other) | (other, ExistingDb) => other,
        (same, _) => same,
    }
}

fn merge_completion_into(
    target: &mut MoodleActivity,
    incoming_status: MoodleCompletionStatus,
    incoming_submitted: bool,
    incoming_reason: Option<String>,
) {
    let effective = if incoming_submitted {
        MoodleCompletionStatus::Completed
    } else {
        incoming_status
    };
    match (target.completion_status, effective) {
        (_, MoodleCompletionStatus::Completed) => {
            target.completion_status = MoodleCompletionStatus::Completed;
            target.submitted_or_done = true;
            if incoming_reason.is_some() {
                target.completion_reason = incoming_reason;
            }
        }
        (MoodleCompletionStatus::Unknown, MoodleCompletionStatus::Pending) => {
            target.completion_status = MoodleCompletionStatus::Pending;
            if target.completion_reason.is_none() {
                target.completion_reason = incoming_reason;
            }
        }
        _ => {}
    }
}

fn apply_course_state_to_activity(act: &mut MoodleActivity, state: CourseModuleState) {
    if !state.has_completion {
        return;
    }
    let ajax_complete =
        state.is_overall_complete == Some(true) || matches!(state.completion_state, 1 | 2 | 3);
    if ajax_complete && act.completion_status != MoodleCompletionStatus::Pending {
        act.completion_status = MoodleCompletionStatus::Completed;
        act.submitted_or_done = true;
        act.completion_reason
            .get_or_insert_with(|| "Concluída no Moodle".to_string());
    } else if !ajax_complete && act.completion_status == MoodleCompletionStatus::Unknown {
        act.completion_status = MoodleCompletionStatus::Pending;
    }
}

/// Seleciona até `max_fetches` índices de atividades que precisam de consulta à página de detalhes,
/// priorizando:
/// 0) Atividades pendentes sem `due_at` (resolve o caso das tarefas sem prazo primeiro)
/// 1) Tarefas pendentes já salvas no banco ainda sem conclusão confirmada
/// 2) Atividades novas (`assign`, `quiz`, `workshop`, `vpl`, `lesson`) ainda não concluídas
/// 3) Atividades sem enunciado (quando `fetch_new_descriptions` está ativo)
pub fn select_activities_for_detail_fetch(
    activities: &[MoodleActivity],
    existing_tasks: &[Task],
    subjects: &[Subject],
    now_utc: DateTime<Utc>,
    fetch_new_descriptions: bool,
    max_fetches: usize,
) -> Vec<usize> {
    if max_fetches == 0 {
        return Vec::new();
    }
    let stale_cutoff = now_utc - Duration::days(STALE_ACTIVITY_DAYS);
    let mut candidates: Vec<(u8, bool, Option<DateTime<Utc>>, usize)> = Vec::new();

    for (idx, act) in activities.iter().enumerate() {
        let Some(url) = act.external_url.as_deref() else {
            continue;
        };
        if !is_supported_detail_url(url) {
            continue;
        }
        let is_stale = !matches!(act.origin, ActivityOrigin::Timeline | ActivityOrigin::Both)
            && act.due_at.is_some_and(|dt| dt < stale_cutoff);
        if is_stale {
            continue;
        }

        let matched_subject_id = act
            .course_name
            .as_deref()
            .and_then(|c| match_subject(c, subjects));
        let existing = find_existing_task(act, matched_subject_id, existing_tasks);
        let is_existing_pending = existing.is_some_and(|t| t.status != TaskStatus::Done);
        let is_completed = act.completion_status == MoodleCompletionStatus::Completed;

        // Pula quando já temos prazo + conclusão confirmada + enunciado (ou enunciado desativado).
        if act.due_at.is_some()
            && is_completed
            && (!fetch_new_descriptions || act.description.is_some())
        {
            continue;
        }

        let tier = if act.due_at.is_none() && !is_completed {
            0u8
        } else if is_existing_pending && !is_completed {
            1u8
        } else if existing.is_none()
            && !is_completed
            && matches!(
                act.module_type.as_str(),
                "assign" | "quiz" | "workshop" | "vpl" | "lesson"
            )
        {
            2u8
        } else if fetch_new_descriptions && act.description.is_none() {
            3u8
        } else {
            continue;
        };

        candidates.push((tier, !is_existing_pending, act.due_at, idx));
    }

    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| match (a.2, b.2) {
                (None, Some(_)) => std::cmp::Ordering::Less,
                (Some(_), None) => std::cmp::Ordering::Greater,
                (Some(da), Some(db)) => da.cmp(&db),
                (None, None) => a.3.cmp(&b.3),
            })
            .then_with(|| a.3.cmp(&b.3))
    });

    candidates
        .into_iter()
        .take(max_fetches)
        .map(|(_, _, _, idx)| idx)
        .collect()
}

fn is_supported_detail_url(url: &str) -> bool {
    url.contains("/mod/assign/view.php")
        || url.contains("/mod/quiz/view.php")
        || url.contains("/mod/workshop/view.php")
        || url.contains("/mod/vpl/view.php")
        || url.contains("/mod/lesson/view.php")
        || url.contains("/mod/lti/view.php")
        || url.contains("/mod/forum/view.php")
}

/// Aplica o resultado real de `/mod/<type>/view.php` diretamente sobre a `MoodleActivity`
/// antes da reconciliação única no final do pipeline.
pub fn apply_activity_detail_to_activity(act: &mut MoodleActivity, detail: ActivityDetail) {
    if act.description.is_none() && detail.description.is_some() {
        act.description = detail.description;
    }
    if let Some(detail_due) = detail.due_at {
        if act.due_at.is_none()
            || matches!(
                act.origin,
                ActivityOrigin::ExistingDb | ActivityOrigin::CoursePage
            )
        {
            act.due_at = Some(detail_due);
        }
    }
    merge_completion_into(
        act,
        detail.completion_status,
        detail.submitted,
        detail.completion_reason,
    );
}

/// Aplica `ActivityDetail` sobre um `SyncedMoodleItem` já reconciliado, reavaliando `is_stale_past`
/// e promovendo `Unchanged` -> `Updated` sempre que houver diferença real frente a `existing_task`.
#[cfg(test)]
pub fn apply_activity_detail(
    item: &mut SyncedMoodleItem,
    detail: ActivityDetail,
    existing_task: Option<&Task>,
    reference_local: DateTime<FixedOffset>,
) {
    if item.description.is_none() && detail.description.is_some() {
        item.description = detail.description;
    }
    if let Some(detail_due) = detail.due_at {
        if item.due_at.is_none()
            || matches!(
                item.origin,
                ActivityOrigin::ExistingDb | ActivityOrigin::CoursePage
            )
        {
            item.due_at = Some(detail_due);
        }
    }

    if detail.submitted || detail.completion_status == MoodleCompletionStatus::Completed {
        item.completion_status = MoodleCompletionStatus::Completed;
        item.submitted_in_moodle = true;
        if detail.completion_reason.is_some() {
            item.completion_reason = detail.completion_reason;
        }
    } else if item.completion_status == MoodleCompletionStatus::Unknown
        && detail.completion_status == MoodleCompletionStatus::Pending
    {
        item.completion_status = MoodleCompletionStatus::Pending;
        if item.completion_reason.is_none() {
            item.completion_reason = detail.completion_reason;
        }
    }

    let stale_cutoff = reference_local.with_timezone(&Utc) - Duration::days(STALE_ACTIVITY_DAYS);
    item.is_stale_past = !matches!(item.origin, ActivityOrigin::Timeline | ActivityOrigin::Both)
        && item.due_at.is_some_and(|dt| dt < stale_cutoff);

    if item.submitted_in_moodle || item.is_stale_past {
        item.status = TaskStatus::Done;
    }

    if let Some(ex) = existing_task {
        let changes = compute_diff_changes(
            ex,
            &item.title,
            item.due_at,
            item.completion_status == MoodleCompletionStatus::Completed,
            item.is_stale_past,
            item.description.as_deref(),
            item.external_url.as_deref(),
            item.matched_subject_id,
            item.origin,
            reference_local,
        );
        if changes.is_empty() {
            item.state = SyncItemState::Unchanged {
                existing_task_id: ex.id,
            };
        } else {
            item.state = SyncItemState::Updated {
                existing_task_id: ex.id,
                changes,
            };
        }
    }
}

/// Reconcilia uma lista já mesclada e enriquecida de atividades contra disciplinas e tarefas do banco.
pub fn reconcile_enriched_activities(
    activities: Vec<MoodleActivity>,
    subjects: &[Subject],
    existing_tasks: &[Task],
    reference_local: DateTime<FixedOffset>,
) -> Vec<SyncedMoodleItem> {
    let now_utc = reference_local.with_timezone(&Utc);
    let stale_cutoff = now_utc - Duration::days(STALE_ACTIVITY_DAYS);

    let mut result = Vec::with_capacity(activities.len());
    for act in activities {
        let matched_subject_id = act
            .course_name
            .as_deref()
            .and_then(|c| match_subject(c, subjects));
        let kind = infer_task_kind(&act.title, Some(&act.module_type));
        let effort = default_effort_for_kind(kind);

        let is_stale_past = !matches!(act.origin, ActivityOrigin::Timeline | ActivityOrigin::Both)
            && act.due_at.is_some_and(|dt| dt < stale_cutoff);
        let is_completed =
            act.submitted_or_done || act.completion_status == MoodleCompletionStatus::Completed;
        let completion_status = if is_completed {
            MoodleCompletionStatus::Completed
        } else {
            act.completion_status
        };
        let effective_done = is_completed || is_stale_past;
        let status = if effective_done {
            TaskStatus::Done
        } else {
            TaskStatus::Todo
        };

        let existing = find_existing_task(&act, matched_subject_id, existing_tasks);
        let state = match existing {
            None => SyncItemState::New,
            Some(ex) => {
                let changes = compute_diff_changes(
                    ex,
                    &act.title,
                    act.due_at,
                    is_completed,
                    is_stale_past,
                    act.description.as_deref(),
                    act.external_url.as_deref(),
                    matched_subject_id,
                    act.origin,
                    reference_local,
                );
                if changes.is_empty() {
                    SyncItemState::Unchanged {
                        existing_task_id: ex.id,
                    }
                } else {
                    SyncItemState::Updated {
                        existing_task_id: ex.id,
                        changes,
                    }
                }
            }
        };

        result.push(SyncedMoodleItem {
            external_id: act.external_id,
            external_url: act.external_url,
            title: act.title,
            description: act.description,
            kind,
            status,
            due_at: act.due_at,
            effort,
            raw_course: act.course_name,
            matched_subject_id,
            module_type: act.module_type,
            submitted_in_moodle: is_completed,
            completion_status,
            completion_reason: act.completion_reason,
            is_stale_past,
            origin: act.origin,
            state,
        });
    }

    // Ordena: atuais/futuras antes de antigas (> 14d); dentro de cada grupo:
    // Novas -> Atualizadas -> Já cadastradas; prazo mais próximo primeiro.
    result.sort_by(|a, b| {
        let rank = |s: &SyncItemState| match s {
            SyncItemState::New => 0u8,
            SyncItemState::Updated { .. } => 1,
            SyncItemState::Unchanged { .. } => 2,
        };
        a.is_stale_past
            .cmp(&b.is_stale_past)
            .then_with(|| rank(&a.state).cmp(&rank(&b.state)))
            .then_with(|| match (a.due_at, b.due_at) {
                (Some(da), Some(db)) if a.is_stale_past => db.cmp(&da),
                (Some(da), Some(db)) => da.cmp(&db),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => a.title.cmp(&b.title),
            })
    });

    result
}

/// Wrapper retrocompatível para testes que mescla Painel + cursos e reconcilia em uma única passada.
#[cfg(test)]
pub fn reconcile_synced_activities(
    timeline_items: Vec<MoodleActivity>,
    course_items: Vec<MoodleActivity>,
    subjects: &[Subject],
    existing_tasks: &[Task],
    now_utc: DateTime<Utc>,
) -> Vec<SyncedMoodleItem> {
    let mut merged: Vec<MoodleActivity> = Vec::new();
    let mut index_by_ext_id: HashMap<String, usize> = HashMap::new();

    for item in timeline_items.into_iter().chain(course_items.into_iter()) {
        if let Some(&idx) = index_by_ext_id.get(&item.external_id) {
            let cur = &mut merged[idx];
            cur.origin = merge_origins(cur.origin, item.origin);
            if cur.due_at.is_none() && item.due_at.is_some() {
                cur.due_at = item.due_at;
            }
            if cur.external_url.is_none() && item.external_url.is_some() {
                cur.external_url = item.external_url;
            }
            if cur.course_name.is_none() && item.course_name.is_some() {
                cur.course_name = item.course_name;
            }
            if cur.description.is_none() && item.description.is_some() {
                cur.description = item.description;
            }
            merge_completion_into(
                cur,
                item.completion_status,
                item.submitted_or_done,
                item.completion_reason,
            );
        } else {
            let idx = merged.len();
            index_by_ext_id.insert(item.external_id.clone(), idx);
            merged.push(item);
        }
    }

    let utc_offset = FixedOffset::east_opt(0).expect("utc offset");
    let reference_local = now_utc.with_timezone(&utc_offset);
    reconcile_enriched_activities(merged, subjects, existing_tasks, reference_local)
}

fn find_existing_task<'a>(
    act: &MoodleActivity,
    matched_subject_id: Option<Uuid>,
    existing_tasks: &'a [Task],
) -> Option<&'a Task> {
    existing_tasks
        .iter()
        .find(|t| {
            t.external_source.as_deref() == Some("moodle")
                && t.external_id.as_deref() == Some(act.external_id.as_str())
        })
        .or_else(|| {
            if let Some(url) = act.external_url.as_deref() {
                if let Some(found) = existing_tasks
                    .iter()
                    .find(|t| t.external_url.as_deref() == Some(url))
                {
                    return Some(found);
                }
            }
            let norm_title = normalize_for_match(&act.title);
            existing_tasks.iter().find(|t| {
                normalize_for_match(&t.title) == norm_title
                    && match (matched_subject_id, t.subject_id) {
                        (Some(a), Some(b)) => a == b,
                        _ => true,
                    }
            })
        })
}

#[allow(clippy::too_many_arguments)]
fn compute_diff_changes(
    ex: &Task,
    title: &str,
    due_at: Option<DateTime<Utc>>,
    is_completed: bool,
    is_stale_past: bool,
    description: Option<&str>,
    external_url: Option<&str>,
    matched_subject_id: Option<Uuid>,
    origin: ActivityOrigin,
    reference_local: DateTime<FixedOffset>,
) -> Vec<String> {
    let mut changes = Vec::new();
    let offset = *reference_local.offset();

    if origin != ActivityOrigin::ExistingDb && ex.title != title {
        changes.push("Título atualizado".to_string());
    }
    if let Some(new_due) = due_at {
        if due_at_differs(ex.due_at, Some(new_due)) {
            let new_local = new_due.with_timezone(&offset);
            match ex.due_at {
                None => {
                    changes.push(format!(
                        "Prazo definido: {}",
                        new_local.format("%d/%m/%Y %H:%M")
                    ));
                }
                Some(old_due) => {
                    let old_local = old_due.with_timezone(&offset);
                    changes.push(format!(
                        "Prazo: {} -> {}",
                        old_local.format("%d/%m %H:%M"),
                        new_local.format("%d/%m %H:%M")
                    ));
                }
            }
        }
    }
    if is_completed && ex.status != TaskStatus::Done {
        changes.push("Concluída no Moodle (marcar concluída)".to_string());
    } else if is_stale_past && ex.status != TaskStatus::Done {
        changes.push("Antiga/encerrada (> 14 dias)".to_string());
    }
    if ex.description.is_none() && description.is_some() {
        changes.push("Enunciado adicionado".to_string());
    }
    if external_url.is_some() && ex.external_url.as_deref() != external_url {
        changes.push("Link do Moodle vinculado".to_string());
    }
    if ex.subject_id.is_none() && matched_subject_id.is_some() {
        changes.push("Disciplina associada".to_string());
    }

    changes
}

pub fn resolve_same_host_https_url(base_url: &str, raw_href: &str) -> Option<String> {
    let base = Url::parse(base_url).ok()?;
    let joined = base.join(raw_href.trim()).ok()?;
    if joined.scheme() != "https" {
        return None;
    }
    if joined.host_str()?.to_ascii_lowercase() != base.host_str()?.to_ascii_lowercase() {
        return None;
    }
    let out = joined.to_string();
    if out.len() > 2048 || out.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    Some(out)
}

pub fn extract_cmid_from_url(url_str: &str) -> Option<u64> {
    if !url_str.contains("/mod/") {
        return None;
    }
    extract_query_u64(url_str, "id")
}

fn extract_query_u64(url_str: &str, key: &str) -> Option<u64> {
    let parsed = Url::parse(url_str).ok()?;
    parsed
        .query_pairs()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.parse::<u64>().ok())
}

fn extract_modtype_from_classes(classes: &str) -> Option<String> {
    classes
        .split_whitespace()
        .find_map(|c| c.strip_prefix("modtype_"))
        .map(|s| s.to_ascii_lowercase())
}

fn extract_modtype_from_url(url_str: &str) -> Option<String> {
    let idx = url_str.find("/mod/")?;
    let rest = &url_str[idx + 5..];
    let seg = rest.split('/').next()?;
    if seg.is_empty() {
        None
    } else {
        Some(seg.to_ascii_lowercase())
    }
}

fn clean_element_text_excluding_sr(el: ElementRef<'_>) -> String {
    let mut buf = String::new();
    collect_visible_text(el, &mut buf);
    collapse_spaces(&buf)
}

fn collect_visible_text(el: ElementRef<'_>, buf: &mut String) {
    for child in el.children() {
        if let Some(txt) = child.value().as_text() {
            buf.push_str(txt);
        } else if let Some(child_el) = ElementRef::wrap(child) {
            let classes = child_el.value().attr("class").unwrap_or("");
            if classes
                .split_whitespace()
                .any(|c| matches!(c, "accesshide" | "sr-only" | "visually-hidden"))
            {
                continue;
            }
            collect_visible_text(child_el, buf);
        }
    }
}

/// Extrai data de vencimento/fechamento de um bloco de datas (`.activity-dates`, etc.),
/// avaliando cada linha/elemento filho separadamente para evitar vazamento entre `Abertura` e `Vencimento`.
pub fn extract_due_date_from_block(
    el: ElementRef<'_>,
    reference_local: DateTime<FixedOffset>,
) -> Option<DateTime<Utc>> {
    // 1. Avalia filhos de linha separadamente (`div`, `li`, `p`, `tr`) para não misturar Abertura com Vencimento.
    if let Ok(row_sel) = Selector::parse("div, li, p, tr") {
        let mut saw_child_rows = false;
        let mut cutoff_fallback: Option<DateTime<Utc>> = None;

        for row in el.select(&row_sel) {
            let text = collapse_spaces(&row.text().collect::<Vec<_>>().join(" "));
            if text.is_empty() {
                continue;
            }
            saw_child_rows = true;
            if let Some(dt) = extract_due_date_from_line(&text, reference_local) {
                return Some(dt);
            }
            if cutoff_fallback.is_none() {
                cutoff_fallback = extract_cutoff_date_from_line(&text, reference_local);
            }
        }

        if saw_child_rows {
            return cutoff_fallback;
        }
    }

    // 2. Fallback para bloco sem sub-elementos estruturados
    let cleaned = collapse_spaces(&el.text().collect::<Vec<_>>().join(" "));
    if let Some(dt) = extract_due_date_from_line(&cleaned, reference_local) {
        return Some(dt);
    }
    if let Some(dt) = extract_cutoff_date_from_line(&cleaned, reference_local) {
        return Some(dt);
    }

    // Nunca confundir data de abertura isolada com prazo de vencimento!
    let lower = cleaned.to_lowercase();
    if is_opening_label_present(&lower) {
        return None;
    }

    parse_datetime_inline(&cleaned, reference_local)
        .or_else(|| extract_datetime_from_fragment(&cleaned, reference_local))
}

fn extract_explicit_due_date_from_element(
    el: ElementRef<'_>,
    reference_local: DateTime<FixedOffset>,
) -> Option<DateTime<Utc>> {
    if let Ok(row_sel) = Selector::parse("p, div, li, tr") {
        for row in el.select(&row_sel) {
            let text = collapse_spaces(&row.text().collect::<Vec<_>>().join(" "));
            if text.is_empty() || text.len() > 260 {
                continue;
            }
            if let Some(dt) = extract_due_date_from_line(&text, reference_local) {
                return Some(dt);
            }
        }
    }
    let text = collapse_spaces(&el.text().collect::<Vec<_>>().join(" "));
    if text.len() <= 260 {
        extract_due_date_from_line(&text, reference_local)
    } else {
        None
    }
}

fn extract_due_date_from_line(
    line: &str,
    reference_local: DateTime<FixedOffset>,
) -> Option<DateTime<Utc>> {
    let lower = line.to_lowercase();
    for label in [
        "vencimento:",
        "data de entrega:",
        "prazo de envio:",
        "prazo final:",
        "fechamento:",
        "fechado:",
        "fecha em:",
        "fecha em ",
        "fecha:",
        "vence em:",
        "vence em ",
        "vence:",
        "entrega:",
        "prazo:",
        "encerramento:",
        "disponível até:",
        "disponivel ate:",
        "disponível até ",
        "disponivel ate ",
        "entregar até:",
        "entregar ate:",
        "submissions deadline:",
        "due date:",
        "due:",
        "closes:",
        "closed:",
        "deadline:",
        "available until:",
    ] {
        if let Some(pos) = lower.find(label) {
            let slice = trim_at_stop_labels(&lower[pos + label.len()..]);
            if let Some(dt) = parse_datetime_inline(slice, reference_local)
                .or_else(|| extract_datetime_from_fragment(slice, reference_local))
            {
                return Some(dt);
            }
        }
    }
    None
}

fn extract_cutoff_date_from_line(
    line: &str,
    reference_local: DateTime<FixedOffset>,
) -> Option<DateTime<Utc>> {
    let lower = line.to_lowercase();
    for label in [
        "data limite:",
        "limite de entrega:",
        "cut-off date:",
        "cutoff date:",
    ] {
        if let Some(pos) = lower.find(label) {
            let slice = trim_at_stop_labels(&lower[pos + label.len()..]);
            if let Some(dt) = parse_datetime_inline(slice, reference_local)
                .or_else(|| extract_datetime_from_fragment(slice, reference_local))
            {
                return Some(dt);
            }
        }
    }
    None
}

fn trim_at_stop_labels(after_lower: &str) -> &str {
    let mut slice = after_lower.trim();
    for stop in [
        "abertura:",
        "aberto:",
        "abre:",
        "opened:",
        "opens:",
        "modificado:",
        "status:",
        "tempo restante:",
        "restante:",
        "data limite:",
        "fechamento:",
        "fechado:",
        "condições",
        "condicoes",
        "feito:",
        "pendente:",
        "a fazer:",
    ] {
        if let Some(cut) = slice.find(stop) {
            slice = slice[..cut].trim();
        }
    }
    slice
}

fn is_opening_label_present(lower: &str) -> bool {
    lower.contains("abertura:")
        || lower.contains("aberto:")
        || lower.contains("abre:")
        || lower.contains("opened:")
        || lower.contains("opens:")
}

fn strip_html_to_clean_text(raw_html: &str) -> String {
    let frag = Html::parse_fragment(raw_html);
    format_html_element_as_structured_text(frag.root_element())
}

fn format_html_element_as_structured_text(root: ElementRef<'_>) -> String {
    let mut lines: Vec<String> = Vec::new();
    walk_structured_blocks(root, &mut lines);

    let mut out = String::new();
    let mut prev_blank = true;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !prev_blank {
                out.push('\n');
                prev_blank = true;
            }
        } else {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(trimmed);
            out.push('\n');
            prev_blank = false;
        }
    }
    out.trim().chars().take(12_000).collect()
}

fn walk_structured_blocks(el: ElementRef<'_>, lines: &mut Vec<String>) {
    for child in el.children() {
        if let Some(txt) = child.value().as_text() {
            let cleaned = collapse_spaces(txt);
            if !cleaned.is_empty() {
                if let Some(last) = lines.last_mut().filter(|l| !l.is_empty()) {
                    last.push(' ');
                    last.push_str(&cleaned);
                } else {
                    lines.push(cleaned);
                }
            }
            continue;
        }
        let Some(child_el) = ElementRef::wrap(child) else {
            continue;
        };
        let tag = child_el.value().name();
        match tag {
            "script" | "style" | "noscript" => continue,
            "br" => lines.push(String::new()),
            "h1" | "h2" | "h3" | "h4" => {
                let text = collapse_spaces(&child_el.text().collect::<Vec<_>>().join(" "));
                if !text.is_empty() {
                    lines.push(String::new());
                    lines.push(text);
                }
            }
            "li" => {
                let text = collapse_spaces(&child_el.text().collect::<Vec<_>>().join(" "));
                if !text.is_empty() {
                    lines.push(format!("- {text}"));
                }
            }
            "tr" => {
                let cells: Vec<String> = child_el
                    .children()
                    .filter_map(ElementRef::wrap)
                    .filter(|c| matches!(c.value().name(), "th" | "td"))
                    .map(|c| collapse_spaces(&c.text().collect::<Vec<_>>().join(" ")))
                    .filter(|s| !s.is_empty())
                    .collect();
                if !cells.is_empty() {
                    lines.push(cells.join(" | "));
                }
            }
            "p" | "div" | "section" | "article" => {
                lines.push(String::new());
                walk_structured_blocks(child_el, lines);
                lines.push(String::new());
            }
            _ => walk_structured_blocks(child_el, lines),
        }
    }
}

fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, TimeZone};

    use super::*;

    fn brt_ref(y: i32, m: u32, d: u32) -> DateTime<FixedOffset> {
        FixedOffset::west_opt(3 * 3600)
            .unwrap()
            .with_ymd_and_hms(y, m, d, 12, 0, 0)
            .unwrap()
    }

    fn sample_course(base: &str) -> MoodleCourse {
        MoodleCourse {
            id: 12,
            fullname: "1CCOA - Linguagem de Programação".to_string(),
            shortname: None,
            view_url: format!("{base}/course/view.php?id=12"),
        }
    }

    #[test]
    fn extracts_sesskey_and_detects_login_or_captcha_pages() {
        let authed = r#"<script>M.cfg = {"wwwroot":"https://moodle.exemplo.edu.br","sesskey":"AbCd1234Xy"};</script>"#;
        assert_eq!(
            extract_sesskey_from_html(authed).as_deref(),
            Some("AbCd1234Xy")
        );
        assert!(!looks_like_login_page(authed));
        assert!(!looks_like_captcha_or_waf(authed));

        assert!(looks_like_login_page(
            "<form id=\"login\" action=\"/login/index.php\"></form>"
        ));
        assert!(looks_like_captcha_or_waf(
            "<div class=\"cf-turnstile\"></div>"
        ));

        let escaped = r#"<script>M.cfg = {"wwwroot":"https:\/\/moodle.exemplo.edu.br\/ava","sesskey":"AbCd1234Xy"};</script>"#;
        assert_eq!(
            extract_wwwroot_from_html(escaped, "https://moodle.exemplo.edu.br/my/").as_deref(),
            Some("https://moodle.exemplo.edu.br/ava")
        );
        assert!(extract_wwwroot_from_html(
            r#"M.cfg={"wwwroot":"https:\/\/evil.example.com"}"#,
            "https://moodle.exemplo.edu.br"
        )
        .is_none());
    }

    #[test]
    fn ajax_parser_reports_html_or_empty_responses_cleanly_and_upcoming_html_fallback_works() {
        let base = "https://moodle.exemplo.edu.br";
        let html_err =
            parse_timeline_ajax_json("<!DOCTYPE html><html>404</html>", base).unwrap_err();
        assert!(html_err.contains("HTML"));
        let empty_err = parse_timeline_ajax_json("   ", base).unwrap_err();
        assert!(empty_err.contains("vazia"));

        let upcoming_html = r#"
        <div class="calendarwrapper">
            <div class="event card" data-type="event" data-event-id="777" data-event-title="Entrega Sprint 2">
                <div class="card-header"><h3 class="name">Entrega Sprint 2 está marcada para esta data</h3></div>
                <div class="description-content">
                    <div class="col-11">quinta-feira, 17 dez. 2026, 23:59</div>
                    <a href="/course/view.php?id=12">1CCOA - Linguagem de Programação</a>
                    <a href="/mod/assign/view.php?id=55123">Ir para a atividade</a>
                </div>
            </div>
        </div>
        "#;
        let parsed = parse_upcoming_calendar_html(upcoming_html, base, brt_ref(2026, 12, 15));
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].external_id, "cmid:55123");
        assert_eq!(parsed[0].title, "Entrega Sprint 2");
        assert_eq!(
            parsed[0].course_name.as_deref(),
            Some("1CCOA - Linguagem de Programação")
        );
        assert!(parsed[0].due_at.is_some());
    }

    #[test]
    fn parses_moodle_ajax_timeline_and_courses_json() {
        let base = "https://moodle.exemplo.edu.br";
        let payload = r#"[
            {
                "error": false,
                "data": {
                    "events": [
                        {
                            "id": 910,
                            "name": "Lista 03 - Vetores está marcada para esta data",
                            "description": "<p>Resolver <b>todos</b> os exercícios.</p>",
                            "modulename": "assign",
                            "instance": 55,
                            "timesort": 1797292740,
                            "url": "https://moodle.exemplo.edu.br/mod/assign/view.php?id=48291",
                            "course": { "id": 12, "fullname": "1CCOA - Linguagem de Programação" }
                        }
                    ]
                }
            },
            {
                "error": false,
                "data": {
                    "courses": [
                        {
                            "id": 12,
                            "fullname": "1CCOA - Linguagem de Programação",
                            "shortname": "LP-1CCOA",
                            "viewurl": "https://moodle.exemplo.edu.br/course/view.php?id=12"
                        }
                    ]
                }
            }
        ]"#;

        let events = parse_timeline_ajax_json(payload, base).expect("timeline ok");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].external_id, "cmid:48291");
        assert_eq!(events[0].title, "Lista 03 - Vetores");
        assert_eq!(
            events[0].description.as_deref(),
            Some("Resolver todos os exercícios.")
        );
        assert!(events[0].due_at.is_some());

        let courses = parse_courses_ajax_json(payload, base, 1).expect("courses ok");
        assert_eq!(courses.len(), 1);
        assert_eq!(courses[0].id, 12);
        assert_eq!(courses[0].fullname, "1CCOA - Linguagem de Programação");
    }

    #[test]
    fn monthly_calendar_ajax_keeps_due_and_close_and_drops_open_gradingdue_and_foreign_urls() {
        let base = "https://moodle.exemplo.edu.br";
        let payload = r#"[
            {
                "error": false,
                "data": {
                    "weeks": [
                        {
                            "days": [
                                {
                                    "events": [
                                        {
                                            "id": 1,
                                            "name": "Entrega AC2 está marcada para esta data",
                                            "modulename": "assign",
                                            "eventtype": "due",
                                            "timestart": 1797562740,
                                            "url": "https://moodle.exemplo.edu.br/mod/assign/view.php?id=1001",
                                            "course": { "id": 12, "fullname": "1CCOA - LP" }
                                        },
                                        {
                                            "id": 2,
                                            "name": "Questionário AC2 fecha",
                                            "modulename": "quiz",
                                            "eventtype": "close",
                                            "timestart": 1797649140,
                                            "url": "https://moodle.exemplo.edu.br/mod/quiz/view.php?id=1002",
                                            "course": { "id": 12, "fullname": "1CCOA - LP" }
                                        },
                                        {
                                            "id": 3,
                                            "name": "Questionário AC2 abre",
                                            "modulename": "quiz",
                                            "eventtype": "open",
                                            "timestart": 1797000000,
                                            "url": "https://moodle.exemplo.edu.br/mod/quiz/view.php?id=1002"
                                        },
                                        {
                                            "id": 4,
                                            "name": "Corrigir entrega",
                                            "modulename": "assign",
                                            "eventtype": "gradingdue",
                                            "timestart": 1797900000,
                                            "url": "https://moodle.exemplo.edu.br/mod/assign/view.php?id=1001"
                                        },
                                        {
                                            "id": 5,
                                            "name": "Malicioso",
                                            "modulename": "assign",
                                            "eventtype": "due",
                                            "timestart": 1797562740,
                                            "url": "https://evil.example.com/mod/assign/view.php?id=9999"
                                        }
                                    ]
                                }
                            ]
                        }
                    ]
                }
            }
        ]"#;

        let items = parse_monthly_calendar_ajax_json(payload, base, 0).expect("monthly ok");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].external_id, "cmid:1001");
        assert_eq!(items[0].origin, ActivityOrigin::Calendar);
        assert_eq!(items[1].external_id, "cmid:1002");
        assert_eq!(items[1].module_type, "quiz");
    }

    #[test]
    fn course_state_ajax_parses_double_encoded_moodle4_and_handles_moodle3_or_expired() {
        let moodle4 = r#"[
            {
                "error": false,
                "data": "{\"cm\":[{\"id\":\"48291\",\"hascompletion\":true,\"completionstate\":1,\"isoverallcomplete\":true},{\"id\":48292,\"hascompletion\":true,\"completionstate\":0,\"isoverallcomplete\":false},{\"id\":48293,\"hascompletion\":true,\"completionstate\":2},{\"id\":48294,\"hascompletion\":false,\"completionstate\":0}]}"
            }
        ]"#;
        let map = parse_course_state_ajax_json(moodle4, 0).expect("state ok");
        assert_eq!(map.len(), 4);
        assert_eq!(map[&48291].completion_state, 1);
        assert_eq!(map[&48291].is_overall_complete, Some(true));
        assert_eq!(map[&48292].completion_state, 0);
        assert_eq!(map[&48293].completion_state, 2);
        assert!(!map[&48294].has_completion);

        let moodle3_err = r#"[{"error":true,"exception":{"errorcode":"servicenotavailable","message":"not available"}}]"#;
        let empty = parse_course_state_ajax_json(moodle3_err, 0).expect("fallback empty");
        assert!(empty.is_empty());

        let expired = r#"[{"error":true,"exception":{"errorcode":"servicerequireslogin","message":"login"}}]"#;
        let err = parse_course_state_ajax_json(expired, 0).unwrap_err();
        assert!(err.starts_with("SESSION_EXPIRED:"));
    }

    #[test]
    fn course_completion_signals_avoid_view_only_false_positive_and_detect_moodle3_and_45() {
        let base = "https://moodle.exemplo.edu.br";
        let course = sample_course(base);

        let html = r#"
        <ul>
            <li class="activity assign modtype_assign" id="module-101" data-id="101">
                <div class="activityname">
                    <a class="aalink" href="/mod/assign/view.php?id=101">
                        <span class="instancename">Entrega Vista Mas Pendente</span>
                    </a>
                </div>
                <div class="automatic-completion-conditions" data-region="completionrequirements">
                    <span class="badge rounded-pill alert-success"><strong>Feito:</strong> Visualizar</span>
                    <span class="badge rounded-pill bg-light"><strong>Pendente:</strong> Fazer um envio</span>
                </div>
            </li>
            <li class="activity assign modtype_assign" id="module-102" data-id="102">
                <div class="activityname">
                    <a class="aalink" href="/mod/assign/view.php?id=102">
                        <span class="instancename">Entrega Enviada Aguardando Nota</span>
                    </a>
                </div>
                <div class="automatic-completion-conditions">
                    <span class="badge rounded-pill alert-success"><strong>Feito:</strong> Fazer um envio</span>
                    <span class="badge rounded-pill bg-light"><strong>Pendente:</strong> Receber uma nota</span>
                </div>
            </li>
            <li class="activity quiz modtype_quiz" id="module-103" data-id="103">
                <div class="activityname">
                    <a class="aalink" href="/mod/quiz/view.php?id=103">
                        <span class="instancename">Quiz Bootstrap 5</span>
                    </a>
                </div>
                <div class="completion-info">
                    <span class="badge text-bg-success">Feito: Fazer uma tentativa</span>
                </div>
            </li>
            <li class="activity assign modtype_assign" id="module-104" data-id="104">
                <div class="activityname">
                    <a class="aalink" href="/mod/assign/view.php?id=104">
                        <span class="instancename">Lista Moodle 3 Concluída</span>
                    </a>
                </div>
                <span class="autocompletion">
                    <img src="/theme/image.php/boost/core/1/i/completion-auto-y" alt="Concluído: Lista Moodle 3 Concluída" />
                </span>
            </li>
            <li class="activity assign modtype_assign" id="module-105" data-id="105">
                <div class="activityname">
                    <a class="aalink" href="/mod/assign/view.php?id=105">
                        <span class="instancename">Lista Moodle 3 Pendente</span>
                    </a>
                </div>
                <span class="autocompletion">
                    <img src="/theme/image.php/boost/core/1/i/completion-auto-n" alt="Não concluído: Lista Moodle 3 Pendente" />
                </span>
                <div class="activity-dates">
                    <div><strong>Abertura:</strong> seg, 7 dez. 2026, 08:00</div>
                    <div><strong>Vencimento:</strong> qui, 17 dez. 2026, 23:59</div>
                </div>
            </li>
        </ul>
        "#;

        let items = parse_course_page_html(html, &course, base, brt_ref(2026, 12, 15));
        assert_eq!(items.len(), 5);

        // Regressão: "Feito: Visualizar" + "Pendente: Fazer um envio" NÃO pode marcar como concluída!
        assert!(!items[0].submitted_or_done);
        assert_eq!(items[0].completion_status, MoodleCompletionStatus::Pending);

        // "Feito: Fazer um envio" + "Pendente: Receber uma nota" -> aluno já concluiu sua parte!
        assert!(items[1].submitted_or_done);
        assert_eq!(items[1].completion_status, MoodleCompletionStatus::Completed);

        // Moodle 4.5 Bootstrap 5 `text-bg-success`
        assert!(items[2].submitted_or_done);
        assert_eq!(items[2].completion_status, MoodleCompletionStatus::Completed);

        // Moodle 3.x `completion-auto-y` vs `completion-auto-n`
        assert!(items[3].submitted_or_done);
        assert_eq!(items[3].completion_status, MoodleCompletionStatus::Completed);

        assert!(!items[4].submitted_or_done);
        assert_eq!(items[4].completion_status, MoodleCompletionStatus::Pending);
        assert!(items[4].due_at.is_some());
    }

    #[test]
    fn parses_assign_detail_html_with_classes_draft_graded_and_table_due_date() {
        let submitted_ungraded = r#"
        <div class="activity-description">
            <h3>Requisitos</h3>
            <ul>
                <li>Usar Java 21</li>
                <li>Enviar link do repositório</li>
            </ul>
            <table><tr><th>Critério</th><th>Peso</th></tr><tr><td>Testes</td><td>40%</td></tr></table>
        </div>
        <div class="submissionstatustable">
            <table>
                <tr><th>Status de envio</th><td class="submissionstatussubmitted">Enviado para avaliação</td></tr>
                <tr><th>Status da avaliação</th><td class="submissionnotgraded">Não avaliado</td></tr>
                <tr><th>Data de entrega</th><td>sexta-feira, 18 dez. 2026, 23:59</td></tr>
            </table>
        </div>
        "#;
        let detail = parse_assign_detail_html(submitted_ungraded, brt_ref(2026, 12, 15));
        assert!(detail.submitted);
        assert_eq!(detail.completion_status, MoodleCompletionStatus::Completed);
        assert!(detail.due_at.is_some());
        let desc = detail.description.as_deref().unwrap_or("");
        assert!(desc.contains("Requisitos"));
        assert!(desc.contains("- Usar Java 21"));
        assert!(desc.contains("Testes | 40%"));

        let draft = r#"
        <div class="submissionstatustable">
            <table>
                <tr><th>Status de envio</th><td class="submissionstatusdraft">Rascunho (não enviado)</td></tr>
                <tr><th>Data de entrega</th><td>sex, 18 dez. 2026, 23:59</td></tr>
            </table>
        </div>
        "#;
        let draft_detail = parse_assign_detail_html(draft, brt_ref(2026, 12, 15));
        assert!(!draft_detail.submitted);
        assert_eq!(
            draft_detail.completion_status,
            MoodleCompletionStatus::Pending
        );
        assert!(draft_detail.due_at.is_some());

        let graded_offline = r#"
        <div class="submissionstatustable">
            <table>
                <tr><th>Status de envio</th><td>Nenhuma tentativa</td></tr>
                <tr><th>Status da avaliação</th><td class="submissiongraded">Avaliado</td></tr>
            </table>
        </div>
        "#;
        let graded_detail = parse_assign_detail_html(graded_offline, brt_ref(2026, 12, 15));
        assert!(graded_detail.submitted);
        assert_eq!(
            graded_detail.completion_status,
            MoodleCompletionStatus::Completed
        );
    }

    #[test]
    fn parses_quiz_detail_html_for_finished_in_progress_and_closed_without_attempt() {
        let finished_html = r#"
        <div class="box py-3 quizinfo">
            <p>Este questionário será fechado em sexta-feira, 18 dez. 2026, 23:59.</p>
        </div>
        <table class="generaltable quizattemptsummary">
            <thead><tr><th>Tentativa</th><th>Estado</th><th>Nota / 10,00</th></tr></thead>
            <tbody>
                <tr><td>1</td><td>Finalizada<br/>Enviada quinta-feira, 17 dez. 2026, 21:10</td><td>9,00</td></tr>
            </tbody>
        </table>
        "#;
        let fin = parse_quiz_detail_html(finished_html, brt_ref(2026, 12, 15));
        assert!(fin.due_at.is_some());
        assert!(fin.submitted);
        assert_eq!(fin.completion_status, MoodleCompletionStatus::Completed);

        let in_progress_html = r#"
        <div class="box quizinfo"><p>Este questionário fecha em 18/12/2026 às 23:59.</p></div>
        <table class="quizattemptsummary">
            <tbody><tr><td>1</td><td>Em andamento</td></tr></tbody>
        </table>
        "#;
        let prog = parse_quiz_detail_html(in_progress_html, brt_ref(2026, 12, 15));
        assert!(prog.due_at.is_some());
        assert!(!prog.submitted);
        assert_eq!(prog.completion_status, MoodleCompletionStatus::Pending);

        let closed_no_attempt = r#"
        <div class="box quizinfo"><p>O questionário foi fechado em 10/12/2026, 23:59.</p></div>
        <div class="quizattempt"><p>Este questionário não está disponível no momento.</p></div>
        "#;
        let closed = parse_quiz_detail_html(closed_no_attempt, brt_ref(2026, 12, 15));
        assert!(closed.due_at.is_some());
        assert!(!closed.submitted);
        assert_eq!(closed.completion_status, MoodleCompletionStatus::Pending);
    }

    #[test]
    fn parses_workshop_vpl_and_lesson_details() {
        let workshop_html = r#"
        <div class="userplan">
            <ul>
                <li class="completed">Enviar seu trabalho</li>
                <li>Prazo de envio: sexta-feira, 18 dez. 2026, 23:59</li>
            </ul>
        </div>
        "#;
        let ws = parse_activity_detail_html(workshop_html, "workshop", brt_ref(2026, 12, 15));
        assert!(ws.due_at.is_some());
        assert!(ws.submitted);
        assert_eq!(ws.completion_status, MoodleCompletionStatus::Completed);

        let vpl_html = r#"
        <div id="region-main">
            <p>Disponível até: 19/12/2026 às 23h59</p>
            <p>Submetido em quinta-feira, 17 dez. 2026, 18:20</p>
        </div>
        "#;
        let vpl = parse_activity_detail_html(vpl_html, "vpl", brt_ref(2026, 12, 15));
        assert!(vpl.due_at.is_some());
        assert!(vpl.submitted);
        assert_eq!(vpl.completion_status, MoodleCompletionStatus::Completed);

        let lesson_html = r#"
        <div class="activity-dates">
            <div><strong>Fechamento:</strong> sábado, 19 dez. 2026, 23:59</div>
        </div>
        <div id="region-main">
            <p>Você concluiu esta lição.</p>
        </div>
        "#;
        let lesson = parse_activity_detail_html(lesson_html, "lesson", brt_ref(2026, 12, 15));
        assert!(lesson.due_at.is_some());
        assert!(lesson.submitted);
        assert_eq!(lesson.completion_status, MoodleCompletionStatus::Completed);
    }

    #[test]
    fn apply_activity_detail_promotes_unchanged_to_updated_and_reevaluates_stale_and_minute_diff() {
        let existing_id = Uuid::new_v4();
        let ex_no_due = Task {
            id: existing_id,
            subject_id: None,
            assessment_id: None,
            title: "Atividade 1".to_string(),
            description: Some("Já tenho enunciado".to_string()),
            kind: TaskKind::Delivery,
            status: TaskStatus::Todo,
            due_at: None,
            effort: 3,
            manual_boost: 0,
            external_source: Some("moodle".to_string()),
            external_id: Some("cmid:500".to_string()),
            external_url: Some(
                "https://moodle.exemplo.edu.br/mod/assign/view.php?id=500".to_string(),
            ),
        };

        let mut item = SyncedMoodleItem {
            external_id: "cmid:500".to_string(),
            external_url: ex_no_due.external_url.clone(),
            title: ex_no_due.title.clone(),
            description: ex_no_due.description.clone(),
            kind: TaskKind::Delivery,
            status: TaskStatus::Todo,
            due_at: None,
            effort: 3,
            raw_course: None,
            matched_subject_id: None,
            module_type: "assign".to_string(),
            submitted_in_moodle: false,
            completion_status: MoodleCompletionStatus::Unknown,
            completion_reason: None,
            is_stale_past: false,
            origin: ActivityOrigin::ExistingDb,
            state: SyncItemState::Unchanged {
                existing_task_id: existing_id,
            },
        };

        let future_due = Utc.with_ymd_and_hms(2026, 12, 20, 2, 59, 0).unwrap();
        apply_activity_detail(
            &mut item,
            ActivityDetail {
                description: None,
                due_at: Some(future_due),
                submitted: true,
                completion_status: MoodleCompletionStatus::Completed,
                completion_reason: Some("Enviada para avaliação".to_string()),
            },
            Some(&ex_no_due),
            brt_ref(2026, 12, 15),
        );

        assert_eq!(item.due_at, Some(future_due));
        assert_eq!(item.status, TaskStatus::Done);
        assert_eq!(item.completion_status, MoodleCompletionStatus::Completed);
        match &item.state {
            SyncItemState::Updated {
                existing_task_id,
                changes,
            } => {
                assert_eq!(*existing_task_id, existing_id);
                assert!(changes.iter().any(|c| c.starts_with("Prazo definido:")));
                assert!(changes.iter().any(|c| c.contains("Concluída no Moodle")));
            }
            other => panic!("esperava Updated, obteve {other:?}"),
        }

        // Regressão de granularidade de minuto (:59 vs :00 no mesmo minuto não gera falso diff)
        let t_00 = Utc.with_ymd_and_hms(2026, 12, 20, 2, 59, 0).unwrap();
        let t_59 = Utc.with_ymd_and_hms(2026, 12, 20, 2, 59, 59).unwrap();
        assert!(!due_at_differs(Some(t_00), Some(t_59)));

        // Reavaliação de stale (>14d atrás descoberto na página de detalhes)
        let mut stale_item = SyncedMoodleItem {
            due_at: None,
            status: TaskStatus::Todo,
            submitted_in_moodle: false,
            completion_status: MoodleCompletionStatus::Unknown,
            is_stale_past: false,
            state: SyncItemState::Unchanged {
                existing_task_id: existing_id,
            },
            ..item.clone()
        };
        let old_due = Utc.with_ymd_and_hms(2026, 10, 10, 2, 59, 0).unwrap();
        apply_activity_detail(
            &mut stale_item,
            ActivityDetail {
                description: None,
                due_at: Some(old_due),
                submitted: false,
                completion_status: MoodleCompletionStatus::Pending,
                completion_reason: None,
            },
            Some(&ex_no_due),
            brt_ref(2026, 12, 15),
        );
        assert!(stale_item.is_stale_past);
        assert_eq!(stale_item.status, TaskStatus::Done);
        assert!(matches!(stale_item.state, SyncItemState::Updated { .. }));
    }

    #[test]
    fn detail_priority_queue_puts_undated_and_existing_pending_tasks_first() {
        let base = "https://moodle.exemplo.edu.br";
        let ex_id = Uuid::new_v4();
        let existing = vec![Task {
            id: ex_id,
            subject_id: None,
            assessment_id: None,
            title: "Tarefa Existente Sem Prazo".to_string(),
            description: Some("Já tem enunciado".to_string()),
            kind: TaskKind::Delivery,
            status: TaskStatus::Todo,
            due_at: None,
            effort: 3,
            manual_boost: 0,
            external_source: Some("moodle".to_string()),
            external_id: Some("cmid:202".to_string()),
            external_url: Some(format!("{base}/mod/quiz/view.php?id=202")),
        }];

        let dated_new = MoodleActivity {
            external_id: "cmid:201".to_string(),
            cmid: Some(201),
            external_url: Some(format!("{base}/mod/assign/view.php?id=201")),
            title: "Nova Com Prazo".to_string(),
            description: None,
            course_id: Some(1),
            course_name: None,
            module_type: "assign".to_string(),
            due_at: Some(Utc.with_ymd_and_hms(2026, 12, 20, 2, 59, 0).unwrap()),
            submitted_or_done: false,
            completion_status: MoodleCompletionStatus::Unknown,
            completion_reason: None,
            origin: ActivityOrigin::Timeline,
        };
        let undated_existing_quiz = MoodleActivity {
            external_id: "cmid:202".to_string(),
            cmid: Some(202),
            external_url: Some(format!("{base}/mod/quiz/view.php?id=202")),
            title: "Tarefa Existente Sem Prazo".to_string(),
            description: Some("Já tem enunciado".to_string()),
            course_id: Some(1),
            course_name: None,
            module_type: "quiz".to_string(),
            due_at: None,
            submitted_or_done: false,
            completion_status: MoodleCompletionStatus::Unknown,
            completion_reason: None,
            origin: ActivityOrigin::ExistingDb,
        };

        let order = select_activities_for_detail_fetch(
            &[dated_new, undated_existing_quiz],
            &existing,
            &[],
            Utc.with_ymd_and_hms(2026, 12, 15, 15, 0, 0).unwrap(),
            true,
            10,
        );
        assert_eq!(order, vec![1, 0]);
    }

    #[test]
    fn reconciles_timeline_and_course_items_detecting_new_updated_and_unchanged() {
        let subj_id = Uuid::new_v4();
        let subjects = vec![Subject {
            id: subj_id,
            semester_id: Uuid::new_v4(),
            name: "Linguagem de Programação".to_string(),
            code: Some("LP".to_string()),
            passing_grade: 6.0,
            color_hex: None,
        }];

        let old_due = Utc.with_ymd_and_hms(2026, 12, 18, 2, 59, 0).unwrap();
        let new_due = Utc.with_ymd_and_hms(2026, 12, 20, 2, 59, 0).unwrap();
        let existing_id = Uuid::new_v4();

        let existing = vec![Task {
            id: existing_id,
            subject_id: Some(subj_id),
            assessment_id: None,
            title: "Lista 03".to_string(),
            description: None,
            kind: TaskKind::Delivery,
            status: TaskStatus::Todo,
            due_at: Some(old_due),
            effort: 3,
            manual_boost: 0,
            external_source: Some("moodle".to_string()),
            external_id: Some("cmid:48291".to_string()),
            external_url: Some(
                "https://moodle.exemplo.edu.br/mod/assign/view.php?id=48291".to_string(),
            ),
        }];

        let timeline = vec![MoodleActivity {
            external_id: "cmid:48291".to_string(),
            cmid: Some(48291),
            external_url: Some(
                "https://moodle.exemplo.edu.br/mod/assign/view.php?id=48291".to_string(),
            ),
            title: "Lista 03".to_string(),
            description: None,
            course_id: Some(12),
            course_name: Some("1CCOA - Linguagem de Programação".to_string()),
            module_type: "assign".to_string(),
            due_at: Some(new_due),
            submitted_or_done: false,
            completion_status: MoodleCompletionStatus::Unknown,
            completion_reason: None,
            origin: ActivityOrigin::Timeline,
        }];

        let course_items = vec![
            MoodleActivity {
                external_id: "cmid:48291".to_string(),
                cmid: Some(48291),
                external_url: Some(
                    "https://moodle.exemplo.edu.br/mod/assign/view.php?id=48291".to_string(),
                ),
                title: "Lista 03".to_string(),
                description: None,
                course_id: Some(12),
                course_name: Some("1CCOA - Linguagem de Programação".to_string()),
                module_type: "assign".to_string(),
                due_at: Some(new_due),
                submitted_or_done: true,
                completion_status: MoodleCompletionStatus::Completed,
                completion_reason: Some("Concluída no curso".to_string()),
                origin: ActivityOrigin::CoursePage,
            },
            MoodleActivity {
                external_id: "cmid:99999".to_string(),
                cmid: Some(99999),
                external_url: Some(
                    "https://moodle.exemplo.edu.br/mod/assign/view.php?id=99999".to_string(),
                ),
                title: "Atividade Sem Prazo".to_string(),
                description: None,
                course_id: Some(12),
                course_name: Some("1CCOA - Linguagem de Programação".to_string()),
                module_type: "assign".to_string(),
                due_at: None,
                submitted_or_done: false,
                completion_status: MoodleCompletionStatus::Unknown,
                completion_reason: None,
                origin: ActivityOrigin::CoursePage,
            },
        ];

        let now = Utc.with_ymd_and_hms(2026, 12, 15, 15, 0, 0).unwrap();
        let synced = reconcile_synced_activities(timeline, course_items, &subjects, &existing, now);
        assert_eq!(synced.len(), 2);
        assert_eq!(synced[0].external_id, "cmid:99999");
        assert!(matches!(synced[0].state, SyncItemState::New));
        assert!(!synced[0].is_stale_past);

        assert_eq!(synced[1].external_id, "cmid:48291");
        assert_eq!(synced[1].origin, ActivityOrigin::Both);
        assert!(synced[1].submitted_in_moodle);
        assert_eq!(
            synced[1].completion_status,
            MoodleCompletionStatus::Completed
        );
        assert!(!synced[1].is_stale_past);
        match &synced[1].state {
            SyncItemState::Updated {
                existing_task_id,
                changes,
            } => {
                assert_eq!(*existing_task_id, existing_id);
                assert!(changes.iter().any(|c| c.contains("Prazo")));
                assert!(changes.iter().any(|c| c.contains("Concluída no Moodle")));
            }
            other => panic!("esperava Updated, obteve {other:?}"),
        }
    }

    #[test]
    fn opening_date_alone_is_never_treated_as_overdue_due_date_and_stale_items_are_classified() {
        let base = "https://moodle.exemplo.edu.br";
        let course = sample_course(base);

        let html = r#"
        <ul>
            <li class="activity assign modtype_assign" id="module-70001" data-id="70001">
                <div class="activityname">
                    <a class="aalink" href="/mod/assign/view.php?id=70001">
                        <span class="instancename">Entrega Aberta Sem Prazo</span>
                    </a>
                </div>
                <div class="activity-dates">
                    <div><strong>Abertura:</strong> segunda-feira, 10 ago. 2026, 08:00</div>
                </div>
            </li>
            <li class="activity assign modtype_assign" id="module-70002" data-id="70002">
                <div class="activityname">
                    <a class="aalink" href="/mod/assign/view.php?id=70002">
                        <span class="instancename">Entrega Antiga de Agosto</span>
                    </a>
                </div>
                <div class="activity-dates">
                    <div><strong>Abertura:</strong> segunda-feira, 10 ago. 2026, 08:00</div>
                    <div><strong>Vencimento:</strong> segunda-feira, 17 ago. 2026, 23:59</div>
                </div>
            </li>
        </ul>
        "#;

        let items = parse_course_page_html(html, &course, base, brt_ref(2026, 12, 15));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].due_at, None);
        assert!(items[1].due_at.is_some());

        let now = Utc.with_ymd_and_hms(2026, 12, 15, 15, 0, 0).unwrap();
        let synced = reconcile_synced_activities(Vec::new(), items, &[], &[], now);
        assert_eq!(synced.len(), 2);
        assert_eq!(synced[0].external_id, "cmid:70001");
        assert!(!synced[0].is_stale_past);
        assert_eq!(synced[0].status, TaskStatus::Todo);

        assert_eq!(synced[1].external_id, "cmid:70002");
        assert!(synced[1].is_stale_past);
        assert_eq!(synced[1].status, TaskStatus::Done);
    }

    #[test]
    fn merge_and_seed_enriches_existing_db_tasks_applies_course_state_and_rejects_foreign_urls() {
        let base = "https://moodle.exemplo.edu.br";
        let valid_task_id = Uuid::new_v4();
        let evil_task_id = Uuid::new_v4();

        let existing = vec![
            Task {
                id: valid_task_id,
                subject_id: None,
                assessment_id: None,
                title: "Quiz Antigo Sem Prazo".to_string(),
                description: Some("Enunciado salvo".to_string()),
                kind: TaskKind::Exam,
                status: TaskStatus::Todo,
                due_at: None,
                effort: 4,
                manual_boost: 0,
                external_source: Some("moodle".to_string()),
                external_id: Some("cmid:88001".to_string()),
                external_url: Some(format!("{base}/mod/quiz/view.php?id=88001")),
            },
            Task {
                id: evil_task_id,
                subject_id: None,
                assessment_id: None,
                title: "Link Externo Bloqueado".to_string(),
                description: None,
                kind: TaskKind::Delivery,
                status: TaskStatus::Todo,
                due_at: None,
                effort: 3,
                manual_boost: 0,
                external_source: Some("moodle".to_string()),
                external_id: Some("cmid:88999".to_string()),
                external_url: Some("https://evil.example.com/mod/assign/view.php?id=88999".to_string()),
            },
        ];

        let mut course_states = HashMap::new();
        course_states.insert(
            88002,
            CourseModuleState {
                cmid: 88002,
                has_completion: true,
                completion_state: 1,
                is_overall_complete: Some(true),
            },
        );

        let course_items = vec![MoodleActivity {
            external_id: "cmid:88002".to_string(),
            cmid: Some(88002),
            external_url: Some(format!("{base}/mod/assign/view.php?id=88002")),
            title: "Atividade Concluída via AJAX State".to_string(),
            description: None,
            course_id: Some(12),
            course_name: None,
            module_type: "assign".to_string(),
            due_at: Some(Utc.with_ymd_and_hms(2026, 12, 22, 2, 59, 0).unwrap()),
            submitted_or_done: false,
            completion_status: MoodleCompletionStatus::Unknown,
            completion_reason: None,
            origin: ActivityOrigin::CoursePage,
        }];

        let mut merged = merge_and_seed_activities(
            Vec::new(),
            Vec::new(),
            course_items,
            &course_states,
            &existing,
            &[],
            base,
        );
        // Tarefa com domínio estrangeiro é ignorada; a válida é semeada junto com cmid:88002
        assert_eq!(merged.len(), 2);
        assert!(merged.iter().all(|m| m.external_id != "cmid:88999"));

        let ajax_done = merged
            .iter()
            .find(|m| m.external_id == "cmid:88002")
            .expect("cmid:88002");
        assert_eq!(ajax_done.completion_status, MoodleCompletionStatus::Completed);
        assert!(ajax_done.submitted_or_done);

        // Simula enriquecimento do quiz existente do banco antes da reconciliação única
        let seeded_quiz = merged
            .iter_mut()
            .find(|m| m.external_id == "cmid:88001")
            .expect("cmid:88001");
        assert_eq!(seeded_quiz.origin, ActivityOrigin::ExistingDb);
        let found_due = Utc.with_ymd_and_hms(2026, 12, 21, 2, 59, 0).unwrap();
        apply_activity_detail_to_activity(
            seeded_quiz,
            ActivityDetail {
                description: None,
                due_at: Some(found_due),
                submitted: true,
                completion_status: MoodleCompletionStatus::Completed,
                completion_reason: Some("Tentativa finalizada".to_string()),
            },
        );

        let reconciled =
            reconcile_enriched_activities(merged, &[], &existing, brt_ref(2026, 12, 15));
        let updated_quiz = reconciled
            .iter()
            .find(|r| r.external_id == "cmid:88001")
            .expect("reconciled quiz");
        assert_eq!(updated_quiz.due_at, Some(found_due));
        assert_eq!(updated_quiz.status, TaskStatus::Done);
        assert_eq!(
            updated_quiz.completion_status,
            MoodleCompletionStatus::Completed
        );
        match &updated_quiz.state {
            SyncItemState::Updated {
                existing_task_id,
                changes,
            } => {
                assert_eq!(*existing_task_id, valid_task_id);
                assert!(changes.iter().any(|c| c.starts_with("Prazo definido:")));
                assert!(changes.iter().any(|c| c.contains("Concluída no Moodle")));
            }
            other => panic!("esperava Updated, obteve {other:?}"),
        }
    }
}
