//! Local HTTP webhook server (`127.0.0.1:<port>/hooks/<handle>`).
//! Scripts and external tools send an HTTP POST with `X-Wai-Secret` (or `Authorization: Bearer`)
//! to trigger enabled `When::Webhook` automations on that bot.

use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use smol::channel;

const PREFERRED_PORT: u16 = 7341;
const MAX_BODY: usize = 64 * 1024;
const MAX_LINE: usize = 8 * 1024;
const MAX_HEADER_BYTES: usize = 32 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const TOTAL_DEADLINE: Duration = Duration::from_secs(5);
const REPLY_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_CONCURRENT_CONNS: usize = 16;

struct InFlightGuard(Arc<AtomicUsize>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn write_503_best_effort(mut stream: TcpStream, msg: &str) {
    let _ = stream.set_nonblocking(true);
    let _ = write_response(&mut stream, &WebhookResponse::err(503, msg));
}

fn dispatch_connection(
    stream: TcpStream,
    tx: &channel::Sender<WebhookCall>,
    in_flight: &Arc<AtomicUsize>,
) {
    let active = in_flight.fetch_add(1, Ordering::AcqRel);
    if active >= MAX_CONCURRENT_CONNS {
        in_flight.fetch_sub(1, Ordering::AcqRel);
        write_503_best_effort(stream, "Muitas requisições de webhook simultâneas.");
        return;
    }
    let tx = tx.clone();
    let guard = InFlightGuard(Arc::clone(in_flight));
    let _ = std::thread::Builder::new()
        .name("wai-bots-webhook-req".into())
        .spawn(move || {
            let _guard = guard;
            let _ = handle_connection(stream, &tx);
        });
}

/// An authenticated/validated incoming request handed from the accept thread to `Bots`.
pub(super) struct WebhookCall {
    pub handle: String,
    pub secret: String,
    pub topic: Option<String>,
    pub payload: Value,
    pub reply: channel::Sender<WebhookResponse>,
}

pub(super) struct WebhookResponse {
    pub status: u16,
    pub body: Value,
}

impl WebhookResponse {
    pub fn ok(triggered: usize, detail: impl Into<String>) -> Self {
        Self {
            status: if triggered > 0 { 202 } else { 200 },
            body: json!({
                "ok": true,
                "triggered": triggered,
                "detail": detail.into(),
            }),
        }
    }

    pub fn err(status: u16, error: impl Into<String>) -> Self {
        Self {
            status,
            body: json!({
                "ok": false,
                "error": error.into(),
            }),
        }
    }
}

/// Strips control characters (including newlines) and truncates cleanly on UTF-8 boundaries.
pub(super) fn sanitize_label(raw: &str, max_chars: usize) -> String {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    let truncated: String = trimmed.chars().take(max_chars).collect();
    format!("{truncated}…")
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Clone, Debug)]
pub(super) struct WebhookDelivery {
    pub time: i64,
    pub handle: String,
    pub topic: Option<String>,
    pub status: u16,
    pub detail: String,
    pub latency_ms: u64,
    pub test: bool,
}

pub(super) struct WebhookServer {
    pub port: u16,
    shutdown: Arc<AtomicBool>,
}

impl Drop for WebhookServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        // Wake the blocking `accept()` so the thread exits and releases the port immediately.
        let _ = TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], self.port)),
            Duration::from_millis(100),
        );
    }
}

impl WebhookServer {
    /// Binds `127.0.0.1:7341` (falling back to `:0` if occupied) and spawns the local accept loop.
    pub fn start() -> io::Result<(Self, channel::Receiver<WebhookCall>)> {
        let listener = if cfg!(test) {
            TcpListener::bind(("127.0.0.1", 0))
        } else {
            TcpListener::bind(("127.0.0.1", PREFERRED_PORT))
                .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        }?;
        let port = listener.local_addr()?.port();
        let (tx, rx) = channel::unbounded();
        let in_flight = Arc::new(AtomicUsize::new(0));
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&shutdown);
        std::thread::Builder::new()
            .name("wai-bots-webhook".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    if stop.load(Ordering::Acquire) || tx.is_closed() {
                        break;
                    }
                    dispatch_connection(stream, &tx, &in_flight);
                }
            })?;
        Ok((Self { port, shutdown }, rx))
    }
}

