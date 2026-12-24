//! Live transport for provider APIs.
//!
//! Design (V11): HostCode stays zero-dependency, so HTTPS goes through the
//! system `curl` binary — the same trust boundary as the user's own shell
//! tools, no bundled TLS stack to audit. Hard rules:
//! - workspace trust required, fail-closed;
//! - HTTPS only, host allowlist only (plain HTTP solely to 127.0.0.1 for a
//!   local model server the user runs themselves);
//! - no shell: curl is spawned with an argv array;
//! - the API secret never appears in argv, logs or Debug output: it is
//!   read from an environment variable at call time and handed to curl
//!   inside a config stream on stdin;
//! - bounded: timeout cap, response size cap, zero redirects.

use std::fmt;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Provider hosts HostCode may talk to. Anything else is refused before
/// any process is spawned.
pub const ALLOWED_HOSTS: [&str; 6] = [
    "api.openai.com",
    "generativelanguage.googleapis.com",
    "api.anthropic.com",
    "api.groq.com",
    "openrouter.ai",
    "127.0.0.1",
];

pub const MAX_TIMEOUT: Duration = Duration::from_secs(120);
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_BODY_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    Untrusted,
    BadUrl(String),
    HostNotAllowed(String),
    PlainHttpNotLocal,
    BodyTooLarge,
    SecretEnvMissing(String),
    BadHeader(String),
    SpawnFailed(String),
    Http { status: u16, body: String },
    Network(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Untrusted => write!(f, "workspace not trusted; network blocked (fail-closed)"),
            Self::BadUrl(u) => write!(f, "bad url: {}", crate::redact(u)),
            Self::HostNotAllowed(h) => write!(f, "host not in allowlist: {h}"),
            Self::PlainHttpNotLocal => write!(f, "plain http allowed only to 127.0.0.1"),
            Self::BodyTooLarge => write!(f, "request body over {MAX_BODY_BYTES} bytes"),
            Self::SecretEnvMissing(name) => {
                write!(f, "secret environment variable not set: {name}")
            }
            Self::BadHeader(h) => write!(f, "bad header rejected: {}", crate::redact(h)),
            Self::SpawnFailed(e) => write!(f, "could not start curl: {e}"),
            Self::Http { status, body } => {
                write!(f, "http {status}: {}", crate::redact(body))
            }
            Self::Network(e) => write!(f, "network error: {}", crate::redact(e)),
        }
    }
}

impl std::error::Error for TransportError {}

/// One HTTP request. The secret itself is never stored here — only the
/// name of the environment variable to read it from at call time.
#[derive(Clone)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    /// Non-secret headers only. A header that looks like it carries a
    /// secret is rejected by validation.
    pub headers: Vec<(String, String)>,
    pub body: String,
    /// e.g. Some(("Authorization", "Bearer ", "OPENAI_API_KEY")).
    pub secret_header: Option<(String, String, String)>,
    pub timeout: Duration,
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Body and header values are never printed: they may contain user
        // code or context. Only shape is shown.
        f.debug_struct("HttpRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &self.headers.len())
            .field("body_bytes", &self.body.len())
            .field(
                "secret_env",
                &self.secret_header.as_ref().map(|(_, _, env)| env),
            )
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// Anything that can carry a request. Tests inject a fake; production
/// uses [`CurlTransport`].
pub trait Transport {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError>;
}

/// Parse and validate a URL against the transport rules. Returns the host.
pub fn validate_url(url: &str) -> Result<String, TransportError> {
    validate_url_with_additional_hosts(url, &[])
}

/// Validate a URL using the built-in provider allowlist plus explicitly
/// configured hostnames. Additional hosts are only supplied by a user's
/// custom API profile.
pub fn validate_url_with_additional_hosts(
    url: &str,
    additional_hosts: &[String],
) -> Result<String, TransportError> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| TransportError::BadUrl(url.to_string()))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // No userinfo, no embedded credentials, ever.
    if authority.contains('@') || authority.is_empty() {
        return Err(TransportError::BadUrl(url.to_string()));
    }
    let host = authority
        .rsplit_once(':')
        .map(|(h, _port)| h)
        .unwrap_or(authority)
        .to_ascii_lowercase();
    if !ALLOWED_HOSTS.contains(&host.as_str())
        && !additional_hosts.iter().any(|allowed| allowed == &host)
    {
        return Err(TransportError::HostNotAllowed(host));
    }
    match scheme {
        "https" => Ok(host),
        "http" if host == "127.0.0.1" => Ok(host),
        "http" => Err(TransportError::PlainHttpNotLocal),
        _ => Err(TransportError::BadUrl(url.to_string())),
    }
}

