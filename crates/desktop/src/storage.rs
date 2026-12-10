use keyring::{Entry, Error as KeyringError};

pub const KEYRING_SERVICE: &str = "central-duck-studing";
pub const SESSION_TOKEN_KEY: &str = "session_token";
const API_BASE_URL_KEY: &str = "api_base_url";
const THEME_MODE_KEY: &str = "theme_mode";
pub const DEFAULT_API_BASE_URL: &str = "http://127.0.0.1:8080";

fn session_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, SESSION_TOKEN_KEY)
        .map_err(|err| format!("Falha ao acessar o cofre do sistema: {err}"))
}

fn api_url_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, API_BASE_URL_KEY)
        .map_err(|err| format!("Falha ao acessar configurações no cofre do sistema: {err}"))
}

/// Normaliza a URL base removendo espaços e barras finais.
pub fn normalize_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_API_BASE_URL.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Retorna a URL base inicial da API:
/// 1. Variável de ambiente `API_BASE_URL` (se definida e não vazia)
/// 2. Última URL salva no cofre do SO (se existir)
/// 3. Padrão local `http://127.0.0.1:8080`
pub fn initial_api_base_url() -> String {
    if let Ok(env_url) = std::env::var("API_BASE_URL") {
        let trimmed = env_url.trim();
        if !trimmed.is_empty() {
            return normalize_base_url(trimmed);
        }
    }

    if let Ok(Some(saved)) = load_api_base_url() {
        return normalize_base_url(&saved);
    }

    DEFAULT_API_BASE_URL.to_string()
}

/// Lê a URL base da API salva anteriormente no cofre do SO.
pub fn load_api_base_url() -> Result<Option<String>, String> {
    let entry = api_url_entry()?;
    match entry.get_password() {
        Ok(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(normalize_base_url(trimmed)))
            }
        }
        Err(KeyringError::NoEntry) => Ok(None),
        Err(err) => Err(format!("Não foi possível ler a URL salva: {err}")),
    }
}

/// Salva a URL base da API no cofre do SO (sem arquivos de texto soltos).
pub fn save_api_base_url(url: &str) -> Result<(), String> {
    let normalized = normalize_base_url(url);
    let entry = api_url_entry()?;
    entry
        .set_password(&normalized)
        .map_err(|err| format!("Não foi possível salvar a URL do servidor: {err}"))
}

/// Lê o token de sessão armazenado no cofre seguro do sistema operacional
/// (Windows Credential Manager, Linux Secret Service ou macOS Keychain).
pub fn load_session_token() -> Result<Option<String>, String> {
    let entry = session_entry()?;
    match entry.get_password() {
        Ok(token) => {
            let trimmed = token.trim().to_string();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed))
            }
        }
        Err(KeyringError::NoEntry) => Ok(None),
        Err(err) => Err(format!(
            "Não foi possível ler o token no cofre do sistema: {err}"
        )),
    }
}

/// Armazena o token de sessão exclusivamente no cofre seguro do sistema operacional.
pub fn save_session_token(token: &str) -> Result<(), String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err("Token de sessão vazio não pode ser armazenado.".to_string());
    }
    let entry = session_entry()?;
    entry.set_password(trimmed).map_err(|err| {
        format!("Não foi possível salvar o token no cofre do sistema: {err}")
    })
}

/// Remove o token de sessão do cofre seguro do sistema operacional.
pub fn clear_session_token() -> Result<(), String> {
    let entry = session_entry()?;
    match entry.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(err) => Err(format!(
            "Não foi possível remover o token do cofre do sistema: {err}"
        )),
    }
}

/// Lê a preferência de tema (`true` = claro, `false` = escuro). Padrão: escuro (`false`).
pub fn load_theme_is_light() -> bool {
    let Ok(entry) = Entry::new(KEYRING_SERVICE, THEME_MODE_KEY) else {
        return false;
    };
    matches!(entry.get_password().as_deref(), Ok("light"))
}

/// Salva a preferência de tema no cofre do sistema.
pub fn save_theme_is_light(is_light: bool) {
    if let Ok(entry) = Entry::new(KEYRING_SERVICE, THEME_MODE_KEY) {
        let val = if is_light { "light" } else { "dark" };
        let _ = entry.set_password(val);
    }
}

/// Gera um nome amigável padrão para o dispositivo com base no hostname e SO.
pub fn default_device_name() -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let os_label = match std::env::consts::OS {
        "windows" => "Windows",
        "linux" => "Linux",
        "macos" => "macOS",
        other => other,
    };

    let raw = match host {
        Some(name) => format!("{name} ({os_label})"),
        None => format!("Desktop ({os_label})"),
    };

    raw.chars().take(80).collect()
}
