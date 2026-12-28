use std::io::Read;
use std::net::IpAddr;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use reqwest::blocking::{Client, Response};
use reqwest::redirect::Policy;
use reqwest::{StatusCode, Url};
use rustls::{ClientConfig, RootCertStore};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::models::{AuthSession, ReleaseInfo, SyncPayload, SyncResponse};
use crate::money::SisaError;

const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Serialize)]
struct LoginRequest<'a> {
    username: &'a str,
    password: &'a str,
}

static HTTP_CLIENT: OnceLock<Client> = OnceLock::new();

fn build_tls_config() -> Result<ClientConfig, SisaError> {
    // Use bundled Mozilla WebPKI roots instead of reqwest 0.13's default
    // rustls-platform-verifier, which panics on Android unless its Kotlin/JNI
    // helper is initialized before the first HTTPS handshake.
    let root_store = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let mut tls = ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| SisaError::Network(format!("TLS init failed: {e}")))?
    .with_root_certificates(root_store)
    .with_no_client_auth();
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(tls)
}

fn shared_client() -> Result<&'static Client, SisaError> {
    if let Some(client) = HTTP_CLIENT.get() {
        return Ok(client);
    }
    let tls = build_tls_config()?;
    // Never follow redirects so 307/308 cannot replay credentials or sync payloads to another host.
    let client = Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(15))
        .user_agent("sisa-android/0.1.0")
        .build()
        .map_err(|e| SisaError::Network(e.to_string()))?;
    Ok(HTTP_CLIENT.get_or_init(|| client))
}

fn is_local_or_private_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => v4.is_loopback() || v4.is_private(),
        Ok(IpAddr::V6(v6)) => v6.is_loopback(),
        Err(_) => false,
    }
}

fn endpoint(base_url: &str, path: &str) -> Result<String, SisaError> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let parsed =
        Url::parse(trimmed).map_err(|_| SisaError::InvalidInput("Invalid server URL".into()))?;
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(SisaError::InvalidInput(
            "Server URL cannot include credentials, query, or fragment".into(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| SisaError::InvalidInput("Server URL missing host".into()))?;
    match parsed.scheme() {
        "https" => {}
        "http" if is_local_or_private_host(host) => {}
        "http" => {
            return Err(SisaError::InvalidInput(
                "Server URL must use https://".into(),
            ));
        }
        _ => {
            return Err(SisaError::InvalidInput(
                "Server URL must use https://".into(),
            ));
        }
    }
    Ok(format!("{trimmed}{path}"))
}

fn read_json_bounded<T: DeserializeOwned>(resp: Response) -> Result<T, SisaError> {
    let mut buf = Vec::new();
    let limit = MAX_RESPONSE_BYTES as u64;
    resp.take(limit + 1)
        .read_to_end(&mut buf)
        .map_err(|e| SisaError::Network(e.to_string()))?;
    if buf.len() > MAX_RESPONSE_BYTES {
        return Err(SisaError::Network("Response too large".to_string()));
    }
    serde_json::from_slice(&buf).map_err(|e| SisaError::Network(e.to_string()))
}

pub fn login(base_url: &str, username: &str, password: &str) -> Result<AuthSession, SisaError> {
    let url = endpoint(base_url, "/auth/login")?;
    let client = shared_client()?;
    let resp = client
        .post(url)
        .json(&LoginRequest { username, password })
        .send()
        .map_err(|e| SisaError::Network(e.to_string()))?;

    match resp.status() {
        StatusCode::OK => read_json_bounded::<AuthSession>(resp),
        StatusCode::UNAUTHORIZED => Err(SisaError::Unauthorized(
            "Invalid username or password".to_string(),
        )),
        StatusCode::TOO_MANY_REQUESTS => Err(SisaError::Unauthorized(
            "Too many attempts. Try again in 15 minutes.".to_string(),
        )),
        code => Err(SisaError::Server(format!("Login failed ({code})"))),
    }
}

pub fn logout(base_url: &str, token: &str) -> Result<(), SisaError> {
    let url = endpoint(base_url, "/auth/logout")?;
    let client = shared_client()?;
    let resp = client
        .post(url)
        .bearer_auth(token)
        .send()
        .map_err(|e| SisaError::Network(e.to_string()))?;
    if resp.status().is_success() || resp.status() == StatusCode::UNAUTHORIZED {
        Ok(())
    } else {
        Err(SisaError::Server(format!(
            "Logout failed ({})",
            resp.status()
        )))
    }
}

/// Pure network POST executed WITHOUT holding the SQLite mutex (fixes reviewer finding #1).
pub fn push_sync_payload(
    base_url: &str,
    token: &str,
    payload: &SyncPayload,
) -> Result<SyncResponse, SisaError> {
    let url = endpoint(base_url, "/sync")?;
    let client = shared_client()?;
    let resp = client
        .post(url)
        .bearer_auth(token)
        .json(payload)
        .send()
        .map_err(|e| SisaError::Network(e.to_string()))?;

    match resp.status() {
        StatusCode::OK => read_json_bounded::<SyncResponse>(resp),
        StatusCode::UNAUTHORIZED => Err(SisaError::Unauthorized("Session expired".to_string())),
        code => Err(SisaError::Server(format!("Sync failed ({code})"))),
    }
}

pub fn fetch_latest_release(base_url: &str) -> Result<ReleaseInfo, SisaError> {
    let url = endpoint(base_url, "/releases/latest")?;
    let client = shared_client()?;
    let resp = client
        .get(url)
        .send()
        .map_err(|e| SisaError::Network(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(SisaError::Server(format!(
            "Release check failed ({})",
            resp.status()
        )));
    }
    read_json_bounded::<ReleaseInfo>(resp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_config_uses_bundled_webpki_roots_and_builds_client() {
        let tls = build_tls_config().expect("build rustls config with webpki-roots");
        assert_eq!(tls.alpn_protocols, vec![b"http/1.1".to_vec()]);
        assert!(!webpki_roots::TLS_SERVER_ROOTS.is_empty());
        assert!(shared_client().is_ok());
    }

    #[test]
    fn endpoint_rejects_public_http_and_url_tricks() {
        assert!(endpoint("https://sisa.example.com", "/health").is_ok());
        assert!(endpoint("http://192.168.1.5:8080", "/health").is_ok());
        assert!(endpoint("http://127.0.0.1:8080", "/health").is_ok());
        assert!(endpoint("http://sisa.example.com", "/health").is_err());
        assert!(endpoint("https://user:pass@sisa.example.com", "/health").is_err());
        assert!(endpoint("https://sisa.example.com?foo=bar", "/health").is_err());
        assert!(endpoint("https://sisa.example.com#frag", "/health").is_err());
        assert!(endpoint("ftp://sisa.example.com", "/health").is_err());
    }
}