/// Return the hostname for a custom public HTTPS API base URL.
/// IP literals, credentials, query strings, and fragments are rejected.
pub fn custom_api_host(url: &str) -> Result<String, TransportError> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| TransportError::BadUrl(url.to_string()))?;
    if scheme != "https" {
        return Err(TransportError::BadUrl(url.to_string()));
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let suffix = &rest[authority.len()..];
    if authority.is_empty()
        || authority.contains('@')
        || suffix.chars().any(|c| matches!(c, '?' | '#'))
    {
        return Err(TransportError::BadUrl(url.to_string()));
    }
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if !host.contains(']') => {
            port.parse::<u16>()
                .ok()
                .filter(|port| *port != 0)
                .ok_or_else(|| TransportError::BadUrl(url.to_string()))?;
            host
        }
        _ => authority,
    };
    let labels: Vec<_> = host.split('.').collect();
    if host.is_empty()
        || host.len() > 253
        || host.starts_with('[')
        || host.parse::<std::net::IpAddr>().is_ok()
        || labels.len() < 2
        || !labels
            .last()
            .is_some_and(|label| label.bytes().any(|byte| byte.is_ascii_alphabetic()))
        || !host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        || labels.iter().any(|label| {
            label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-')
        })
    {
        return Err(TransportError::BadUrl(url.to_string()));
    }
    Ok(host.to_ascii_lowercase())
}

fn validate_request(req: &HttpRequest, additional_hosts: &[String]) -> Result<(), TransportError> {
    validate_url_with_additional_hosts(&req.url, additional_hosts)?;
    if req.body.len() > MAX_BODY_BYTES {
        return Err(TransportError::BodyTooLarge);
    }
    if !matches!(req.method.as_str(), "GET" | "POST") {
        return Err(TransportError::BadUrl(format!("method {}", req.method)));
    }
    for (name, value) in &req.headers {
        let bad = name.is_empty()
            || name.chars().any(|c| c.is_control() || c == ':')
            || value.chars().any(|c| c.is_control())
            || crate::redact(value) != *value; // looks like a secret
        if bad {
            return Err(TransportError::BadHeader(name.clone()));
        }
    }
    if let Some((name, _prefix, env)) = &req.secret_header {
        if name.chars().any(|c| c.is_control() || c == ':')
            || env.is_empty()
            || !env
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(TransportError::BadHeader(name.clone()));
        }
    }
    Ok(())
}

/// Escape a value for a double-quoted curl config line.
fn config_escape(s: &str) -> Result<String, TransportError> {
    if s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(TransportError::BadHeader("control character".into()));
    }
    Ok(s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

/// Build the curl config stream (stdin). This is the only place the
/// secret value exists, and it is never logged.
fn build_config(req: &HttpRequest, secret: Option<&str>) -> Result<String, TransportError> {
    let timeout = req.timeout.min(MAX_TIMEOUT).as_secs().max(1);
    let mut cfg = String::new();
    cfg.push_str(&format!("url = \"{}\"\n", config_escape(&req.url)?));
    cfg.push_str(&format!("request = \"{}\"\n", req.method));
    cfg.push_str(&format!("max-time = {timeout}\n"));
    cfg.push_str(&format!("max-filesize = {MAX_RESPONSE_BYTES}\n"));
    cfg.push_str("max-redirs = 0\nsilent\nshow-error\n");
    // Status code appended after the body so we can split it back out.
    cfg.push_str("write-out = \"\\n__HOSTCODE_STATUS__:%{http_code}\"\n");
    for (name, value) in &req.headers {
        cfg.push_str(&format!(
            "header = \"{}: {}\"\n",
            config_escape(name)?,
            config_escape(value)?
        ));
    }
    if let (Some((name, prefix, _env)), Some(secret)) = (&req.secret_header, secret) {
        if secret.chars().any(|c| c.is_control()) {
            return Err(TransportError::BadHeader(name.clone()));
        }
        cfg.push_str(&format!(
            "header = \"{}: {}{}\"\n",
            config_escape(name)?,
            config_escape(prefix)?,
            config_escape(secret)?
        ));
    }
    if !req.body.is_empty() {
        cfg.push_str(&format!("data-binary = \"{}\"\n", config_escape(&req.body)?));
    }
    Ok(cfg)
}

fn split_status(stdout: &str) -> (u16, String) {
    if let Some(at) = stdout.rfind("\n__HOSTCODE_STATUS__:") {
        let (body, tail) = stdout.split_at(at);
        let status = tail
            .trim_start_matches("\n__HOSTCODE_STATUS__:")
            .trim()
            .parse::<u16>()
            .unwrap_or(0);
        (status, body.to_string())
    } else {
        (0, stdout.to_string())
    }
}

/// Production transport: system curl, trust-gated.
pub struct CurlTransport {
    pub trusted: bool,
    pub curl_program: String,
    pub additional_allowed_hosts: Vec<String>,
}

impl CurlTransport {
    pub fn new(trusted: bool) -> Self {
        Self {
            trusted,
            curl_program: "curl".to_string(),
            additional_allowed_hosts: Vec::new(),
        }
    }
}

impl Transport for CurlTransport {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        if !self.trusted {
            return Err(TransportError::Untrusted);
        }
        validate_request(req, &self.additional_allowed_hosts)?;
        let secret = match &req.secret_header {
            Some((_, _, env)) => Some(
                std::env::var(env)
                    .map_err(|_| TransportError::SecretEnvMissing(env.clone()))?,
            ),
            None => None,
        };
        let config = build_config(req, secret.as_deref())?;
        let mut child = Command::new(&self.curl_program)
            .args(["-K", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| TransportError::SpawnFailed(e.to_string()))?;
        child
            .stdin
            .take()
            .expect("stdin piped")
            .write_all(config.as_bytes())
            .map_err(|e| TransportError::Network(e.to_string()))?;
        let out = child
            .wait_with_output()
            .map_err(|e| TransportError::Network(e.to_string()))?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let (status, body) = split_status(&stdout);
        if status == 0 {
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            return Err(TransportError::Network(stderr.trim().to_string()));
        }
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(TransportError::Network("response too large".into()));
        }
        Ok(HttpResponse { status, body })
    }
}

