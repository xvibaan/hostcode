//! Chat client over the V11 transport.
//!
//! One request shape per provider family, built as plain JSON text with
//! proper escaping. The reply text is extracted fail-closed: if the
//! expected field is missing, the caller gets an error, never a guess.
//! API keys come from the environment only (see transport).

use crate::transport::{
    send_with_retry, HttpRequest, RetryPolicy, Transport, TransportError,
};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    /// OpenAI / Groq / OpenRouter style: /chat/completions, Bearer key.
    OpenAiCompatible,
    /// Anthropic Messages API: x-api-key header.
    Anthropic,
    /// Google Gemini generateContent: x-goog-api-key header.
    Gemini,
    /// Local Ollama on 127.0.0.1, no key.
    OllamaLocal,
}

#[derive(Debug, Clone)]
pub struct ChatConfig {
    pub kind: ProviderKind,
    pub base_url: String,
    pub model: String,
    /// Environment variable holding the key; None for local Ollama.
    pub secret_env: Option<String>,
    pub max_tokens: u32,
    pub timeout: Duration,
}

impl ChatConfig {
    pub fn openai(model: &str) -> Self {
        Self {
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".into(),
            model: model.into(),
            secret_env: Some("OPENAI_API_KEY".into()),
            max_tokens: 2048,
            timeout: Duration::from_secs(60),
        }
    }
    pub fn anthropic(model: &str) -> Self {
        Self {
            kind: ProviderKind::Anthropic,
            base_url: "https://api.anthropic.com/v1".into(),
            model: model.into(),
            secret_env: Some("ANTHROPIC_API_KEY".into()),
            max_tokens: 2048,
            timeout: Duration::from_secs(60),
        }
    }
    pub fn gemini(model: &str) -> Self {
        Self {
            kind: ProviderKind::Gemini,
            base_url: "https://generativelanguage.googleapis.com/v1beta".into(),
            model: model.into(),
            secret_env: Some("GEMINI_API_KEY".into()),
            max_tokens: 2048,
            timeout: Duration::from_secs(60),
        }
    }
    pub fn ollama(model: &str) -> Self {
        Self {
            kind: ProviderKind::OllamaLocal,
            base_url: "http://127.0.0.1:11434".into(),
            model: model.into(),
            secret_env: None,
            max_tokens: 2048,
            timeout: Duration::from_secs(120),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String, // "system" | "user" | "assistant"
    pub content: String,
}

impl ChatMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
        }
    }
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: content.into(),
        }
    }
}

fn messages_json(messages: &[ChatMessage]) -> String {
    let parts: Vec<String> = messages
        .iter()
        .map(|m| {
            format!(
                "{{\"role\":\"{}\",\"content\":\"{}\"}}",
                crate::json_escape(&m.role),
                crate::json_escape(&m.content)
            )
        })
        .collect();
    format!("[{}]", parts.join(","))
}

/// Build the HTTP request for one chat turn. Pure function: testable
/// without any network, and the secret is referenced by env name only.
pub fn build_chat_request(cfg: &ChatConfig, messages: &[ChatMessage]) -> HttpRequest {
    let base = cfg.base_url.trim_end_matches('/');
    let (url, body, secret_header) = match cfg.kind {
        ProviderKind::OpenAiCompatible => (
            format!("{base}/chat/completions"),
            format!(
                "{{\"model\":\"{}\",\"messages\":{},\"max_tokens\":{}}}",
                crate::json_escape(&cfg.model),
                messages_json(messages),
                cfg.max_tokens
            ),
            cfg.secret_env
                .clone()
                .map(|env| ("Authorization".into(), "Bearer ".into(), env)),
        ),
        ProviderKind::Anthropic => (
            format!("{base}/messages"),
            format!(
                "{{\"model\":\"{}\",\"messages\":{},\"max_tokens\":{}}}",
                crate::json_escape(&cfg.model),
                messages_json(
                    &messages
                        .iter()
                        .filter(|m| m.role != "system")
                        .cloned()
                        .collect::<Vec<_>>(),
                ),
                cfg.max_tokens
            ),
            cfg.secret_env
                .clone()
                .map(|env| ("x-api-key".into(), String::new(), env)),
        ),
        ProviderKind::Gemini => {
            let text = messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n\n");
            (
                format!("{base}/models/{}:generateContent", cfg.model),
                format!(
                    "{{\"contents\":[{{\"parts\":[{{\"text\":\"{}\"}}]}}]}}",
                    crate::json_escape(&text)
                ),
                cfg.secret_env
                    .clone()
                    .map(|env| ("x-goog-api-key".into(), String::new(), env)),
            )
        }
        ProviderKind::OllamaLocal => (
            format!("{base}/api/chat"),
            format!(
                "{{\"model\":\"{}\",\"messages\":{},\"stream\":false}}",
                crate::json_escape(&cfg.model),
                messages_json(messages)
            ),
            None,
        ),
    };
    let mut headers = vec![("Content-Type".into(), "application/json".into())];
    if cfg.kind == ProviderKind::Anthropic {
        headers.push(("anthropic-version".into(), "2023-06-01".into()));
    }
    HttpRequest {
        method: "POST".into(),
        url,
        headers,
        body,
        secret_header,
        timeout: cfg.timeout,
    }
}

