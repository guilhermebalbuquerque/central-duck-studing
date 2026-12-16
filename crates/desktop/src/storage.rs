use std::net::IpAddr;
use std::path::PathBuf;

use keyring::{Entry, Error as KeyringError};
use url::Url;

pub const KEYRING_SERVICE: &str = "central-duck-studing";
pub const SESSION_TOKEN_KEY: &str = "session_token";
const API_BASE_URL_KEY: &str = "api_base_url";
const THEME_MODE_KEY: &str = "theme_mode";
const MOODLE_BASE_URL_KEY: &str = "moodle_base_url";
const MOODLE_COOKIES_KEY: &str = "moodle_session_cookies";
pub const DEFAULT_API_BASE_URL: &str = "http://127.0.0.1:8080";

fn session_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, SESSION_TOKEN_KEY)
        .map_err(|err| format!("Falha ao acessar o cofre do sistema: {err}"))
}

fn api_url_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, API_BASE_URL_KEY)
        .map_err(|err| format!("Falha ao acessar configurações no cofre do sistema: {err}"))
}

fn moodle_url_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, MOODLE_BASE_URL_KEY)
        .map_err(|err| format!("Falha ao acessar a URL do Moodle no cofre: {err}"))
}

fn moodle_cookies_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, MOODLE_COOKIES_KEY)
        .map_err(|err| format!("Falha ao acessar a sessão do Moodle no cofre: {err}"))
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

/// Valida e normaliza a URL base do Moodle: exige `https://`, domínio público (não loopback/IP privado)
/// e remove query/fragment/barra final para evitar vazamento de cookies ou SSRF local.
pub fn validate_moodle_base_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Informe a URL do Moodle (ex.: https://moodle.suafaculdade.edu.br).".to_string());
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("A URL do Moodle contém espaços ou caracteres inválidos.".to_string());
    }

    let parsed = Url::parse(trimmed)
        .map_err(|_| "URL do Moodle inválida. Use o formato https://moodle.exemplo.edu.br".to_string())?;

    if parsed.scheme() != "https" {
        return Err("A URL do Moodle precisa usar HTTPS (https://) para proteger sua sessão.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("A URL do Moodle não deve conter usuário ou senha embutidos.".to_string());
    }

    let Some(host) = parsed.host_str() else {
        return Err("A URL do Moodle precisa informar um domínio válido.".to_string());
    };
    if is_disallowed_moodle_host(host) {
        return Err("Endereço local ou privado não é permitido como URL do Moodle.".to_string());
    }

    let raw_path = parsed.path().trim_end_matches('/');
    let clean_path = strip_moodle_internal_path(raw_path);
    let port_part = parsed
        .port()
        .map(|p| format!(":{p}"))
        .unwrap_or_default();

    if clean_path.is_empty() || clean_path == "/" {
        Ok(format!("https://{host}{port_part}"))
    } else {
        Ok(format!("https://{host}{port_part}{clean_path}"))
    }
}

/// Remove caminhos internos comuns do Moodle caso o usuário cole uma URL já dentro do Painel,
/// curso ou tela de login (ex.: `.../my/`, `.../my/courses.php`, `.../course/view.php`),
/// preservando eventual subdiretório real da instalação (ex.: `.../ava/my/` -> `.../ava`).
fn strip_moodle_internal_path(path: &str) -> String {
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segments.is_empty() {
        return String::new();
    }

    let internal_roots = [
        "my",
        "login",
        "course",
        "mod",
        "calendar",
        "user",
        "grade",
        "admin",
        "lib",
        "index.php",
    ];

    let cut_idx = segments
        .iter()
        .position(|seg| {
            let lower = seg.to_ascii_lowercase();
            internal_roots.iter().any(|root| lower == *root)
        })
        .unwrap_or(segments.len());

    if cut_idx == 0 {
        String::new()
    } else {
        format!("/{}", segments[..cut_idx].join("/"))
    }
}

fn is_disallowed_moodle_host(host: &str) -> bool {
    let lower = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if lower.is_empty()
        || lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || !lower.contains('.')
    {
        return true;
    }

    if let Ok(ip) = lower.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_multicast()
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
    }

    false
}

/// Valida e abre uma URL externa `https://` usando o navegador padrão do SO sem passar por shell (`cmd.exe`).
pub fn validate_external_https_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 2048
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Link externo inválido.".to_string());
    }
    let parsed = Url::parse(trimmed).map_err(|_| "Link externo inválido.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Somente links HTTPS podem ser abertos automaticamente.".to_string());
    }
    let Some(host) = parsed.host_str() else {
        return Err("Link externo sem domínio válido.".to_string());
    };
    if is_disallowed_moodle_host(host) {
        return Err("Links para endereços locais não são abertos automaticamente.".to_string());
    }
    Ok(parsed.to_string())
}

