use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use reqwest::Client;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use url::Url;
use uuid::Uuid;

use crate::moodle_sync::client::MoodleSession;
use crate::storage::moodle_browser_profile_dir;

const LOGIN_TIMEOUT_SECS: u64 = 180;
const POLL_INTERVAL_MS: u64 = 700;

struct BrowserGuard {
    child: Child,
    ephemeral_dir: Option<PathBuf>,
}

impl BrowserGuard {
    fn has_exited(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

impl Drop for BrowserGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(dir) = &self.ephemeral_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[derive(Debug, Deserialize)]
struct CdpTarget {
    #[serde(default, rename = "type")]
    target_type: String,
    #[serde(default)]
    url: String,
    #[serde(default, rename = "webSocketDebuggerUrl")]
    ws_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CdpCookie {
    name: String,
    value: String,
    #[serde(default)]
    domain: String,
}

/// Descobre um navegador Chromium instalado no SO (Edge/Chrome/Brave/Chromium).
pub fn find_chromium_browser() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<PathBuf> = Vec::new();
        for env_key in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(root) = std::env::var_os(env_key).map(PathBuf::from) {
                candidates.push(root.join("Microsoft/Edge/Application/msedge.exe"));
                candidates.push(root.join("Google/Chrome/Application/chrome.exe"));
                candidates.push(root.join("BraveSoftware/Brave-Browser/Application/brave.exe"));
                candidates.push(root.join("Chromium/Application/chrome.exe"));
            }
        }
        for path in candidates {
            if path.is_file() {
                return Some(path);
            }
        }
        find_in_path(&["msedge.exe", "chrome.exe", "brave.exe"])
    }

    #[cfg(not(target_os = "windows"))]
    {
        let names = [
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "microsoft-edge-stable",
            "brave-browser",
        ];
        if let Some(found) = find_in_path(&names) {
            return Some(found);
        }
        for dir in ["/usr/bin", "/usr/local/bin", "/snap/bin"] {
            for name in names {
                let p = Path::new(dir).join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }
}

fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn pick_ephemeral_loopback_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|err| format!("Não foi possível reservar porta local para login assistido: {err}"))?;
    let port = listener
        .local_addr()
        .map_err(|err| format!("Falha ao obter porta local: {err}"))?
        .port();
    drop(listener);
    Ok(port)
}

fn prepare_profile_dir(ephemeral: bool) -> Result<(PathBuf, Option<PathBuf>), String> {
    if ephemeral {
        let dir = std::env::temp_dir().join(format!("central-duck-moodle-{}", Uuid::new_v4()));
        create_private_dir(&dir)?;
        Ok((dir.clone(), Some(dir)))
    } else {
        let dir = moodle_browser_profile_dir()?;
        create_private_dir(&dir)?;
        Ok((dir, None))
    }
}

fn create_private_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|err| format!("Falha ao preparar perfil isolado do navegador: {err}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }

    Ok(())
}

/// Abre uma janela isolada do navegador local para o usuário fazer Login Microsoft oficial no Moodle,
/// captura exclusivamente os cookies do domínio do Moodle via CDP em `127.0.0.1` e fecha a janela.
pub async fn authenticate_via_browser(
    moodle_base_url: &str,
    ephemeral_profile: bool,
) -> Result<MoodleSession, String> {
    let parsed_base = Url::parse(moodle_base_url)
        .map_err(|_| "URL do Moodle inválida para login assistido.".to_string())?;
    let moodle_host = parsed_base
        .host_str()
        .ok_or_else(|| "URL do Moodle sem domínio válido.".to_string())?
        .to_ascii_lowercase();

    let browser_bin = find_chromium_browser().ok_or_else(|| {
        "Nenhum navegador Chromium (Edge, Chrome, Chromium ou Brave) foi encontrado neste PC. Use o modo 'Colar texto' ou instale o Edge/Chrome.".to_string()
    })?;

    let port = pick_ephemeral_loopback_port()?;
    let (profile_dir, ephemeral_cleanup) = prepare_profile_dir(ephemeral_profile)?;
    let start_url = format!("{}/my/", moodle_base_url.trim_end_matches('/'));

    // Nunca passamos `--remote-allow-origins=*` (previne Cross-Origin WebSocket Hijacking no CDP).
    let child = Command::new(&browser_bin)
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--remote-debugging-address=127.0.0.1")
        .arg(format!("--remote-debugging-port={port}"))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--new-window")
        .arg(&start_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("Falha ao abrir o navegador para login Microsoft: {err}"))?;

    let mut guard = BrowserGuard {
        child,
        ephemeral_dir: ephemeral_cleanup,
    };

    let cdp_http = Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|err| format!("Falha ao inicializar cliente local CDP: {err}"))?;

    let list_url = format!("http://127.0.0.1:{port}/json/list");
    let deadline = Instant::now() + Duration::from_secs(LOGIN_TIMEOUT_SECS);

    while Instant::now() < deadline {
        if guard.has_exited() {
            return Err(
                "Login cancelado: a janela do navegador foi fechada antes de concluir o acesso ao Moodle."
                    .to_string(),
            );
        }

        if let Ok(resp) = cdp_http.get(&list_url).send().await {
            if let Ok(targets) = resp.json::<Vec<CdpTarget>>().await {
                for target in targets {
                    if target.target_type != "page" {
                        continue;
                    }
                    if !is_authenticated_moodle_page_url(&target.url, &moodle_host) {
                        continue;
                    }
                    let Some(ws_url) = target.ws_url else {
                        continue;
                    };
                    if let Ok(Some(cookie_header)) =
                        try_extract_moodle_cookies_via_cdp(&ws_url, moodle_base_url, &moodle_host)
                            .await
                    {
                        // Tenta fechar o navegador gentilmente; `Drop` garante o encerramento final.
                        let _ = try_close_browser_via_cdp(&ws_url).await;
                        drop(guard);
                        return Ok(MoodleSession::new(
                            moodle_base_url.to_string(),
                            cookie_header,
                        ));
                    }
                }
            }
        }

        tokio::time::sleep(Duration::from_millis(POLL_INTERVAL_MS)).await;
    }

    Err("Tempo limite de 3 minutos atingido aguardando o login Microsoft no Moodle. Tente novamente.".to_string())
}