/// Cryptographic random 32-char lowercase hex secret (non-deterministic per bot).
pub(super) fn generate_secret() -> String {
    let mut bytes = [0u8; 16];
    if !read_urandom(&mut bytes) {
        use std::hash::{BuildHasher as _, RandomState};
        let s1 = RandomState::new();
        let s2 = RandomState::new();
        bytes[..8].copy_from_slice(&s1.hash_one(0u8).to_ne_bytes());
        bytes[8..].copy_from_slice(&s2.hash_one(1u8).to_ne_bytes());
    }
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(unix)]
fn read_urandom(buf: &mut [u8]) -> bool {
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(buf))
        .is_ok()
}

#[cfg(not(unix))]
fn read_urandom(_: &mut [u8]) -> bool {
    false
}

/// Constant-time equality over UTF-8 secrets to avoid timing side channels.
pub(super) fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.as_bytes().iter().zip(b.as_bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

enum LineRead {
    Eof,
    TooLong,
    InvalidUtf8,
    Line(String),
}

fn read_bounded_line(
    reader: &mut BufReader<TcpStream>,
    deadline: Instant,
    limit: usize,
) -> io::Result<LineRead> {
    let mut buf = Vec::new();
    loop {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "request deadline"));
        };
        if remaining.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "request deadline"));
        }
        let _ = reader
            .get_ref()
            .set_read_timeout(Some(remaining.min(IO_TIMEOUT)));
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if buf.is_empty() {
                return Ok(LineRead::Eof);
            }
            break;
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if buf.len() + take > limit {
                return Ok(LineRead::TooLong);
            }
            buf.extend_from_slice(&available[..take]);
            reader.consume(take);
            break;
        }
        let len = available.len();
        if buf.len() + len > limit {
            return Ok(LineRead::TooLong);
        }
        buf.extend_from_slice(available);
        reader.consume(len);
    }
    match String::from_utf8(buf) {
        Ok(s) => Ok(LineRead::Line(s)),
        Err(_) => Ok(LineRead::InvalidUtf8),
    }
}

fn read_exact_deadline(
    reader: &mut BufReader<TcpStream>,
    deadline: Instant,
    out: &mut [u8],
) -> io::Result<()> {
    let mut offset = 0;
    while offset < out.len() {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "body deadline"));
        };
        if remaining.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "body deadline"));
        }
        let _ = reader
            .get_ref()
            .set_read_timeout(Some(remaining.min(IO_TIMEOUT)));
        let n = reader.read(&mut out[offset..])?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "body eof"));
        }
        offset += n;
    }
    Ok(())
}

