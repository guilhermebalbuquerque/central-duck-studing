use std::fmt;
use std::time::Duration;

use reqwest::{Client, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use shared::dto::{
    AuthResponse, BulkImportTasksRequest, BulkImportTasksResponse, CreateAssessmentRequest,
    CreateSemesterRequest, CreateSubjectRequest, CreateTaskRequest, ErrorResponse, LoginRequest,
    RegisterRequest, SessionInfo, SubjectAssessmentsResponse, SubjectDashboardItem,
    TodayDashboardResponse, UpdateAssessmentScoreRequest, UpdateTaskRequest, UserInfo,
};
use shared::grades::SubjectGradeSummary;
use shared::models::{Assessment, Semester, Task, TaskStatus};
use uuid::Uuid;

use crate::storage::normalize_base_url;

/// Timeout generoso para tolerar cold start da camada gratuita do Render (~30-55s).
const REQUEST_TIMEOUT_SECS: u64 = 65;

#[derive(Debug, Clone)]
pub enum ApiError {
    Unauthorized(String),
    Server(String),
    Network(String),
    InvalidUrl(String),
    Decode(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Unauthorized(msg)
            | ApiError::Server(msg)
            | ApiError::Network(msg)
            | ApiError::InvalidUrl(msg)
            | ApiError::Decode(msg) => write!(f, "{msg}"),
        }
    }
}

impl ApiError {
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, ApiError::Unauthorized(_))
    }
}

#[derive(Debug, Clone)]
pub struct ApiClient {
    base_url: String,
    http: Client,
    token: Option<String>,
}

