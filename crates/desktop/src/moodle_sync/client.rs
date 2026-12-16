use std::collections::{HashMap, HashSet};
use std::fmt;
use std::time::Duration;

use chrono::{DateTime, Datelike, FixedOffset};
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE, COOKIE, ORIGIN, REFERER, USER_AGENT,
};
use reqwest::redirect::Policy;
use reqwest::Client;
use serde_json::json;
use url::Url;

use crate::moodle_sync::parser::{
    extract_sesskey_from_html, extract_wwwroot_from_html, looks_like_captcha_or_waf,
    looks_like_login_page, parse_course_state_ajax_json, parse_courses_ajax_json,
    parse_courses_from_dashboard_html, parse_monthly_calendar_ajax_json, parse_timeline_ajax_json,
    parse_upcoming_calendar_html, resolve_same_host_https_url, CourseModuleState, MoodleActivity,
    MoodleCourse,
};

const REQUEST_TIMEOUT_SECS: u64 = 20;
pub const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const MAX_REDIRECT_HOPS: usize = 4;
pub const COURSE_FETCH_DELAY_MS: u64 = 350;
pub const DETAIL_FETCH_DELAY_MS: u64 = 300;
pub const MAX_COURSES_PER_SYNC: usize = 20;
pub const MAX_ACTIVITY_DETAILS_PER_SYNC: usize = 40;
const COURSE_STATE_BATCH_SIZE: usize = 10;

const BROWSER_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Sessão autenticada local do Moodle. Implementa `Debug` redigido para nunca vazar cookies em logs.
#[derive(Clone)]
pub struct MoodleSession {
    pub base_url: String,
    cookie_header: String,
}

impl MoodleSession {
    pub fn new(base_url: String, cookie_header: String) -> Self {
        Self {
            base_url,
            cookie_header,
        }
    }

    pub fn cookie_header(&self) -> &str {
        &self.cookie_header
    }
}

impl fmt::Debug for MoodleSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MoodleSession")
            .field("base_url", &self.base_url)
            .field("cookie_header", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone)]
pub enum MoodleFetchError {
    SessionExpired,
    BlockedByWaf(String),
    Network(String),
    Parse(String),
}

impl fmt::Display for MoodleFetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MoodleFetchError::SessionExpired => {
                write!(f, "Sessão do Moodle expirada. É necessário entrar novamente.")
            }
            MoodleFetchError::BlockedByWaf(msg)
            | MoodleFetchError::Network(msg)
            | MoodleFetchError::Parse(msg) => write!(f, "{msg}"),
        }
    }
}

pub fn enforce_response_size_limit(len: usize, max_bytes: usize) -> Result<(), MoodleFetchError> {
    if len > max_bytes {
        return Err(MoodleFetchError::Parse(
            "Resposta retornada pelo Moodle excede o limite seguro de 2 MB.".to_string(),
        ));
    }
    Ok(())
}

async fn read_response_text_bounded(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<String, MoodleFetchError> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            return Err(MoodleFetchError::Parse(
                "Resposta retornada pelo Moodle excede o limite seguro de 2 MB.".to_string(),
            ));
        }
    }

    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|err| {
        MoodleFetchError::Network(format!("Falha ao ler resposta do Moodle: {err}"))
    })? {
        enforce_response_size_limit(buf.len().saturating_add(chunk.len()), max_bytes)?;
        buf.extend_from_slice(&chunk);
    }

    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn surrounding_year_months(reference_local: DateTime<FixedOffset>) -> [(i32, u32); 3] {
    let year = reference_local.year();
    let month = reference_local.month();
    let prev = if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    };
    let next = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    [prev, (year, month), next]
}

pub struct MoodleHttpClient {
    http: Client,
    session: MoodleSession,
}

impl MoodleHttpClient {
    pub fn new(session: MoodleSession) -> Result<Self, MoodleFetchError> {
        let http = Client::builder()
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
            // Redirect manual para garantir que o Cookie JAMAIS seja enviado para outro host ou HTTP.
            .redirect(Policy::none())
            .build()
            .map_err(|err| {
                MoodleFetchError::Network(format!("Falha ao criar cliente HTTP do Moodle: {err}"))
            })?;

        Ok(Self { http, session })
    }