fn handle_connection(mut stream: TcpStream, tx: &channel::Sender<WebhookCall>) -> io::Result<()> {
    let deadline = Instant::now() + TOTAL_DEADLINE;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

    let mut reader = BufReader::new(stream.try_clone()?);
    let request_line = match read_bounded_line(&mut reader, deadline, MAX_LINE)? {
        LineRead::Eof => return Ok(()),
        LineRead::TooLong => {
            return write_response(
                &mut stream,
                &WebhookResponse::err(414, "Linha de requisição longa demais."),
            );
        }
        LineRead::InvalidUtf8 => {
            return write_response(
                &mut stream,
                &WebhookResponse::err(400, "Requisição inválida (UTF-8 esperado)."),
            );
        }
        LineRead::Line(line) => line,
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();

    let mut content_length: Option<usize> = None;
    let mut header_bytes = 0usize;
    let mut secret: Option<String> = None;
    let mut header_topic: Option<String> = None;
    let mut headers = 0usize;
    loop {
        if headers >= 64 || header_bytes >= MAX_HEADER_BYTES {
            return write_response(
                &mut stream,
                &WebhookResponse::err(431, "Cabeçalhos demais."),
            );
        }
        let line = match read_bounded_line(&mut reader, deadline, MAX_LINE)? {
            LineRead::Eof => break,
            LineRead::TooLong => {
                return write_response(
                    &mut stream,
                    &WebhookResponse::err(431, "Cabeçalho longo demais."),
                );
            }
            LineRead::InvalidUtf8 => {
                return write_response(
                    &mut stream,
                    &WebhookResponse::err(400, "Cabeçalho inválido (UTF-8 esperado)."),
                );
            }
            LineRead::Line(line) => line,
        };
        header_bytes += line.len();
        if header_bytes > MAX_HEADER_BYTES {
            return write_response(
                &mut stream,
                &WebhookResponse::err(431, "Cabeçalhos demais."),
            );
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        headers += 1;
        if let Some((name, val)) = line.split_once(':') {
            let key = name.trim().to_ascii_lowercase();
            let val = val.trim();
            match key.as_str() {
                "transfer-encoding" => {
                    return write_response(
                        &mut stream,
                        &WebhookResponse::err(501, "Transfer-Encoding não suportado."),
                    );
                }
                "content-length" => {
                    if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
                        return write_response(
                            &mut stream,
                            &WebhookResponse::err(400, "Content-Length inválido."),
                        );
                    }
                    let Ok(len) = val.parse::<usize>() else {
                        return write_response(
                            &mut stream,
                            &WebhookResponse::err(400, "Content-Length inválido."),
                        );
                    };
                    if let Some(prev) = content_length
                        && prev != len
                    {
                        return write_response(
                            &mut stream,
                            &WebhookResponse::err(400, "Content-Length duplicado divergente."),
                        );
                    }
                    content_length = Some(len);
                }
                "x-wai-secret" if !val.is_empty() => secret = Some(val.to_owned()),
                "authorization" => {
                    if let Some(token) = val
                        .strip_prefix("Bearer ")
                        .or_else(|| val.strip_prefix("bearer "))
                        && !token.trim().is_empty()
                        && secret.is_none()
                    {
                        secret = Some(token.trim().to_owned());
                    }
                }
                "x-wai-event" | "x-github-event" if !val.is_empty() => {
                    header_topic = Some(val.to_owned());
                }
                _ => {}
            }
        }
    }

    if method != "POST" {
        return write_response(
            &mut stream,
            &WebhookResponse::err(405, "Use POST em /hooks/<handle>."),
        );
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let Some(handle) = path
        .strip_prefix("/hooks/")
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| !h.is_empty() && !h.contains('/'))
    else {
        return write_response(
            &mut stream,
            &WebhookResponse::err(404, "Rota esperada: POST /hooks/<handle>."),
        );
    };

    // Reject unauthenticated calls before allocating or reading the request body.
    let Some(secret) = secret else {
        return write_response(
            &mut stream,
            &WebhookResponse::err(
                401,
                "Informe o segredo em X-Wai-Secret ou Authorization: Bearer.",
            ),
        );
    };

    let content_length = content_length.unwrap_or(0);
    if content_length > MAX_BODY {
        return write_response(
            &mut stream,
            &WebhookResponse::err(413, "Corpo maior que 64 KiB."),
        );
    }

    let mut body_bytes = vec![0u8; content_length];
    if content_length > 0 {
        read_exact_deadline(&mut reader, deadline, &mut body_bytes)?;
    }

    let raw = String::from_utf8_lossy(&body_bytes).trim().to_owned();
    let payload: Value = if raw.is_empty() {
        json!({})
    } else if let Ok(v) = serde_json::from_str::<Value>(&raw) {
        v
    } else {
        json!({ "text": raw })
    };

    let topic = header_topic
        .or_else(|| query_param(query, "event").map(percent_decode))
        .or_else(|| {
            payload
                .get("event")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .map(|t| sanitize_label(&t, 120))
        .filter(|t| !t.is_empty());

    let (reply_tx, reply_rx) = channel::bounded(1);
    let call = WebhookCall {
        handle: handle.to_lowercase(),
        secret,
        topic,
        payload,
        reply: reply_tx,
    };
    if tx.send_blocking(call).is_err() {
        return write_response(
            &mut stream,
            &WebhookResponse::err(503, "Servidor de bots indisponível."),
        );
    }
    let response = smol::block_on(async {
        smol::future::or(async { reply_rx.recv().await.ok() }, async {
            smol::Timer::after(REPLY_TIMEOUT).await;
            None
        })
        .await
    })
    .unwrap_or_else(|| WebhookResponse::err(504, "Tempo esgotado ao encaminhar webhook."));

    write_response(&mut stream, &response)
}

fn query_param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(k, v)| (k == name && !v.is_empty()).then_some(v))
}

fn write_response(stream: &mut TcpStream, resp: &WebhookResponse) -> io::Result<()> {
    let reason = match resp.status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "Gateway Timeout",
    };
    let json = serde_json::to_vec(&resp.body).unwrap_or_else(|_| b"{}".to_vec());
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        resp.status,
        reason,
        json.len()
    );
    let mut frame = Vec::with_capacity(head.len() + json.len());
    frame.extend_from_slice(head.as_bytes());
    frame.extend_from_slice(&json);
    stream.write_all(&frame)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::{
        WebhookCall, WebhookResponse, constant_time_eq, generate_secret, handle_connection,
    };
    use serde_json::json;
    use smol::channel;
    use std::io::{Read as _, Write as _};
    use std::net::{TcpListener, TcpStream};

    fn roundtrip(
        req: &str,
        handler: impl FnOnce(WebhookCall) -> WebhookResponse + Send + 'static,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = channel::unbounded::<WebhookCall>();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let _ = handle_connection(stream, &tx);
        });
        let worker = std::thread::spawn(move || {
            if let Ok(call) = rx.recv_blocking() {
                let reply = call.reply.clone();
                let _ = reply.send_blocking(handler(call));
            }
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        client.read_to_string(&mut out).unwrap();
        server.join().unwrap();
        worker.join().unwrap();
        out
    }

    #[test]
    fn generates_distinct_secrets_and_compares_in_constant_time() {
        let a = generate_secret();
        let b = generate_secret();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(constant_time_eq(&a, &a));
        assert!(!constant_time_eq(&a, &b));
        assert!(!constant_time_eq("", ""));
    }

    #[test]
    fn parses_post_json_secret_and_topic() {
        let body = r#"{"event":"deploy","pr":42}"#;
        let req = format!(
            "POST /hooks/Atlas HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Wai-Secret: sec123\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let reply = roundtrip(&req, |call| {
            assert_eq!(call.handle, "atlas");
            assert_eq!(call.secret, "sec123");
            assert_eq!(call.topic.as_deref(), Some("deploy"));
            assert_eq!(call.payload["pr"], json!(42));
            WebhookResponse::ok(1, "1 automação disparada")
        });
        assert!(reply.starts_with("HTTP/1.1 202 Accepted"));
        assert!(reply.contains(r#""triggered":1"#));
    }

    #[test]
    fn rejects_missing_secret_and_wrong_method_cleanly() {
        let req = "POST /hooks/atlas HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\n\r\n{}";
        let (tx, _rx) = channel::unbounded::<WebhookCall>();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let _ = handle_connection(s, &tx);
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        client.read_to_string(&mut out).unwrap();
        srv.join().unwrap();
        assert!(out.starts_with("HTTP/1.1 401 Unauthorized"));
    }

    #[test]
    fn server_start_accepts_bearer_auth_on_local_port() {
        let (server, rx) = super::WebhookServer::start().expect("server binds");
        assert!(server.port > 0);
        let worker = std::thread::spawn(move || {
            let call = rx.recv_blocking().expect("receives webhook call");
            assert_eq!(call.handle, "atlas");
            assert_eq!(call.secret, "tok99");
            let reply = call.reply.clone();
            let _ = reply.send_blocking(WebhookResponse::ok(1, "ok"));
        });
        let body = "deploy pronto";
        let req = format!(
            "POST /hooks/atlas?event=deploy HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer tok99\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let mut client = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        client.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        client.read_to_string(&mut out).unwrap();
        worker.join().unwrap();
        assert!(out.starts_with("HTTP/1.1 202 Accepted"));
    }

    #[test]
    fn slow_client_does_not_block_concurrent_webhook() {
        use std::time::{Duration, Instant};

        let (server, rx) = super::WebhookServer::start().expect("server binds");
        let worker = std::thread::spawn(move || {
            let call = rx.recv_blocking().expect("receives fast call");
            let reply = call.reply.clone();
            let _ = reply.send_blocking(WebhookResponse::ok(1, "fast"));
        });

        let mut slow = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        slow.write_all(b"P").unwrap();

        let started = Instant::now();
        let req = "POST /hooks/atlas HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Wai-Secret: tok99\r\nContent-Length: 2\r\n\r\n{}";
        let mut fast = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        fast.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        fast.read_to_string(&mut out).unwrap();
        let elapsed = started.elapsed();

        assert!(out.starts_with("HTTP/1.1 202 Accepted"), "{out}");
        assert!(
            elapsed < Duration::from_millis(1500),
            "blocked for {elapsed:?}"
        );
        drop(slow);
        worker.join().unwrap();
    }

    #[test]
    fn rejects_excess_concurrent_connections_with_503() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, _rx) = channel::unbounded::<WebhookCall>();
        let in_flight = super::Arc::new(super::AtomicUsize::new(super::MAX_CONCURRENT_CONNS));
        let in_flight_srv = super::Arc::clone(&in_flight);
        let srv = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            super::dispatch_connection(stream, &tx, &in_flight_srv);
        });
        let mut client = TcpStream::connect(addr).unwrap();
        let mut out = String::new();
        client.read_to_string(&mut out).unwrap();
        srv.join().unwrap();
        assert!(out.starts_with("HTTP/1.1 503"), "{out}");
        assert_eq!(
            in_flight.load(super::Ordering::Acquire),
            super::MAX_CONCURRENT_CONNS
        );
    }

    #[test]
    fn rejects_oversized_line_bad_content_length_and_transfer_encoding() {
        let send = |req: &str| {
            let (tx, _rx) = channel::unbounded::<WebhookCall>();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let srv = std::thread::spawn(move || {
                let (s, _) = listener.accept().unwrap();
                let _ = handle_connection(s, &tx);
            });
            let mut client = TcpStream::connect(addr).unwrap();
            client.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            client.read_to_string(&mut out).unwrap();
            srv.join().unwrap();
            out
        };

        let huge_path = "a".repeat(super::MAX_LINE + 64);
        assert!(
            send(&format!("POST /hooks/{huge_path} HTTP/1.1\r\n\r\n")).starts_with("HTTP/1.1 414")
        );

        assert!(
            send(
                "POST /hooks/atlas HTTP/1.1\r\nX-Wai-Secret: s\r\nContent-Length: +5\r\n\r\nhello"
            )
            .starts_with("HTTP/1.1 400")
        );
        assert!(send("POST /hooks/atlas HTTP/1.1\r\nX-Wai-Secret: s\r\nContent-Length: 2\r\nContent-Length: 4\r\n\r\n{}").starts_with("HTTP/1.1 400"));
        assert!(send("POST /hooks/atlas HTTP/1.1\r\nX-Wai-Secret: s\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n").starts_with("HTTP/1.1 501"));
    }

    #[test]
    fn sanitize_label_and_percent_decode_strip_controls_and_cap_length() {
        assert_eq!(super::sanitize_label("deploy\r\n\tprod", 20), "deployprod");
        let long = "a".repeat(200);
        let out = super::sanitize_label(&long, 16);
        assert!(out.ends_with('…'));
        assert_eq!(out.chars().count(), 17);
        assert_eq!(super::percent_decode("ci%20failed+now"), "ci failed now");
        assert_eq!(super::percent_decode("bad%zz"), "bad%zz");
    }

    #[test]
    fn server_drop_shuts_down_accept_thread() {
        let (server, _rx) = super::WebhookServer::start().expect("server binds");
        let port = server.port;
        drop(server);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }
}