fn is_authenticated_moodle_page_url(page_url: &str, moodle_host: &str) -> bool {
    let Ok(parsed) = Url::parse(page_url) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    if !host.eq_ignore_ascii_case(moodle_host) {
        return false;
    }
    let path = parsed.path().to_ascii_lowercase();
    !path.contains("/login/") && !path.contains("/auth/")
}

async fn try_extract_moodle_cookies_via_cdp(
    ws_url: &str,
    moodle_base_url: &str,
    moodle_host: &str,
) -> Result<Option<String>, String> {
    if !ws_url.starts_with("ws://127.0.0.1:") {
        return Err("Endpoint CDP fora de loopback bloqueado.".to_string());
    }

    let (mut ws, _) = tokio_tungstenite::connect_async(ws_url)
        .await
        .map_err(|err| format!("Falha ao conectar no CDP local: {err}"))?;

    // 1. Confirma que a página já possui `M.cfg.sesskey` válido (login concluído).
    let sesskey_resp = cdp_call(
        &mut ws,
        1,
        "Runtime.evaluate",
        json!({
            "expression": "String((window.M && window.M.cfg && window.M.cfg.sesskey) || '')",
            "returnByValue": true
        }),
    )
    .await?;

    let sesskey = sesskey_resp
        .pointer("/result/value")
        .and_then(Value::as_str)
        .unwrap_or("");
    if sesskey.len() < 6 {
        let _ = ws.close(None).await;
        return Ok(None);
    }

    // 2. Captura SOMENTE cookies pertencentes à URL do Moodle (nunca cookies Microsoft).
    let cookies_resp = cdp_call(
        &mut ws,
        2,
        "Network.getCookies",
        json!({ "urls": [moodle_base_url] }),
    )
    .await?;

    let _ = ws.close(None).await;

    let raw_cookies = cookies_resp
        .get("cookies")
        .cloned()
        .unwrap_or(Value::Array(Vec::new()));
    let cookies: Vec<CdpCookie> = serde_json::from_value(raw_cookies).unwrap_or_default();

    let header = build_filtered_moodle_cookie_header(&cookies, moodle_host);
    Ok(header)
}

async fn try_close_browser_via_cdp(ws_url: &str) -> Result<(), String> {
    if !ws_url.starts_with("ws://127.0.0.1:") {
        return Ok(());
    }
    if let Ok((mut ws, _)) = tokio_tungstenite::connect_async(ws_url).await {
        let _ = cdp_call(&mut ws, 99, "Browser.close", json!({})).await;
        let _ = ws.close(None).await;
    }
    Ok(())
}