    fn base_headers(&self) -> Result<HeaderMap, MoodleFetchError> {
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(BROWSER_USER_AGENT));
        headers.insert(
            ACCEPT,
            HeaderValue::from_static(
                "text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.8",
            ),
        );
        let cookie_val = HeaderValue::from_str(self.session.cookie_header())
            .map_err(|_| MoodleFetchError::SessionExpired)?;
        headers.insert(COOKIE, cookie_val);
        Ok(headers)
    }

    fn ajax_headers(&self) -> Result<HeaderMap, MoodleFetchError> {
        let root = self.session.base_url.trim_end_matches('/');
        let mut headers = self.base_headers()?;
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/json, text/javascript, */*; q=0.01"),
        );
        headers.insert(
            HeaderName::from_static("x-requested-with"),
            HeaderValue::from_static("XMLHttpRequest"),
        );
        if let Ok(parsed_root) = Url::parse(root) {
            if let Some(host) = parsed_root.host_str() {
                let origin_str = match parsed_root.port() {
                    Some(p) => format!("https://{host}:{p}"),
                    None => format!("https://{host}"),
                };
                if let Ok(hv) = HeaderValue::from_str(&origin_str) {
                    headers.insert(ORIGIN, hv);
                }
            }
        }
        if let Ok(hv) = HeaderValue::from_str(&format!("{root}/my/")) {
            headers.insert(REFERER, hv);
        }
        Ok(headers)
    }

    async fn post_ajax_batch(
        &self,
        sesskey: &str,
        info: &str,
        body: &serde_json::Value,
    ) -> Result<Option<String>, MoodleFetchError> {
        let root = self.session.base_url.trim_end_matches('/');
        let mut ajax_url = Url::parse(&format!("{root}/lib/ajax/service.php"))
            .map_err(|_| MoodleFetchError::Network("URL AJAX do Moodle inválida.".to_string()))?;
        ajax_url
            .query_pairs_mut()
            .append_pair("sesskey", sesskey)
            .append_pair("info", info);

        let safe_url = resolve_same_host_https_url(&self.session.base_url, ajax_url.as_str())
            .ok_or_else(|| {
                MoodleFetchError::Network("URL AJAX fora do domínio HTTPS do Moodle.".to_string())
            })?;

        let headers = self.ajax_headers()?;
        let resp = self
            .http
            .post(&safe_url)
            .headers(headers)
            .json(body)
            .send()
            .await
            .map_err(|err| {
                MoodleFetchError::Network(format!("Erro ao consultar endpoint AJAX do Moodle: {err}"))
            })?;

        let status = resp.status();
        if status.as_u16() == 401 || status.is_redirection() {
            return Err(MoodleFetchError::SessionExpired);
        }
        if status.as_u16() == 403 || status.as_u16() == 429 {
            return Err(MoodleFetchError::BlockedByWaf(format!(
                "O Moodle limitou a consulta (HTTP {}).",
                status.as_u16()
            )));
        }
        if !status.is_success() {
            return Ok(None);
        }

        let text = read_response_text_bounded(resp, MAX_RESPONSE_BYTES).await?;
        if looks_like_captcha_or_waf(&text) {
            return Err(MoodleFetchError::BlockedByWaf(
                "O Moodle exibiu verificação anti-bot/CAPTCHA. Sincronização interrompida."
                    .to_string(),
            ));
        }
        if looks_like_login_page(&text) {
            return Err(MoodleFetchError::SessionExpired);
        }

        Ok(Some(text))
    }

    /// Executa `GET` seguindo apenas redirects dentro do mesmo host HTTPS do Moodle.
    /// Qualquer redirect para `/login/` ou domínio externo (ex.: Microsoft Entra ID) retorna `SessionExpired`.
    pub async fn get_moodle_html(&self, target_url: &str) -> Result<String, MoodleFetchError> {
        let mut current = resolve_same_host_https_url(&self.session.base_url, target_url)
            .ok_or_else(|| {
                MoodleFetchError::Network("URL alvo fora do domínio HTTPS do Moodle.".to_string())
            })?;

        let headers = self.base_headers()?;

        for _ in 0..=MAX_REDIRECT_HOPS {
            let resp = self
                .http
                .get(&current)
                .headers(headers.clone())
                .send()
                .await
                .map_err(|err| {
                    MoodleFetchError::Network(format!("Erro de conexão com o Moodle: {err}"))
                })?;

            let status = resp.status();
            if status.is_redirection() {
                let loc = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                let lower_loc = loc.to_ascii_lowercase();
                if lower_loc.contains("/login/")
                    || lower_loc.contains("login.microsoftonline.com")
                    || lower_loc.contains("oauth")
                {
                    return Err(MoodleFetchError::SessionExpired);
                }
                let Some(next_url) = resolve_same_host_https_url(&current, loc) else {
                    // Redirect para outro domínio indica SSO/login externo.
                    return Err(MoodleFetchError::SessionExpired);
                };
                current = next_url;
                continue;
            }

            if status.as_u16() == 401 {
                return Err(MoodleFetchError::SessionExpired);
            }
            if status.as_u16() == 403 || status.as_u16() == 429 {
                return Err(MoodleFetchError::BlockedByWaf(format!(
                    "O Moodle recusou a requisição (HTTP {}). Aguarde alguns minutos ou use o modo 'Colar texto'.",
                    status.as_u16()
                )));
            }
            if !status.is_success() {
                return Err(MoodleFetchError::Network(format!(
                    "Moodle retornou HTTP {} ao acessar a página.",
                    status.as_u16()
                )));
            }

            let html = read_response_text_bounded(resp, MAX_RESPONSE_BYTES).await?;
            if looks_like_captcha_or_waf(&html) {
                return Err(MoodleFetchError::BlockedByWaf(
                    "O Moodle exibiu uma verificação anti-bot/CAPTCHA. A sincronização foi interrompida por segurança."
                        .to_string(),
                ));
            }
            if looks_like_login_page(&html) {
                return Err(MoodleFetchError::SessionExpired);
            }

            return Ok(html);
        }

        Err(MoodleFetchError::Network(
            "Muitos redirecionamentos ao acessar o Moodle.".to_string(),
        ))
    }

    pub fn base_url(&self) -> &str {
        &self.session.base_url
    }

    /// Verifica a sessão atual em `/my/`, detecta o `wwwroot` exato do Moodle e retorna `(sesskey, html_do_painel)`.
    pub async fn fetch_dashboard_and_sesskey(&mut self) -> Result<(String, String), MoodleFetchError> {
        let my_url = format!("{}/my/", self.session.base_url.trim_end_matches('/'));
        let html = self.get_moodle_html(&my_url).await?;
        let sesskey = extract_sesskey_from_html(&html).ok_or(MoodleFetchError::SessionExpired)?;
        if let Some(detected_root) = extract_wwwroot_from_html(&html, &self.session.base_url) {
            self.session.base_url = detected_root;
        }
        Ok((sesskey, html))
    }

    /// Busca a Linha do Tempo e os cursos ativos pelo endpoint AJAX interno do Moodle,
    /// com fallback automático para páginas HTML (`/calendar/view.php?view=upcoming` e `/my/courses.php`)
    /// caso o servidor retorne HTML ou bloqueie o endpoint AJAX.
    pub async fn fetch_ajax_timeline_and_courses(
        &self,
        sesskey: &str,
        dashboard_html: &str,
        reference_local: DateTime<FixedOffset>,
    ) -> Result<(Vec<MoodleActivity>, Vec<MoodleCourse>), MoodleFetchError> {
        let root = self.session.base_url.trim_end_matches('/');
        let now_ts = chrono::Utc::now().timestamp();
        // Inclui entregas vencidas nos últimos 14 dias + próximas entregas
        let timesort_from = now_ts - (14 * 24 * 3600);

        let body = json!([
            {
                "index": 0,
                "methodname": "core_calendar_get_action_events_by_timesort",
                "args": {
                    "limitnum": 50,
                    "timesortfrom": timesort_from,
                    "limittononsuspendedevents": true
                }
            },
            {
                "index": 1,
                "methodname": "core_course_get_enrolled_courses_by_timeline_classification",
                "args": {
                    "offset": 0,
                    "limit": 50,
                    "classification": "inprogress",
                    "sort": "fullname"
                }
            }
        ]);

        let mut timeline: Vec<MoodleActivity> = Vec::new();
        let mut courses: Vec<MoodleCourse> = Vec::new();
        let mut ajax_usable = false;

        if let Some(text) = self
            .post_ajax_batch(
                sesskey,
                "core_calendar_get_action_events_by_timesort",
                &body,
            )
            .await?
        {
            match parse_timeline_ajax_json(&text, &self.session.base_url) {
                Ok(items) => {
                    timeline = items;
                    ajax_usable = true;
                }
                Err(err) if err.starts_with("SESSION_EXPIRED:") => {
                    return Err(MoodleFetchError::SessionExpired);
                }
                Err(_) => {
                    ajax_usable = false;
                }
            }

            if ajax_usable {
                match parse_courses_ajax_json(&text, &self.session.base_url, 1) {
                    Ok(c) => courses = c,
                    Err(err) if err.starts_with("SESSION_EXPIRED:") => {
                        return Err(MoodleFetchError::SessionExpired);
                    }
                    Err(_) => {}
                }
            }
        }

        // Fallback 1 (Timeline): se o AJAX não trouxe JSON utilizável, lê `/calendar/view.php?view=upcoming`.
        if !ajax_usable {
            let upcoming_url = format!("{root}/calendar/view.php?view=upcoming");
            if let Ok(cal_html) = self.get_moodle_html(&upcoming_url).await {
                timeline = parse_upcoming_calendar_html(
                    &cal_html,
                    &self.session.base_url,
                    reference_local,
                );
            }
        }

        // Fallback 2 (Cursos): tenta classificação "all" via AJAX se disponível.
        if ajax_usable && courses.is_empty() {
            let fallback_body = json!([
                {
                    "index": 0,
                    "methodname": "core_course_get_enrolled_courses_by_timeline_classification",
                    "args": {
                        "offset": 0,
                        "limit": 30,
                        "classification": "all",
                        "sort": "fullname"
                    }
                }
            ]);
            if let Ok(Some(fb_text)) = self
                .post_ajax_batch(
                    sesskey,
                    "core_course_get_enrolled_courses_by_timeline_classification",
                    &fallback_body,
                )
                .await
            {
                match parse_courses_ajax_json(&fb_text, &self.session.base_url, 0) {
                    Ok(fb_courses) => courses = fb_courses,
                    Err(err) if err.starts_with("SESSION_EXPIRED:") => {
                        return Err(MoodleFetchError::SessionExpired);
                    }
                    Err(_) => {}
                }
            }
        }

        // Fallback 3 (Cursos via HTML): extrai de `/my/` e de `/my/courses.php` (Moodle 4.x).
        if courses.is_empty() {
            courses = parse_courses_from_dashboard_html(dashboard_html, &self.session.base_url);
        }
        if courses.is_empty() {
            let my_courses_url = format!("{root}/my/courses.php");
            if let Ok(courses_html) = self.get_moodle_html(&my_courses_url).await {
                courses = parse_courses_from_dashboard_html(&courses_html, &self.session.base_url);
            }
        }

        courses.truncate(MAX_COURSES_PER_SYNC);
        Ok((timeline, courses))
    }

    /// Busca eventos mensais do calendário (mês anterior, atual e próximo) em 1 único POST batch AJAX.
    /// Best-effort: erros parciais ou indisponibilidade retornam `Ok(Vec::new())`;
    /// apenas sessão expirada ou WAF/CAPTCHA propagam erro.
    pub async fn fetch_ajax_calendar_months(
        &self,
        sesskey: &str,
        reference_local: DateTime<FixedOffset>,
    ) -> Result<Vec<MoodleActivity>, MoodleFetchError> {
        let months = surrounding_year_months(reference_local);
        let payload = json!([
            {
                "index": 0,
                "methodname": "core_calendar_get_calendar_monthly_view",
                "args": { "year": months[0].0, "month": months[0].1 }
            },
            {
                "index": 1,
                "methodname": "core_calendar_get_calendar_monthly_view",
                "args": { "year": months[1].0, "month": months[1].1 }
            },
            {
                "index": 2,
                "methodname": "core_calendar_get_calendar_monthly_view",
                "args": { "year": months[2].0, "month": months[2].1 }
            }
        ]);

        let text = match self
            .post_ajax_batch(sesskey, "core_calendar_get_calendar_monthly_view", &payload)
            .await
        {
            Ok(Some(t)) => t,
            Ok(None) => return Ok(Vec::new()),
            Err(MoodleFetchError::SessionExpired) => return Err(MoodleFetchError::SessionExpired),
            Err(MoodleFetchError::BlockedByWaf(msg)) => {
                return Err(MoodleFetchError::BlockedByWaf(msg))
            }
            Err(_) => return Ok(Vec::new()),
        };

        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for idx in 0..3 {
            match parse_monthly_calendar_ajax_json(&text, &self.session.base_url, idx) {
                Ok(items) => {
                    for item in items {
                        if seen.insert(item.external_id.clone()) {
                            out.push(item);
                        }
                    }
                }
                Err(err) if err.starts_with("SESSION_EXPIRED:") => {
                    return Err(MoodleFetchError::SessionExpired);
                }
                Err(_) => continue,
            }
        }

        Ok(out)
    }

    /// Busca o estado de conclusão dos módulos via `core_course_get_state` (Moodle 4.x) em batches de até 10 cursos.
    /// Best-effort: em Moodle 3.x ou quando indisponível retorna mapa vazio.
    pub async fn fetch_ajax_courses_completion_state(
        &self,
        sesskey: &str,
        course_ids: &[u64],
    ) -> Result<HashMap<u64, CourseModuleState>, MoodleFetchError> {
        let mut states = HashMap::new();
        let limited: Vec<u64> = course_ids
            .iter()
            .copied()
            .filter(|&id| id > 0)
            .take(MAX_COURSES_PER_SYNC)
            .collect();
        if limited.is_empty() {
            return Ok(states);
        }

        for chunk in limited.chunks(COURSE_STATE_BATCH_SIZE) {
            let calls: Vec<serde_json::Value> = chunk
                .iter()
                .enumerate()
                .map(|(idx, &cid)| {
                    json!({
                        "index": idx,
                        "methodname": "core_course_get_state",
                        "args": { "courseid": cid }
                    })
                })
                .collect();
            let payload = serde_json::Value::Array(calls);

            let text = match self
                .post_ajax_batch(sesskey, "core_course_get_state", &payload)
                .await
            {
                Ok(Some(t)) => t,
                Ok(None) => continue,
                Err(MoodleFetchError::SessionExpired) => {
                    return Err(MoodleFetchError::SessionExpired)
                }
                Err(MoodleFetchError::BlockedByWaf(msg)) => {
                    return Err(MoodleFetchError::BlockedByWaf(msg))
                }
                Err(_) => continue,
            };

            for idx in 0..chunk.len() {
                match parse_course_state_ajax_json(&text, idx) {
                    Ok(map) => states.extend(map),
                    Err(err) if err.starts_with("SESSION_EXPIRED:") => {
                        return Err(MoodleFetchError::SessionExpired);
                    }
                    Err(_) => continue,
                }
            }
        }

        Ok(states)
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn moodle_session_debug_redacts_cookie_value() {
        let session = MoodleSession::new(
            "https://moodle.exemplo.edu.br".to_string(),
            "MoodleSession=super-secret-cookie-12345".to_string(),
        );
        let debug_output = format!("{session:?}");
        assert!(debug_output.contains("[REDACTED]"));
        assert!(!debug_output.contains("super-secret-cookie-12345"));
    }

    #[test]
    fn response_size_limit_rejects_payloads_above_2mb() {
        assert!(enforce_response_size_limit(MAX_RESPONSE_BYTES, MAX_RESPONSE_BYTES).is_ok());
        let err = enforce_response_size_limit(MAX_RESPONSE_BYTES + 1, MAX_RESPONSE_BYTES)
            .expect_err("payload acima de 2 MB deve falhar");
        assert!(err.to_string().contains("2 MB"));
    }

    #[test]
    fn surrounding_year_months_wraps_year_boundaries_correctly() {
        let brt = FixedOffset::west_opt(3 * 3600).unwrap();
        let jan = brt.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap();
        assert_eq!(
            surrounding_year_months(jan),
            [(2025, 12), (2026, 1), (2026, 2)]
        );
        let dec = brt.with_ymd_and_hms(2026, 12, 15, 12, 0, 0).unwrap();
        assert_eq!(
            surrounding_year_months(dec),
            [(2026, 11), (2026, 12), (2027, 1)]
        );
    }

    #[test]
    fn foreign_host_external_url_is_rejected_before_fetch() {
        let base = "https://moodle.exemplo.edu.br";
        assert!(resolve_same_host_https_url(
            base,
            "https://evil.example.com/mod/assign/view.php?id=123"
        )
        .is_none());
        assert!(resolve_same_host_https_url(
            base,
            "http://moodle.exemplo.edu.br/mod/assign/view.php?id=123"
        )
        .is_none());
        assert!(resolve_same_host_https_url(
            base,
            "https://moodle.exemplo.edu.br/mod/assign/view.php?id=123"
        )
        .is_some());
    }
}
