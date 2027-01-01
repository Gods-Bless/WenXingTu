//! Desktop HTTP/HTTPS transport via system curl.
//!
//! Security invariants:
//! - Remote cloud providers are strictly HTTPS-only (`--proto =https`).
//! - Plain HTTP is allowed ONLY after re-verifying a strict loopback host
//!   (`127.0.0.1`, `localhost`, or `[::1]`) for local models.
//! - Credentials are NEVER passed in argv, URLs, environment variables, or
//!   temp files — always piped via `--config -` on stdin.
//! - No shell, curlrc, proxy environment, redirects (`--no-location`), or retries.
//! - Wire responses are bounded to 2 MiB before reaching any parser.
use crate::spec::{
    DEEPSEEK_ENDPOINT, is_loopback_endpoint, is_loopback_proxy, is_safe_https_endpoint,
};
use std::{process::Stdio, time::Instant};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};
use tokio_util::sync::CancellationToken;
use wxt_engine::{credentials::Credential, provider::ModelError};

const MAX_WIRE: usize = 2 * 1024 * 1024;
#[cfg(windows)]
const CURL: &str = r"C:\Windows\System32\curl.exe";
#[cfg(not(windows))]
const CURL: &str = "/usr/bin/curl";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AuthScheme {
    /// DeepSeek `Authorization: Bearer sk-...` (preserves strict `sk-` rule).
    DeepSeekBearer,
    /// OpenAI & OpenAI-compatible `Authorization: Bearer <key>`.
    Bearer,
    /// Anthropic native `x-api-key: <key>` + `anthropic-version: 2023-06-01`.
    Anthropic,
    /// Google Gemini native `x-goog-api-key: <key>` (never in URL query).
    Gemini,
    /// Local loopback server (Ollama / LM Studio): key is optional.
    LocalOptionalBearer,
}

fn valid_general_key(secret: &str) -> bool {
    (8..=512).contains(&secret.len())
        && secret.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'+' | b'/' | b'=')
        })
}

