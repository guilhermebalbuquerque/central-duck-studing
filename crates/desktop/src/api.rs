use std::fmt;
use std::time::Duration;

use reqwest::{Client, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use url::Url;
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

/// Limites conservadores de fatiamento automático (Solução 3): mantêm a proteção da API
/// (100 itens / 256 KB por requisição) enquanto permitem importar/atualizar lotes grandes em 1 clique.
pub const IMPORT_BATCH_MAX_ITEMS: usize = 40;
pub const IMPORT_BATCH_MAX_BYTES: usize = 180 * 1024;

/// Divide uma lista grande de tarefas em lotes respeitando simultaneamente o teto de itens
/// e o teto estimado de bytes JSON por requisição.
pub fn split_import_batches(
    items: Vec<CreateTaskRequest>,
    max_items: usize,
    max_bytes: usize,
) -> Vec<Vec<CreateTaskRequest>> {
    let cap_items = max_items.max(1);
    let cap_bytes = max_bytes.max(1024);
    let mut batches: Vec<Vec<CreateTaskRequest>> = Vec::new();
    let mut current: Vec<CreateTaskRequest> = Vec::new();
    let mut current_bytes: usize = 64;

    for item in items {
        let item_bytes = serde_json::to_vec(&item).map(|v| v.len()).unwrap_or(512) + 2;
        if !current.is_empty()
            && (current.len() >= cap_items || current_bytes + item_bytes > cap_bytes)
        {
            batches.push(current);
            current = Vec::new();
            current_bytes = 64;
        }
        current_bytes += item_bytes;
        current.push(item);
    }

    if !current.is_empty() {
        batches.push(current);
    }

    batches
}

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
    pub fn validate_base_url(base_url: &str) -> Result<String, ApiError> {
        let normalized = normalize_base_url(base_url);
        let parsed = Url::parse(&normalized).map_err(|_| {
            ApiError::InvalidUrl(
                "A URL do servidor é inválida. Use https://... (ou http://127.0.0.1:8080 localmente)."
                    .to_string(),
            )
        })?;

        let host = parsed.host_str().unwrap_or("");
        if host.is_empty() {
            return Err(ApiError::InvalidUrl(
                "A URL do servidor precisa informar um endereço válido.".to_string(),
            ));
        }

        match parsed.scheme() {
            "https" => Ok(normalized),
            "http" => {
                let is_loopback = host.eq_ignore_ascii_case("localhost")
                    || host == "127.0.0.1"
                    || host == "::1"
                    || host == "[::1]";
                if is_loopback {
                    Ok(normalized)
                } else {
                    Err(ApiError::InvalidUrl(
                        "Para servidores remotos, use HTTPS (https://) para proteger seu token de sessão."
                            .to_string(),
                    ))
                }
            }
            _ => Err(ApiError::InvalidUrl(
                "A URL do servidor deve começar com https:// (ou http://localhost para testes locais)."
                    .to_string(),
            )),
        }
    }

    pub fn new(base_url: impl AsRef<str>, token: Option<String>) -> Result<Self, ApiError> {
        let normalized = Self::validate_base_url(base_url.as_ref())?;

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

    /// Envia qualquer quantidade de tarefas automaticamente em lotes seguros (até 40 itens / ~180 KB),
    /// preservando a proteção do servidor contra requisições gigantes.
    pub async fn bulk_import_tasks_chunked(
        &self,
        items: Vec<CreateTaskRequest>,
        update_existing: bool,
    ) -> Result<BulkImportTasksResponse, ApiError> {
        let batches = split_import_batches(items, IMPORT_BATCH_MAX_ITEMS, IMPORT_BATCH_MAX_BYTES);
        let mut all_created = Vec::new();
        let mut all_updated = Vec::new();
        let mut total_skipped = 0usize;

        for (idx, batch) in batches.into_iter().enumerate() {
            let payload = BulkImportTasksRequest {
                items: batch,
                update_existing,
            };
            match self.bulk_import_tasks(&payload).await {
                Ok(mut resp) => {
                    all_created.append(&mut resp.created);
                    all_updated.append(&mut resp.updated);
                    total_skipped += resp.skipped_duplicates;
                }
                Err(err) => {
                    let saved = all_created.len() + all_updated.len();
                    if saved > 0 {
                        return Err(ApiError::Server(format!(
                            "Erro no lote {} ({err}). {saved} tarefa(s) dos lotes anteriores já foram salvas com segurança; tente novamente para concluir o restante.",
                            idx + 1
                        )));
                    }
                    return Err(err);
                }
            }
        }

        Ok(BulkImportTasksResponse {
            created: all_created,
            updated: all_updated,
            skipped_duplicates: total_skipped,
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_client_allows_loopback_http_and_remote_https_but_blocks_remote_http() {
        assert!(ApiClient::validate_base_url("http://127.0.0.1:8080").is_ok());
        assert!(ApiClient::validate_base_url("http://localhost:8080/").is_ok());
        assert!(ApiClient::validate_base_url("https://central-duck-studing-api.onrender.com").is_ok());

        assert!(ApiClient::validate_base_url("http://central-duck-studing-api.onrender.com").is_err());
        assert!(ApiClient::validate_base_url("http://example.com").is_err());
        assert!(ApiClient::validate_base_url("ftp://example.com").is_err());
    }

    #[test]
    fn split_import_batches_respects_item_and_byte_limits() {
        let make_item = |i: usize, desc_len: usize| CreateTaskRequest {
            subject_id: None,
            assessment_id: None,
            title: format!("Atividade {i}"),
            description: (desc_len > 0).then(|| "a".repeat(desc_len)),
            kind: shared::models::TaskKind::Delivery,
            status: TaskStatus::Todo,
            due_at: None,
            effort: 3,
            manual_boost: 0,
            external_source: Some("moodle".to_string()),
            external_id: Some(format!("cmid:{i}")),
            external_url: None,
        };

        let items_105: Vec<_> = (0..105).map(|i| make_item(i, 0)).collect();
        let chunks = split_import_batches(items_105, 40, 180 * 1024);
        let lens: Vec<usize> = chunks.iter().map(Vec::len).collect();
        assert_eq!(lens, vec![40, 40, 25]);

        // Descrições grandes devem respeitar o teto de bytes antes de atingir 40 itens
        let big_items: Vec<_> = (0..10).map(|i| make_item(i, 10_000)).collect();
        let byte_chunks = split_import_batches(big_items, 40, 25_000);
        assert!(byte_chunks.len() >= 5);
        assert!(byte_chunks.iter().all(|c| !c.is_empty() && c.len() <= 2));
    }
}