pub fn open_external_https_url(raw: &str) -> Result<(), String> {
    let safe_url = validate_external_https_url(raw)?;
    open::that_detached(&safe_url)
        .map_err(|err| format!("Não foi possível abrir o link no navegador: {err}"))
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

/// Lê a URL base do Moodle salva no cofre do SO.
pub fn load_moodle_base_url() -> Option<String> {
    let entry = moodle_url_entry().ok()?;
    match entry.get_password() {
        Ok(val) => validate_moodle_base_url(&val).ok(),
        Err(_) => None,
    }
}

/// Salva a URL base do Moodle validada no cofre do SO.
pub fn save_moodle_base_url(url: &str) -> Result<String, String> {
    let normalized = validate_moodle_base_url(url)?;
    let entry = moodle_url_entry()?;
    entry
        .set_password(&normalized)
        .map_err(|err| format!("Não foi possível salvar a URL do Moodle no cofre: {err}"))?;
    Ok(normalized)
}

/// Lê os cookies de sessão do domínio Moodle armazenados exclusivamente no cofre do SO.
pub fn load_moodle_cookies() -> Result<Option<String>, String> {
    let entry = moodle_cookies_entry()?;
    match entry.get_password() {
        Ok(value) => {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed))
            }
        }
        Err(KeyringError::NoEntry) => Ok(None),
        Err(err) => Err(format!("Não foi possível ler a sessão Moodle no cofre: {err}")),
    }
}

/// Salva os cookies de sessão do domínio Moodle no cofre do SO.
pub fn save_moodle_cookies(cookie_header: &str) -> Result<(), String> {
    let trimmed = cookie_header.trim();
    if trimmed.is_empty() {
        return Err("Sessão Moodle vazia não pode ser salva.".to_string());
    }
    let entry = moodle_cookies_entry()?;
    entry
        .set_password(trimmed)
        .map_err(|err| format!("Não foi possível salvar a sessão Moodle no cofre: {err}"))
}

/// Remove os cookies salvos do Moodle no cofre do SO.
pub fn clear_moodle_cookies() -> Result<(), String> {
    let entry = moodle_cookies_entry()?;
    match entry.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(err) => Err(format!("Não foi possível limpar a sessão Moodle no cofre: {err}")),
    }
}

/// Retorna o diretório isolado exclusivo do app para o perfil de navegador usado no login Microsoft.
pub fn moodle_browser_profile_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "Variável LOCALAPPDATA não encontrada no Windows.".to_string())?;

    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .ok_or_else(|| "Diretório HOME não encontrado para perfil isolado.".to_string())?;

    Ok(base.join("central-duck-studing").join("moodle-browser"))
}

/// Remove o diretório de perfil isolado do navegador ao desconectar o Moodle.
pub fn clear_moodle_browser_profile() -> Result<(), String> {
    let dir = moodle_browser_profile_dir()?;
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|err| format!("Não foi possível remover o perfil local do navegador: {err}"))?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moodle_base_url_requires_https_and_rejects_local_or_private_hosts() {
        assert_eq!(
            validate_moodle_base_url("https://moodle.exemplo.edu.br/").unwrap(),
            "https://moodle.exemplo.edu.br"
        );
        assert_eq!(
            validate_moodle_base_url("https://moodle.exemplo.edu.br/my/").unwrap(),
            "https://moodle.exemplo.edu.br"
        );
        assert_eq!(
            validate_moodle_base_url("https://moodle.exemplo.edu.br/my/courses.php").unwrap(),
            "https://moodle.exemplo.edu.br"
        );
        assert_eq!(
            validate_moodle_base_url("https://moodle.exemplo.edu.br/course/view.php?id=12").unwrap(),
            "https://moodle.exemplo.edu.br"
        );
        assert_eq!(
            validate_moodle_base_url("https://moodle.exemplo.edu.br/ava/").unwrap(),
            "https://moodle.exemplo.edu.br/ava"
        );
        assert_eq!(
            validate_moodle_base_url("https://moodle.exemplo.edu.br/ava/my/").unwrap(),
            "https://moodle.exemplo.edu.br/ava"
        );

        assert!(validate_moodle_base_url("http://moodle.exemplo.edu.br").is_err());
        assert!(validate_moodle_base_url("file:///etc/passwd").is_err());
        assert!(validate_moodle_base_url("https://localhost/moodle").is_err());
        assert!(validate_moodle_base_url("https://127.0.0.1/moodle").is_err());
        assert!(validate_moodle_base_url("https://192.168.1.10/moodle").is_err());
        assert!(validate_moodle_base_url("https://user:pass@moodle.exemplo.edu.br").is_err());
    }

    #[test]
    fn external_https_url_validator_blocks_command_injection_and_non_https_schemes() {
        assert!(
            validate_external_https_url("https://moodle.exemplo.edu.br/mod/assign/view.php?id=12")
                .is_ok()
        );
        assert!(validate_external_https_url("javascript:alert(1)").is_err());
        assert!(validate_external_https_url("http://moodle.exemplo.edu.br").is_err());
        assert!(validate_external_https_url("https://moodle.exemplo.edu.br/a & calc.exe").is_err());
        assert!(validate_external_https_url("https://127.0.0.1/admin").is_err());
    }
}