fn valid_deepseek_key(secret: &str) -> bool {
    secret.starts_with("sk-")
        && (19..=512).contains(&secret.len())
        && secret
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

// Only JSON object bodies are accepted. A leading @ in data-binary would
// instruct curl to read a file. Escape the config format separately from JSON.
fn config_for(
    body: &[u8],
    key: Option<&Credential>,
    auth: AuthScheme,
) -> Result<Vec<u8>, ModelError> {
    if body.first() != Some(&b'{')
        || body.len() > 256 * 1024
        || body.iter().any(|b| b.is_ascii_control())
    {
        return Err(ModelError::InvalidRequest);
    }
    let mut data = Vec::with_capacity(body.len() * 2 + 160);
    match auth {
        AuthScheme::DeepSeekBearer => {
            let secret = key.ok_or(ModelError::Authentication)?.expose_secret();
            if !valid_deepseek_key(secret) {
                return Err(ModelError::InvalidRequest);
            }
            data.extend_from_slice(b"header = \"Authorization: Bearer ");
            data.extend_from_slice(secret.as_bytes());
            data.extend_from_slice(b"\"\n");
        }
        AuthScheme::Bearer => {
            let secret = key.ok_or(ModelError::Authentication)?.expose_secret();
            if !valid_general_key(secret) {
                return Err(ModelError::InvalidRequest);
            }
            data.extend_from_slice(b"header = \"Authorization: Bearer ");
            data.extend_from_slice(secret.as_bytes());
            data.extend_from_slice(b"\"\n");
        }
        AuthScheme::Anthropic => {
            let secret = key.ok_or(ModelError::Authentication)?.expose_secret();
            if !valid_general_key(secret) {
                return Err(ModelError::InvalidRequest);
            }
            data.extend_from_slice(b"header = \"x-api-key: ");
            data.extend_from_slice(secret.as_bytes());
            data.extend_from_slice(b"\"\nheader = \"anthropic-version: 2023-06-01\"\n");
        }
        AuthScheme::Gemini => {
            let secret = key.ok_or(ModelError::Authentication)?.expose_secret();
            if !valid_general_key(secret) {
                return Err(ModelError::InvalidRequest);
            }
            data.extend_from_slice(b"header = \"x-goog-api-key: ");
            data.extend_from_slice(secret.as_bytes());
            data.extend_from_slice(b"\"\n");
        }
        AuthScheme::LocalOptionalBearer => {
            if let Some(cred) = key {
                let secret = cred.expose_secret();
                if !valid_general_key(secret) {
                    return Err(ModelError::InvalidRequest);
                }
                data.extend_from_slice(b"header = \"Authorization: Bearer ");
                data.extend_from_slice(secret.as_bytes());
                data.extend_from_slice(b"\"\n");
            }
        }
    }
    data.extend_from_slice(b"data-binary = \"");
    for &b in body {
        if b == b'"' || b == b'\\' {
            data.push(b'\\');
        }
        data.push(b);
    }
    data.extend_from_slice(b"\"\n");
    Ok(data)
}

fn response(
    mut bytes: Vec<u8>,
    exit: Option<i32>,
) -> Result<(Vec<u8>, Option<ModelError>), ModelError> {
    let interruption = match exit {
        Some(0) => None,
        Some(28) => Some(ModelError::Timeout),
        Some(18 | 56) => Some(ModelError::Interrupted),
        Some(63) => return Err(ModelError::TooLarge),
        _ => return Err(ModelError::Network),
    };
    if let Some(err) = interruption
        && !bytes.ends_with(b"\n200")
    {
        return Err(err);
    }
    let split = bytes.len().checked_sub(4).ok_or(ModelError::Protocol)?;
    match &bytes[split..] {
        b"\n200" => {
            bytes.truncate(split);
            Ok((bytes, interruption))
        }
        b"\n401" | b"\n403" => Err(ModelError::Authentication),
        b"\n402" => Err(ModelError::InsufficientBalance),
        b"\n404" => Err(ModelError::ModelNotFound),
        b"\n429" => Err(ModelError::RateLimited),
        b"\n408" | b"\n504" => Err(ModelError::Timeout),
        [b'\n', b'5', _, _] => Err(ModelError::Unavailable),
        b"\n400" | b"\n422" => Err(ModelError::InvalidRequest),
        _ => Err(ModelError::Protocol),
    }
}

/// Legacy DeepSeek entry point pinned to DeepSeek's official HTTPS endpoint.
pub(crate) async fn post(
    body: Vec<u8>,
    credential: &Credential,
    cancel: CancellationToken,
    start: Instant,
    first_chunk_ms: &mut Option<u64>,
) -> Result<(Vec<u8>, Option<ModelError>), ModelError> {
    post_to(
        DEEPSEEK_ENDPOINT,
        AuthScheme::DeepSeekBearer,
        body,
        Some(credential),
        None,
        cancel,
        start,
        first_chunk_ms,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn post_to(
    endpoint: &str,
    auth: AuthScheme,
    body: Vec<u8>,
    credential: Option<&Credential>,
    proxy: Option<&str>,
    cancel: CancellationToken,
    start: Instant,
    first_chunk_ms: &mut Option<u64>,
) -> Result<(Vec<u8>, Option<ModelError>), ModelError> {
    let proto = match auth {
        AuthScheme::LocalOptionalBearer => {
            if !is_loopback_endpoint(endpoint) || proxy.is_some() {
                return Err(ModelError::InvalidRequest);
            }
            "=http,https"
        }
        AuthScheme::DeepSeekBearer
        | AuthScheme::Bearer
        | AuthScheme::Anthropic
        | AuthScheme::Gemini => {
            if !is_safe_https_endpoint(endpoint) {
                return Err(ModelError::InvalidRequest);
            }
            if let Some(p) = proxy
                && !is_loopback_proxy(p)
            {
                return Err(ModelError::InvalidRequest);
            }
            "=https"
        }
    };
    let request = config_for(&body, credential, auth)?;
    if cancel.is_cancelled() {
        return Err(ModelError::Cancelled);
    }
    let mut args = vec!["-q", "--silent", "--proto", proto];
    if let Some(p) = proxy {
        args.extend(["--proxy", p]);
    } else {
        args.extend(["--noproxy", "*"]);
    }
    args.extend([
        "--no-location",
        "--http1.1",
        "--retry",
        "0",
        "--connect-timeout",
        "10",
        "--max-time",
        "60",
        "--no-buffer",
        "--header",
        "Content-Type: application/json",
        "--write-out",
        "\n%{http_code}",
        "--config",
        "-",
        "--url",
        endpoint,
    ]);
    let mut child = Command::new(CURL)
        .env_clear()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| ModelError::Unavailable)?;
    let mut stdin = child.stdin.take().ok_or(ModelError::Network)?;
    let mut output = child.stdout.take().ok_or(ModelError::Network)?;
    let exchange = async {
        if cancel.is_cancelled() {
            return Err(ModelError::Cancelled);
        }
        stdin
            .write_all(&request)
            .await
            .map_err(|_| ModelError::Network)?;
        drop(stdin);
        let mut bytes = Vec::new();
        let mut buf = [0; 8192];
        let mut detector = FirstJson::default();
        loop {
            let n = output
                .read(&mut buf)
                .await
                .map_err(|_| ModelError::Network)?;
            if n == 0 {
                break;
            }
            if bytes.len() + n > MAX_WIRE {
                return Err(ModelError::TooLarge);
            }
            if first_chunk_ms.is_none() && detector.arrived(&buf[..n]) {
                *first_chunk_ms = Some(start.elapsed().as_millis() as u64);
            }
            bytes.extend_from_slice(&buf[..n]);
        }
        let status = child.wait().await.map_err(|_| ModelError::Network)?;
        response(bytes, status.code())
    };
    tokio::select! {
        biased;
        result = exchange => result,
        _ = cancel.cancelled() => {
            let _ = child.kill().await;
            Err(ModelError::Cancelled)
        }
    }
}

/// A heartbeat may itself contain JSON and split across arbitrary reads.
#[derive(Default)]
struct FirstJson {
    comment: Option<bool>,
}

impl FirstJson {
    fn arrived(&mut self, bytes: &[u8]) -> bool {
        for &b in bytes {
            if b == b'\n' {
                self.comment = None;
            } else if !b.is_ascii_whitespace() {
                let comment = self.comment.get_or_insert(b == b':');
                if !*comment && b == b'{' {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timing_ignores_split_heartbeats() {
        let mut detector = FirstJson::default();
        assert!(!detector.arrived(b": keep-alive"));
        assert!(!detector.arrived(b" {}\r\n\r\nda"));
        assert!(!detector.arrived(b"ta: "));
        assert!(detector.arrived(b"{"));
        assert!(FirstJson::default().arrived(b"\r\n{"));
    }
    #[test]
    fn server_errors_do_not_echo_private_payloads() {
        for (code, expected) in [
            ("401", ModelError::Authentication),
            ("402", ModelError::InsufficientBalance),
            ("404", ModelError::ModelNotFound),
            ("429", ModelError::RateLimited),
            ("504", ModelError::Timeout),
            ("503", ModelError::Unavailable),
            ("301", ModelError::Protocol),
        ] {
            assert_eq!(
                response(format!("private\n{code}").into_bytes(), Some(0)),
                Err(expected)
            );
        }
        assert_eq!(
            response(b"partial\n200".to_vec(), Some(18)),
            Ok((b"partial".to_vec(), Some(ModelError::Interrupted)))
        );
        assert_eq!(
            response(b"timeout\n000".to_vec(), Some(28)),
            Err(ModelError::Timeout)
        );
        assert_eq!(
            response(b"payload\n200".to_vec(), Some(0)).unwrap(),
            (b"payload".to_vec(), None)
        );
    }
    #[test]
    fn config_cannot_add_a_directive_or_load_a_file() {
        let key = Credential::new("sk-onlyafakefortests".into()).unwrap();
        let body =
            serde_json::to_vec(&serde_json::json!({"prompt":"\"\nurl = \"test\"\\n"})).unwrap();
        let buf = config_for(&body, Some(&key), AuthScheme::DeepSeekBearer).unwrap();
        assert_eq!(buf.iter().filter(|b| **b == b'\n').count(), 2);
        for bad in [b"@file".as_slice(), b"{\r\n}", b""] {
            assert!(config_for(bad, Some(&key), AuthScheme::DeepSeekBearer).is_err());
        }
        let bad = Credential::new("sk-aaaaaa\"badbadbad".into()).unwrap();
        assert!(config_for(b"{}", Some(&bad), AuthScheme::DeepSeekBearer).is_err());
    }
    #[test]
    fn multi_provider_headers_and_local_optional_key_are_safe() {
        let gemini = Credential::new("AIzaSySyntheticTestKey1234567890".into()).unwrap();
        let g = String::from_utf8(config_for(b"{}", Some(&gemini), AuthScheme::Gemini).unwrap())
            .unwrap();
        assert!(g.contains("header = \"x-goog-api-key: AIzaSySyntheticTestKey1234567890\""));

        let claude = Credential::new("sk-ant-api03-synthetic-key-12345".into()).unwrap();
        let a = String::from_utf8(config_for(b"{}", Some(&claude), AuthScheme::Anthropic).unwrap())
            .unwrap();
        assert!(a.contains("header = \"x-api-key: sk-ant-api03-synthetic-key-12345\""));
        assert!(a.contains("header = \"anthropic-version: 2023-06-01\""));

        let local = String::from_utf8(
            config_for(b"{}", None, AuthScheme::LocalOptionalBearer).unwrap(),
        )
        .unwrap();
        assert!(!local.contains("Authorization"));
        assert!(local.starts_with("data-binary = "));

        let glm = Credential::new("1234567890abcdef.SyntheticSecretToken".into()).unwrap();
        assert!(config_for(b"{}", Some(&glm), AuthScheme::Bearer).is_ok());

        let space = Credential::new("bad key with space".into()).unwrap();
        assert!(config_for(b"{}", Some(&space), AuthScheme::Bearer).is_err());
    }
    #[tokio::test]
    async fn cancellation_before_dispatch_and_non_loopback_http_are_offline() {
        let c = CancellationToken::new();
        c.cancel();
        let key = Credential::new("sk-onlyafakefortests".into()).unwrap();
        assert_eq!(
            post(b"{}".to_vec(), &key, c, Instant::now(), &mut None).await,
            Err(ModelError::Cancelled)
        );
        // Plain HTTP to a remote host is rejected even before checking cancellation.
        assert_eq!(
            post_to(
                "http://api.openai.com/v1/chat/completions",
                AuthScheme::Bearer,
                b"{}".to_vec(),
                Some(&key),
                None,
                CancellationToken::new(),
                Instant::now(),
                &mut None,
            )
            .await,
            Err(ModelError::InvalidRequest)
        );
        // Non-loopback host for local scheme is rejected unconditionally.
        assert_eq!(
            post_to(
                "http://192.168.1.50:11434/v1/chat/completions",
                AuthScheme::LocalOptionalBearer,
                b"{}".to_vec(),
                None,
                None,
                CancellationToken::new(),
                Instant::now(),
                &mut None,
            )
            .await,
            Err(ModelError::InvalidRequest)
        );
        // Non-loopback proxy is rejected unconditionally.
        assert_eq!(
            post_to(
                "https://api.openai.com/v1/chat/completions",
                AuthScheme::Bearer,
                b"{}".to_vec(),
                Some(&key),
                Some("http://192.168.1.50:7890"),
                CancellationToken::new(),
                Instant::now(),
                &mut None,
            )
            .await,
            Err(ModelError::InvalidRequest)
        );
    }
}