/// Extract reply text from a provider response body, fail-closed.
pub fn extract_reply(kind: ProviderKind, body: &str) -> Result<String, TransportError> {
    let field = match kind {
        ProviderKind::OpenAiCompatible | ProviderKind::OllamaLocal => "content",
        ProviderKind::Anthropic | ProviderKind::Gemini => "text",
    };
    crate::json_string_field(body, field).ok_or_else(|| TransportError::Http {
        status: 200,
        body: format!(
            "reply field '{field}' missing in provider response: {}",
            crate::redact(&body.chars().take(200).collect::<String>())
        ),
    })
}

/// One full chat turn with bounded retry over any transport.
pub fn chat<T: Transport>(
    transport: &T,
    cfg: &ChatConfig,
    messages: &[ChatMessage],
) -> Result<String, TransportError> {
    let req = build_chat_request(cfg, messages);
    let resp = send_with_retry(transport, &req, RetryPolicy::default(), &std::thread::sleep)?;
    extract_reply(cfg.kind, &resp.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::HttpResponse;
    use std::cell::RefCell;

    struct FakeOk {
        seen_url: RefCell<String>,
        seen_body: RefCell<String>,
    }
    impl Transport for FakeOk {
        fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
            *self.seen_url.borrow_mut() = req.url.clone();
            *self.seen_body.borrow_mut() = req.body.clone();
            Ok(HttpResponse {
                status: 200,
                body: "{\"choices\":[{\"message\":{\"content\":\"namaste Host\"}}]}".into(),
            })
        }
    }

    #[test]
    fn openai_request_shape_and_reply() {
        let fake = FakeOk {
            seen_url: RefCell::new(String::new()),
            seen_body: RefCell::new(String::new()),
        };
        let cfg = ChatConfig::openai("gpt-test");
        let reply = chat(&fake, &cfg, &[ChatMessage::user("hi \"there\"")]).unwrap();
        assert_eq!(reply, "namaste Host");
        assert_eq!(
            fake.seen_url.borrow().as_str(),
            "https://api.openai.com/v1/chat/completions"
        );
        assert!(fake.seen_body.borrow().contains("hi \\\"there\\\""));
    }

    #[test]
    fn provider_urls_and_secret_env_names() {
        let msgs = [ChatMessage::user("x")];
        let a = build_chat_request(&ChatConfig::anthropic("claude-test"), &msgs);
        assert_eq!(a.url, "https://api.anthropic.com/v1/messages");
        assert_eq!(a.secret_header.unwrap().2, "ANTHROPIC_API_KEY");
        let g = build_chat_request(&ChatConfig::gemini("gemini-test"), &msgs);
        assert!(g.url.ends_with("/models/gemini-test:generateContent"));
        let o = build_chat_request(&ChatConfig::ollama("qwen-test"), &msgs);
        assert_eq!(o.url, "http://127.0.0.1:11434/api/chat");
        assert!(o.secret_header.is_none());
    }

    #[test]
    fn missing_reply_field_fails_closed() {
        assert!(extract_reply(ProviderKind::OpenAiCompatible, "{\"error\":{}}").is_err());
        assert_eq!(
            extract_reply(ProviderKind::Gemini, "{\"text\":\"ok\"}").unwrap(),
            "ok"
        );
    }
}