async fn cdp_call<S>(
    ws: &mut S,
    id: u64,
    method: &str,
    params: Value,
) -> Result<Value, String>
where
    S: futures_util::Stream<
            Item = Result<WsMessage, tokio_tungstenite::tungstenite::Error>,
        > + futures_util::Sink<WsMessage, Error = tokio_tungstenite::tungstenite::Error>
        + Unpin,
{
    let req = json!({
        "id": id,
        "method": method,
        "params": params
    });
    ws.send(WsMessage::Text(req.to_string().into()))
        .await
        .map_err(|err| format!("Erro ao enviar comando CDP: {err}"))?;

    let timeout = Duration::from_secs(5);
    let fut = async {
        while let Some(msg) = ws.next().await {
            let msg = msg.map_err(|err| format!("Erro ao ler resposta CDP: {err}"))?;
            let WsMessage::Text(txt) = msg else {
                continue;
            };
            let parsed: Value = serde_json::from_str(&txt)
                .map_err(|err| format!("JSON CDP inválido: {err}"))?;
            if parsed.get("id").and_then(Value::as_u64) == Some(id) {
                if let Some(err_obj) = parsed.get("error") {
                    return Err(format!("Erro CDP em {method}: {err_obj}"));
                }
                return Ok(parsed.get("result").cloned().unwrap_or(Value::Null));
            }
        }
        Err("Conexão CDP encerrada antes da resposta.".to_string())
    };

    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| format!("Tempo esgotado em comando CDP {method}."))?
}

fn build_filtered_moodle_cookie_header(cookies: &[CdpCookie], moodle_host: &str) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut has_moodle_session = false;

    for c in cookies {
        if !cookie_domain_matches_moodle_host(&c.domain, moodle_host) {
            continue;
        }
        if c.name.is_empty()
            || c.name.chars().any(|ch| ch.is_control() || ch == ';' || ch == '=')
            || c.value.chars().any(|ch| ch.is_control() || ch == ';')
        {
            continue;
        }
        if c.name.to_ascii_lowercase().contains("moodlesession") {
            has_moodle_session = true;
        }
        parts.push(format!("{}={}", c.name, c.value));
    }

    if parts.is_empty() || !has_moodle_session {
        return None;
    }

    Some(parts.join("; "))
}

pub fn cookie_domain_matches_moodle_host(cookie_domain: &str, moodle_host: &str) -> bool {
    let host = moodle_host.trim().to_ascii_lowercase();
    let raw = cookie_domain.trim().to_ascii_lowercase();
    if host.is_empty() || raw.is_empty() {
        return false;
    }

    let stripped = raw.trim_start_matches('.');
    // Nunca aceitar domínios de provedores de identidade Microsoft/Google
    if stripped.ends_with("microsoftonline.com")
        || stripped.ends_with("live.com")
        || stripped.ends_with("microsoft.com")
        || stripped.ends_with("msftauth.net")
        || stripped.ends_with("google.com")
    {
        return false;
    }

    if stripped == host {
        return true;
    }

    raw.starts_with('.')
        && stripped.contains('.')
        && host.ends_with(&format!(".{stripped}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_filter_keeps_only_moodle_host_cookies_and_rejects_microsoft_cookies() {
        let cookies = vec![
            CdpCookie {
                name: "MoodleSession".to_string(),
                value: "abc123".to_string(),
                domain: "moodle.exemplo.edu.br".to_string(),
            },
            CdpCookie {
                name: "ESTSAUTH".to_string(),
                value: "secret-microsoft-token".to_string(),
                domain: ".login.microsoftonline.com".to_string(),
            },
            CdpCookie {
                name: "MOODLEID1_".to_string(),
                value: "xyz".to_string(),
                domain: ".exemplo.edu.br".to_string(),
            },
        ];

        let header = build_filtered_moodle_cookie_header(&cookies, "moodle.exemplo.edu.br")
            .expect("should keep moodle cookies");
        assert!(header.contains("MoodleSession=abc123"));
        assert!(header.contains("MOODLEID1_=xyz"));
        assert!(!header.contains("ESTSAUTH"));
        assert!(!header.contains("secret-microsoft-token"));
    }

    #[test]
    fn authenticated_moodle_page_url_check_blocks_login_and_external_hosts() {
        assert!(is_authenticated_moodle_page_url(
            "https://moodle.exemplo.edu.br/my/",
            "moodle.exemplo.edu.br"
        ));
        assert!(!is_authenticated_moodle_page_url(
            "https://moodle.exemplo.edu.br/login/index.php",
            "moodle.exemplo.edu.br"
        ));
        assert!(!is_authenticated_moodle_page_url(
            "https://login.microsoftonline.com/common/oauth2/authorize",
            "moodle.exemplo.edu.br"
        ));
        assert!(!is_authenticated_moodle_page_url(
            "http://moodle.exemplo.edu.br/my/",
            "moodle.exemplo.edu.br"
        ));
    }
}