impl ApiClient {
    pub fn new(base_url: impl AsRef<str>, token: Option<String>) -> Result<Self, ApiError> {
        let normalized = normalize_base_url(base_url.as_ref());
        if !(normalized.starts_with("http://") || normalized.starts_with("https://")) {
            return Err(ApiError::InvalidUrl(
                "A URL do servidor deve começar com http:// ou https://".to_string(),
            ));
        }

        let http = Client::builder()
            .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .build()
            .map_err(|err| {
                ApiError::Network(format!("Falha ao inicializar cliente HTTP: {err}"))
            })?;

        Ok(Self {
            base_url: normalized,
            http,
            token: token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()),
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn with_token(&self, token: Option<String>) -> Self {
        Self {
            base_url: self.base_url.clone(),
            http: self.http.clone(),
            token: token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()),
        }
    }

    fn endpoint(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn apply_auth(&self, builder: RequestBuilder) -> Result<RequestBuilder, ApiError> {
        match &self.token {
            Some(token) => Ok(builder.bearer_auth(token)),
            None => Err(ApiError::Unauthorized(
                "Sessão não autenticada. Faça login para continuar.".to_string(),
            )),
        }
    }

    fn map_network_error(err: reqwest::Error) -> ApiError {
        if err.is_timeout() {
            ApiError::Network(
                "Tempo esgotado ao aguardar o servidor (o servidor gratuito pode levar até 60s para acordar). Tente novamente."
                    .to_string(),
            )
        } else if err.is_connect() {
            ApiError::Network(
                "Não foi possível conectar ao servidor. Verifique a URL configurada e sua conexão."
                    .to_string(),
            )
        } else {
            ApiError::Network(format!("Erro de comunicação com o servidor: {err}"))
        }
    }

    async fn extract_error(resp: reqwest::Response) -> ApiError {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let parsed_message = serde_json::from_str::<ErrorResponse>(&body)
            .ok()
            .map(|e| e.error)
            .filter(|s| !s.trim().is_empty());

        if status == StatusCode::UNAUTHORIZED {
            let msg = parsed_message
                .unwrap_or_else(|| "Sessão expirada ou inválida. Faça login novamente.".to_string());
            return ApiError::Unauthorized(msg);
        }

        let message = parsed_message.unwrap_or_else(|| {
            if body.trim().is_empty() {
                format!("Erro retornado pelo servidor (HTTP {}).", status.as_u16())
            } else {
                format!("Erro HTTP {}: {}", status.as_u16(), body.trim())
            }
        });

        ApiError::Server(message)
    }

    async fn send_json<T: DeserializeOwned>(&self, builder: RequestBuilder) -> Result<T, ApiError> {
        let resp = builder.send().await.map_err(Self::map_network_error)?;
        if !resp.status().is_success() {
            return Err(Self::extract_error(resp).await);
        }

        resp.json::<T>().await.map_err(|err| {
            ApiError::Decode(format!("Resposta inesperada do servidor: {err}"))
        })
    }

    async fn send_empty(&self, builder: RequestBuilder) -> Result<(), ApiError> {
        let resp = builder.send().await.map_err(Self::map_network_error)?;
        if !resp.status().is_success() {
            return Err(Self::extract_error(resp).await);
        }
        Ok(())
    }

    pub async fn health(&self) -> Result<(), ApiError> {
        let req = self.http.get(self.endpoint("/health"));
        self.send_empty(req).await
    }

    pub async fn register(&self, payload: &RegisterRequest) -> Result<AuthResponse, ApiError> {
        let req = self
            .http
            .post(self.endpoint("/api/v1/auth/register"))
            .json(payload);
        self.send_json(req).await
    }

    pub async fn login(&self, payload: &LoginRequest) -> Result<AuthResponse, ApiError> {
        let req = self
            .http
            .post(self.endpoint("/api/v1/auth/login"))
            .json(payload);
        self.send_json(req).await
    }

    pub async fn logout(&self) -> Result<(), ApiError> {
        let req = self.apply_auth(self.http.post(self.endpoint("/api/v1/auth/logout")))?;
        self.send_empty(req).await
    }

    pub async fn me(&self) -> Result<UserInfo, ApiError> {
        let req = self.apply_auth(self.http.get(self.endpoint("/api/v1/auth/me")))?;
        self.send_json(req).await
    }

    pub async fn list_sessions(&self) -> Result<Vec<SessionInfo>, ApiError> {
        let req = self.apply_auth(self.http.get(self.endpoint("/api/v1/auth/sessions")))?;
        self.send_json(req).await
    }

    pub async fn revoke_session(&self, id: Uuid) -> Result<(), ApiError> {
        let req = self.apply_auth(
            self.http
                .delete(self.endpoint(&format!("/api/v1/auth/sessions/{id}"))),
        )?;
        self.send_empty(req).await
    }

    pub async fn get_today(&self) -> Result<TodayDashboardResponse, ApiError> {
        let req = self.apply_auth(self.http.get(self.endpoint("/api/v1/today")))?;
        self.send_json(req).await
    }

    pub async fn list_semesters(&self) -> Result<Vec<Semester>, ApiError> {
        let req = self.apply_auth(self.http.get(self.endpoint("/api/v1/semesters")))?;
        self.send_json(req).await
    }

    pub async fn create_semester(
        &self,
        payload: &CreateSemesterRequest,
    ) -> Result<Semester, ApiError> {
        let req = self.apply_auth(
            self.http
                .post(self.endpoint("/api/v1/semesters"))
                .json(payload),
        )?;
        self.send_json(req).await
    }

    pub async fn list_subjects(
        &self,
        semester_id: Option<Uuid>,
    ) -> Result<Vec<SubjectDashboardItem>, ApiError> {
        let mut req = self.apply_auth(self.http.get(self.endpoint("/api/v1/subjects")))?;
        if let Some(sid) = semester_id {
            req = req.query(&[("semester_id", sid.to_string())]);
        }
        self.send_json(req).await
    }

    pub async fn create_subject(
        &self,
        payload: &CreateSubjectRequest,
    ) -> Result<SubjectDashboardItem, ApiError> {
        let req = self.apply_auth(
            self.http
                .post(self.endpoint("/api/v1/subjects"))
                .json(payload),
        )?;
        self.send_json(req).await
    }

    pub async fn delete_subject(&self, id: Uuid) -> Result<(), ApiError> {
        let req =
            self.apply_auth(self.http.delete(self.endpoint(&format!("/api/v1/subjects/{id}"))))?;
        self.send_empty(req).await
    }

    pub async fn list_subject_assessments(
        &self,
        subject_id: Uuid,
    ) -> Result<SubjectAssessmentsResponse, ApiError> {
        let req = self.apply_auth(
            self.http
                .get(self.endpoint(&format!("/api/v1/subjects/{subject_id}/assessments"))),
        )?;
        self.send_json(req).await
    }

    pub async fn create_assessment(
        &self,
        payload: &CreateAssessmentRequest,
    ) -> Result<Assessment, ApiError> {
        let req = self.apply_auth(
            self.http
                .post(self.endpoint("/api/v1/assessments"))
                .json(payload),
        )?;
        self.send_json(req).await
    }

    pub async fn update_assessment_score(
        &self,
        id: Uuid,
        score: Option<f64>,
    ) -> Result<SubjectGradeSummary, ApiError> {
        let payload = UpdateAssessmentScoreRequest { score };
        let req = self.apply_auth(
            self.http
                .patch(self.endpoint(&format!("/api/v1/assessments/{id}/score")))
                .json(&payload),
        )?;
        self.send_json(req).await
    }

    pub async fn delete_assessment(&self, id: Uuid) -> Result<(), ApiError> {
        let req = self.apply_auth(
            self.http
                .delete(self.endpoint(&format!("/api/v1/assessments/{id}"))),
        )?;
        self.send_empty(req).await
    }

    pub async fn list_tasks(
        &self,
        subject_id: Option<Uuid>,
        status: Option<TaskStatus>,
    ) -> Result<Vec<Task>, ApiError> {
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(sid) = subject_id {
            params.push(("subject_id", sid.to_string()));
        }
        if let Some(st) = status {
            let status_str = match st {
                TaskStatus::Todo => "todo",
                TaskStatus::InProgress => "in_progress",
                TaskStatus::Done => "done",
            };
            params.push(("status", status_str.to_string()));
        }

        let mut req = self.apply_auth(self.http.get(self.endpoint("/api/v1/tasks")))?;
        if !params.is_empty() {
            req = req.query(&params);
        }
        self.send_json(req).await
    }

    pub async fn create_task(&self, payload: &CreateTaskRequest) -> Result<Task, ApiError> {
        let req = self.apply_auth(
            self.http
                .post(self.endpoint("/api/v1/tasks"))
                .json(payload),
        )?;
        self.send_json(req).await
    }

    pub async fn bulk_import_tasks(
        &self,
        payload: &BulkImportTasksRequest,
    ) -> Result<BulkImportTasksResponse, ApiError> {
        let req = self.apply_auth(
            self.http
                .post(self.endpoint("/api/v1/tasks/import"))
                .json(payload),
        )?;
        self.send_json(req).await
    }

    pub async fn update_task(
        &self,
        id: Uuid,
        payload: &UpdateTaskRequest,
    ) -> Result<Task, ApiError> {
        let req = self.apply_auth(
            self.http
                .patch(self.endpoint(&format!("/api/v1/tasks/{id}")))
                .json(payload),
        )?;
        self.send_json(req).await
    }

    pub async fn delete_task(&self, id: Uuid) -> Result<(), ApiError> {
        let req =
            self.apply_auth(self.http.delete(self.endpoint(&format!("/api/v1/tasks/{id}"))))?;
        self.send_empty(req).await
    }
}