/// Bounded retry: only 429/5xx, at most `max_attempts`, backoff capped.
/// Deterministic (no jitter source in zero-dependency std worth trusting
/// for this); the cap is what protects the provider and the user.
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_backoff: Duration,
    pub max_backoff: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_backoff: Duration::from_millis(500),
            max_backoff: Duration::from_secs(8),
        }
    }
}

impl RetryPolicy {
    pub fn should_retry(&self, attempt: u32, status: u16) -> bool {
        attempt + 1 < self.max_attempts && (status == 429 || (500..600).contains(&status))
    }
    pub fn backoff(&self, attempt: u32) -> Duration {
        let scaled = self.base_backoff.saturating_mul(1u32 << attempt.min(10));
        scaled.min(self.max_backoff)
    }
}

/// Send with retry. `sleep` is injected so tests never actually wait.
pub fn send_with_retry<T: Transport>(
    transport: &T,
    req: &HttpRequest,
    policy: RetryPolicy,
    sleep: &dyn Fn(Duration),
) -> Result<HttpResponse, TransportError> {
    let mut attempt = 0;
    loop {
        let resp = transport.send(req)?;
        if policy.should_retry(attempt, resp.status) {
            sleep(policy.backoff(attempt));
            attempt += 1;
            continue;
        }
        if resp.status >= 400 {
            return Err(TransportError::Http {
                status: resp.status,
                body: resp.body,
            });
        }
        return Ok(resp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn req(url: &str) -> HttpRequest {
        HttpRequest {
            method: "POST".into(),
            url: url.into(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: "{}".into(),
            secret_header: Some((
                "Authorization".into(),
                "Bearer ".into(),
                "HOSTCODE_TEST_KEY".into(),
            )),
            timeout: Duration::from_secs(30),
        }
    }

    #[test]
    fn url_rules_fail_closed() {
        assert!(validate_url("https://api.openai.com/v1/chat").is_ok());
        assert!(validate_url("http://127.0.0.1:11434/api/chat").is_ok());
        assert_eq!(
            validate_url("https://evil.example.com/v1"),
            Err(TransportError::HostNotAllowed("evil.example.com".into()))
        );
        assert_eq!(
            validate_url("http://api.openai.com/v1"),
            Err(TransportError::PlainHttpNotLocal)
        );
        assert!(validate_url("https://user:pass@api.openai.com/v1").is_err());
        assert!(validate_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn custom_api_requires_https_hostname_and_explicit_host_allowlist() {
        assert_eq!(
            custom_api_host("https://api.example.com/v1").unwrap(),
            "api.example.com"
        );
        assert!(custom_api_host("http://api.example.com/v1").is_err());
        assert!(custom_api_host("https://127.0.0.1/v1").is_err());
        assert!(custom_api_host("https://127.1/v1").is_err());
        assert!(custom_api_host("https://0x7f000001/v1").is_err());
        assert!(custom_api_host("https://user:pass@api.example.com/v1").is_err());
        assert!(custom_api_host("https://api.example.com/?token=x").is_err());
        let host = vec!["api.example.com".to_string()];
        assert!(validate_url_with_additional_hosts(
            "https://api.example.com/v1/chat/completions",
            &host
        )
        .is_ok());
        assert!(validate_url("https://api.example.com/v1").is_err());
    }

    #[test]
    fn untrusted_never_spawns() {
        let t = CurlTransport::new(false);
        assert_eq!(
            t.send(&req("https://api.openai.com/v1")),
            Err(TransportError::Untrusted)
        );
    }

    #[test]
    fn secret_not_in_debug_or_config_errors() {
        let r = req("https://api.openai.com/v1");
        let dbg = format!("{r:?}");
        assert!(dbg.contains("HOSTCODE_TEST_KEY"));
        assert!(!dbg.contains("{}")); // body never printed
        let cfg = build_config(&r, Some("sk-testsecretvalue123456")).unwrap();
        assert!(cfg.contains("Authorization: Bearer sk-testsecretvalue123456"));
        // ...but the request value itself holds no secret anywhere.
        assert!(!format!("{r:?}").contains("sk-test"));
    }

    #[test]
    fn secret_in_plain_header_rejected() {
        let mut r = req("https://api.openai.com/v1");
        r.headers.push((
            "X-Key".into(),
            "sk-1234567890abcdefghijklmnop".into(),
        ));
        assert!(matches!(
            validate_request(&r, &[]),
            Err(TransportError::BadHeader(_))
        ));
    }

    /// Real CurlTransport against a loopback HTTP server: proves the
    /// spawn + stdin-config + status-split + secret-header path end to
    /// end without any provider key or external network. Skips (does
    /// not fake-pass) when curl is absent on the machine.
    #[test]
    fn curl_round_trip_loopback() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        if Command::new("curl").arg("--version").output().is_err() {
            eprintln!("skip: curl not present");
            return;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 1024];
            loop {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        got.extend_from_slice(&buf[..n]);
                        if String::from_utf8_lossy(&got).contains("\"ping\"") { break; }
                    }
                    Err(_) => break,
                }
            }
            let body = "{\"choices\":[{\"message\":{\"content\":\"pong\"}}]}";
            let _ = sock.write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(), body).as_bytes());
            String::from_utf8_lossy(&got).into_owned()
        });
        std::env::set_var("HOSTCODE_TEST_KEY", "test-only-not-a-real-key");
        let t = CurlTransport::new(true);
        let mut r = req(&format!("http://127.0.0.1:{port}/v1/chat/completions"));
        r.body = "{\"ping\":1}".into();
        let resp = t.send(&r).expect("loopback curl round trip");
        std::env::remove_var("HOSTCODE_TEST_KEY");
        assert_eq!(resp.status, 200);
        assert!(resp.body.contains("pong"), "{}", resp.body);
        let seen = server.join().unwrap();
        assert!(seen.contains("POST /v1/chat/completions"), "{seen}");
        assert!(seen.contains("Authorization: Bearer test-only-not-a-real-key"), "{seen}");
    }

    struct Fake {
        statuses: RefCell<Vec<u16>>,
    }
    impl Transport for Fake {
        fn send(&self, _req: &HttpRequest) -> Result<HttpResponse, TransportError> {
            let status = self.statuses.borrow_mut().remove(0);
            Ok(HttpResponse {
                status,
                body: "ok".into(),
            })
        }
    }

    #[test]
    fn retry_only_on_429_and_5xx_bounded() {
        let fake = Fake {
            statuses: RefCell::new(vec![500, 429, 200]),
        };
        let slept = RefCell::new(Vec::new());
        let resp = send_with_retry(
            &fake,
            &req("https://api.openai.com/v1"),
            RetryPolicy::default(),
            &|d| slept.borrow_mut().push(d),
        )
        .unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(slept.borrow().len(), 2);

        let fake = Fake {
            statuses: RefCell::new(vec![400]),
        };
        let err = send_with_retry(
            &fake,
            &req("https://api.openai.com/v1"),
            RetryPolicy::default(),
            &|_| panic!("must not sleep on 400"),
        )
        .unwrap_err();
        assert!(matches!(err, TransportError::Http { status: 400, .. }));
    }

    #[test]
    fn status_split_and_backoff_cap() {
        let (status, body) = split_status("hello\n__HOSTCODE_STATUS__:201");
        assert_eq!((status, body.as_str()), (201, "hello"));
        let p = RetryPolicy::default();
        assert_eq!(p.backoff(20), p.max_backoff);
        assert!(!p.should_retry(2, 500)); // attempts exhausted
    }
}
