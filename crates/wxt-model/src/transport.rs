//! Desktop HTTPS transport. Only the endpoint below can receive a key.
//! No shell, curlrc, proxy environment, redirects, retries, temp files or
//! credentials in argv. The answer is bounded before it reaches the parser.
use std::{process::Stdio, time::Instant};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};
use tokio_util::sync::CancellationToken;
use wxt_engine::{credentials::Credential, provider::ModelError};

const ENDPOINT: &str = "https://api.deepseek.com/chat/completions";
const MAX_WIRE: usize = 2 * 1024 * 1024;
#[cfg(windows)]
const CURL: &str = r"C:\Windows\System32\curl.exe";
#[cfg(not(windows))]
const CURL: &str = "/usr/bin/curl";

// Only JSON object bodies are accepted. A leading @ in data-binary would
// instruct curl to read a file. Escape the config format separately from JSON.
fn config(body: &[u8], key: &Credential) -> Result<Vec<u8>, ModelError> {
    let secret = key.expose_secret();
    if !secret.starts_with("sk-")
        || !(19..=512).contains(&secret.len())
        || !secret
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        || body.first() != Some(&b'{')
        || body.len() > 256 * 1024
        || body.iter().any(|b| b.is_ascii_control())
    {
        return Err(ModelError::InvalidRequest);
    }
    let mut data = Vec::with_capacity(body.len() * 2 + secret.len() + 80);
    data.extend_from_slice(b"header = \"Authorization: Bearer ");
    data.extend_from_slice(secret.as_bytes());
    data.extend_from_slice(b"\"\ndata-binary = \"");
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
        b"\n429" => Err(ModelError::RateLimited),
        b"\n408" | b"\n504" => Err(ModelError::Timeout),
        [b'\n', b'5', _, _] => Err(ModelError::Unavailable),
        b"\n400" | b"\n422" => Err(ModelError::InvalidRequest),
        _ => Err(ModelError::Protocol),
    }
}

pub(crate) async fn post(
    body: Vec<u8>,
    credential: &Credential,
    cancel: CancellationToken,
    start: Instant,
    first_chunk_ms: &mut Option<u64>,
) -> Result<(Vec<u8>, Option<ModelError>), ModelError> {
    let request = config(&body, credential)?;
    if cancel.is_cancelled() {
        return Err(ModelError::Cancelled);
    }
    let mut child = Command::new(CURL)
        .env_clear()
        .args([
            "-q",
            "--silent",
            "--proto",
            "=https",
            "--noproxy",
            "*",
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
            ENDPOINT,
        ])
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
        let buf = config(&body, &key).unwrap();
        assert_eq!(buf.iter().filter(|b| **b == b'\n').count(), 2);
        for bad in [b"@file".as_slice(), b"{\r\n}", b""] {
            assert!(config(bad, &key).is_err());
        }
        let bad = Credential::new("sk-aaaaaa\"badbadbad".into()).unwrap();
        assert!(config(b"{}", &bad).is_err());
    }
    #[tokio::test]
    async fn cancellation_before_dispatch_is_offline() {
        let c = CancellationToken::new();
        c.cancel();
        let key = Credential::new("sk-onlyafakefortests".into()).unwrap();
        assert_eq!(
            post(b"{}".to_vec(), &key, c, Instant::now(), &mut None).await,
            Err(ModelError::Cancelled)
        );
    }
}
