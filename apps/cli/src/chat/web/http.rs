//! Small loopback-only transport. One bounded HTTP/1.1 request per connection.
//! No paths from the client are ever resolved on the filesystem.
use super::Portal;
use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
const HEADER: usize = 8192;
const BODY: usize = 24576;
const JSON: &str = "application/json";
const DENIED: &str = "403 Forbidden";
const BAD: &str = "400 Bad Request";

struct Request<'a> {
    path: &'a str,
    auth: &'a str,
}
struct Frame<'a> {
    length: usize,
    request: Result<Request<'a>, &'static str>,
}
fn parse<'a>(bytes: &'a [u8], host: &str) -> Result<Frame<'a>, &'static str> {
    let raw = std::str::from_utf8(bytes).map_err(|_| BAD)?;
    let mut lines = raw.split("\r\n");
    let mut words = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(path), Some("HTTP/1.1"), None) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return Err(BAD);
    };
    if !matches!(method, "GET" | "POST") {
        return Err(DENIED);
    }
    let mut fields = std::collections::BTreeMap::new();
    for line in lines {
        let (name, val) = line.split_once(':').ok_or(BAD)?;
        if name.is_empty()
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || val.chars().any(char::is_control)
            || fields
                .insert(name.to_ascii_lowercase(), val.trim())
                .is_some()
        {
            return Err(BAD);
        }
    }
    let field = |k: &str| fields.get(k).copied().unwrap_or("");
    if fields.contains_key("transfer-encoding") || fields.contains_key("expect") {
        return Err(DENIED);
    }
    let length = match fields.get("content-length") {
        Some(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => {
            s.parse::<usize>().map_err(|_| BAD)?
        }
        None => 0,
        _ => return Err(BAD),
    };
    if length > BODY {
        return Err(BAD);
    }
    // Decide authorization from the headers alone. For a valid, bounded
    // frame consume even a rejected body before replying. Closing a socket
    // with an unread upload can turn the intended 403 into a TCP reset.
    let allowed = field("host") == host
        && matches!(field("sec-fetch-site"), "" | "same-origin" | "none")
        && match method {
            "GET" => {
                length == 0
                    && matches!(
                        path,
                        "/" | "/app.js" | "/figures.js" | "/style.css" | "/favicon.ico"
                    )
            }
            "POST" => {
                field("origin") == format!("http://{host}")
                    && field("content-type") == JSON
                    && length > 0
                    && matches!(path, "/pair" | "/state" | "/run" | "/ack" | "/cancel")
            }
            _ => false,
        };
    Ok(Frame {
        length,
        request: if allowed {
            Ok(Request {
                path,
                auth: field("authorization"),
            })
        } else {
            Err(DENIED)
        },
    })
}
fn response(stream: &mut TcpStream, status: &str, ty: &str, data: &str) -> io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {ty}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; connect-src 'self'; script-src 'self'; style-src 'self'; img-src 'self'\r\n\r\n{data}",
        data.len()
    )
}
fn handle(mut stream: TcpStream, host: &str, portal: &Portal) -> io::Result<()> {
    // Only the listener is nonblocking. Accepted sockets may inherit its
    // mode on Windows. This bounded worker relies on blocking I/O timeouts.
    stream.set_nonblocking(false)?;
    let mut buf = [0u8; HEADER + BODY];
    let mut n = 0;
    let deadline = Instant::now() + Duration::from_secs(4);
    let end = loop {
        let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
            return Ok(());
        };
        stream.set_read_timeout(Some(rem))?;
        let k = stream.read(&mut buf[n..HEADER])?;
        if k == 0 {
            return Ok(());
        }
        let start = n.saturating_sub(3);
        n += k;
        if let Some(off) = buf[start..n].windows(4).position(|s| s == b"\r\n\r\n") {
            break start + off;
        }
        if n >= HEADER {
            return response(&mut stream, BAD, JSON, "{}");
        }
    };
    let (head, data) = buf.split_at_mut(end + 4);
    let frame = match parse(&head[..end], host) {
        Ok(r) => r,
        Err(code) => return response(&mut stream, code, JSON, "{}"),
    };
    n -= end + 4;
    if n > frame.length {
        return response(&mut stream, BAD, JSON, "{}");
    }
    while n < frame.length {
        let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
            return Ok(());
        };
        stream.set_read_timeout(Some(rem))?;
        let k = stream.read(&mut data[n..frame.length])?;
        if k == 0 {
            return Ok(());
        }
        n += k;
    }
    let req = match frame.request {
        Ok(req) => req,
        Err(code) => return response(&mut stream, code, JSON, "{}"),
    };
    let (ty, body) = match req.path {
        "/" => ("text/html", include_str!("index.html")),
        "/style.css" => ("text/css", include_str!("style.css")),
        "/figures.js" => ("text/javascript", include_str!("figures.js")),
        "/app.js" => ("text/javascript", include_str!("app.js")),
        "/favicon.ico" => return response(&mut stream, "204 No Content", "image/x-icon", ""),
        _ => {
            let reply = portal.dispatch(req.path, req.auth, &data[..n]);
            return match reply {
                Ok(value) => response(&mut stream, "200 OK", JSON, &value.to_string()),
                Err(code) => response(&mut stream, code, JSON, "{}"),
            };
        }
    };
    response(&mut stream, "200 OK", ty, body)
}

pub(super) async fn listen(
    server: TcpListener,
    portal: Portal,
    stop: CancellationToken,
) -> io::Result<()> {
    server.set_nonblocking(true)?;
    let host = server.local_addr()?.to_string();
    let limits = Arc::new(Semaphore::new(12));
    while !stop.is_cancelled() {
        match server.accept() {
            Ok((stream, addr)) => {
                if !addr.ip().is_loopback() {
                    continue;
                }
                let Ok(permit) = limits.clone().try_acquire_owned() else {
                    tokio::task::yield_now().await;
                    continue;
                };
                let port = portal.clone();
                let host = host.clone();
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    let _ = handle(stream, &host, &port);
                });
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                tokio::select! {_=stop.cancelled()=>break,_=tokio::time::sleep(Duration::from_millis(12))=>{}}
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enforce_loopback_origin_and_bounded_framing() {
        let host = "127.0.0.1:6543";
        let raw = format!(
            "POST /run HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Type: application/json\r\nContent-Length: 2"
        );
        let authorized = |s: &str| parse(s.as_bytes(), host).and_then(|f| f.request).is_ok();
        assert!(authorized(&raw));
        let denied = raw.replace("Origin: http", "Origin: https");
        let frame = parse(denied.as_bytes(), host).unwrap();
        assert_eq!(frame.length, 2);
        assert!(matches!(frame.request, Err(DENIED)));
        assert!(parse(raw.replace("Length: 2", "Length: 90000").as_bytes(), host).is_err());
        for s in [
            raw.replace("Origin: http", "Origin: https"),
            raw.replace("Host: 127.0.0.1", "Host: localhost"),
            raw.replace("Origin:", "Another:"),
            raw.replace("application/json", "text/plain"),
            raw.replace("Length: 2", "Length: 90000"),
            format!("{raw}\r\ncontent-length: 2"),
            format!("{raw}\r\nTransfer-Encoding: chunked"),
            format!("{raw}\r\nSec-Fetch-Site: cross-site"),
            raw.replace("/run", "/../secret"),
            raw.replace("POST", "GET"),
        ] {
            assert!(!authorized(&s))
        }
    }
}
