//! Provider catalog + router. API-first: every cloud provider is reached
//! through its official HTTPS API with the user's own key from the
//! environment. No key is ever read from a config file or logged.

use crate::{secret_from_env, AiError, CancelToken, ChatRequest, SecretString, StreamEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind { OpenAiCompatible, Gemini, Anthropic, LocalOllama }

#[derive(Debug, Clone, Copy)]
pub struct ProviderSpec {
    pub id: &'static str,
    pub kind: ProviderKind,
    pub base_url: &'static str,
    pub env_key: &'static str,
    pub default_model: &'static str,
    pub local: bool,
}

/// Official endpoints only. Keys come from these env vars, set by the user.
pub const CATALOG: &[ProviderSpec] = &[
    ProviderSpec { id: "openai", kind: ProviderKind::OpenAiCompatible, base_url: "https://api.openai.com/v1", env_key: "OPENAI_API_KEY", default_model: "gpt-4o-mini", local: false },
    ProviderSpec { id: "gemini", kind: ProviderKind::Gemini, base_url: "https://generativelanguage.googleapis.com/v1beta", env_key: "GEMINI_API_KEY", default_model: "gemini-2.0-flash", local: false },
    ProviderSpec { id: "anthropic", kind: ProviderKind::Anthropic, base_url: "https://api.anthropic.com/v1", env_key: "ANTHROPIC_API_KEY", default_model: "claude-sonnet-4-5", local: false },
    ProviderSpec { id: "groq", kind: ProviderKind::OpenAiCompatible, base_url: "https://api.groq.com/openai/v1", env_key: "GROQ_API_KEY", default_model: "llama-3.3-70b-versatile", local: false },
    ProviderSpec { id: "openrouter", kind: ProviderKind::OpenAiCompatible, base_url: "https://openrouter.ai/api/v1", env_key: "OPENROUTER_API_KEY", default_model: "openai/gpt-4o-mini", local: false },
    ProviderSpec { id: "ollama", kind: ProviderKind::LocalOllama, base_url: "http://127.0.0.1:11434", env_key: "", default_model: "qwen2.5-coder:3b", local: true },
];

pub fn spec(id: &str) -> Option<&'static ProviderSpec> { CATALOG.iter().find(|p| p.id == id) }

/// A provider is usable when its key env var is set (cloud) or it is local.
pub fn is_configured(p: &ProviderSpec) -> bool {
    p.local || secret_from_env(p.env_key).is_some()
}

/// Router order: configured cloud providers first (API-first), local last
/// as offline fallback. Unconfigured providers are skipped, never faked.
pub fn route() -> Vec<&'static ProviderSpec> {
    let mut v: Vec<_> = CATALOG.iter().filter(|p| is_configured(p)).collect();
    v.sort_by_key(|p| p.local);
    v
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Build the chat request body for a provider kind. Pure function, tested.
pub fn request_body(kind: ProviderKind, req: &ChatRequest) -> String {
    let model = json_escape(&req.model);
    let prompt = json_escape(&req.prompt);
    match kind {
        ProviderKind::OpenAiCompatible => format!(
            "{{\"model\":\"{model}\",\"messages\":[{{\"role\":\"user\",\"content\":\"{prompt}\"}}],\"max_tokens\":{}}}",
            req.max_tokens),
        ProviderKind::Anthropic => format!(
            "{{\"model\":\"{model}\",\"max_tokens\":{},\"messages\":[{{\"role\":\"user\",\"content\":\"{prompt}\"}}]}}",
            req.max_tokens),
        ProviderKind::Gemini => format!(
            "{{\"contents\":[{{\"parts\":[{{\"text\":\"{prompt}\"}}]}}]}}"),
        ProviderKind::LocalOllama => format!(
            "{{\"model\":\"{model}\",\"prompt\":\"{prompt}\",\"stream\":false}}"),
    }
}

pub fn endpoint(p: &ProviderSpec, model: &str) -> String {
    match p.kind {
        ProviderKind::OpenAiCompatible => format!("{}/chat/completions", p.base_url),
        ProviderKind::Anthropic => format!("{}/messages", p.base_url),
        ProviderKind::Gemini => format!("{}/models/{}:generateContent", p.base_url, model),
        ProviderKind::LocalOllama => format!("{}/api/generate", p.base_url),
    }
}

/// Extract the first JSON string value for `key` (handles \" escapes).
/// Enough for chat responses without a JSON dependency; fails closed.
pub fn extract_text(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let at = json.find(&pat)? + pat.len();
    let rest = json[at..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'), 't' => out.push('\t'), 'r' => out.push('\r'),
                '"' => out.push('"'), '\\' => out.push('\\'), '/' => out.push('/'),
                'u' => { let h: String = chars.by_ref().take(4).collect();
                         out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?); }
                _ => return None,
            },
            c => out.push(c),
        }
    }
    None
}

/// Response text key per provider kind.
pub fn response_text(kind: ProviderKind, json: &str) -> Option<String> {
    match kind {
        ProviderKind::OpenAiCompatible | ProviderKind::Anthropic => extract_text(json, "content")
            .or_else(|| extract_text(json, "text")),
        ProviderKind::Gemini => extract_text(json, "text"),
        ProviderKind::LocalOllama => extract_text(json, "response"),
    }
}

/// One configured provider ready to call. The HTTP transport is injected
/// so tests never touch the network and the GUI/CLI choose the transport.
pub struct ApiProvider {
    pub spec: &'static ProviderSpec,
    pub key: Option<SecretString>,
}
impl ApiProvider {
    pub fn from_env(id: &str) -> Result<Self, AiError> {
        let spec = spec(id).ok_or_else(|| AiError::Invalid(format!("unknown provider {id}")))?;
        let key = if spec.local { None } else {
            Some(secret_from_env(spec.env_key)
                .ok_or_else(|| AiError::Invalid(format!("{} not set (env only)", spec.env_key)))?)
        };
        Ok(Self { spec, key })
    }
    pub fn chat_with<F>(&self, req: &ChatRequest, cancel: &CancelToken,
        transport: F, sink: &mut dyn FnMut(StreamEvent)) -> Result<(), AiError>
    where F: FnOnce(&str, &str, Option<&SecretString>) -> Result<String, AiError> {
        cancel.check()?;
        let url = endpoint(self.spec, &req.model);
        let body = request_body(self.spec.kind, req);
        let json = transport(&url, &body, self.key.as_ref())?;
        cancel.check()?;
        let text = response_text(self.spec.kind, &json)
            .ok_or_else(|| AiError::Provider("no text in provider response".into()))?;
        sink(StreamEvent::Text(text));
        sink(StreamEvent::Done);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn req() -> ChatRequest { ChatRequest { model: "m\"1".into(), prompt: "hi\n\"x\"".into(), max_tokens: 8 } }
    #[test] fn catalog_official_https() {
        for p in CATALOG.iter().filter(|p| !p.local) { assert!(p.base_url.starts_with("https://")); assert!(!p.env_key.is_empty()); }
        assert!(spec("ollama").unwrap().local);
        assert!(spec("nope").is_none());
    }
    #[test] fn body_escapes() {
        let b = request_body(ProviderKind::OpenAiCompatible, &req());
        assert!(b.contains("hi\\n\\\"x\\\"")); assert!(b.contains("\"max_tokens\":8"));
        assert!(request_body(ProviderKind::Gemini, &req()).contains("contents"));
    }
    #[test] fn endpoints() {
        assert!(endpoint(spec("openai").unwrap(), "m").ends_with("/chat/completions"));
        assert!(endpoint(spec("gemini").unwrap(), "g").contains("models/g:generateContent"));
    }
    #[test] fn extract_and_response() {
        assert_eq!(extract_text(r#"{"content":"a\nb"}"#, "content").unwrap(), "a\nb");
        assert_eq!(response_text(ProviderKind::LocalOllama, r#"{"response":"ok"}"#).unwrap(), "ok");
        assert!(extract_text("{}", "content").is_none());
    }
    #[test] fn missing_key_fails_closed() {
        std::env::remove_var("OPENAI_API_KEY");
        assert!(ApiProvider::from_env("openai").is_err());
        assert!(ApiProvider::from_env("ollama").is_ok());
    }
    #[test] fn chat_with_fake_transport() {
        let p = ApiProvider::from_env("ollama").unwrap();
        let mut ev = vec![];
        p.chat_with(&req(), &CancelToken::new(),
            |url, _b, _k| { assert!(url.contains("127.0.0.1")); Ok(r#"{"response":"done"}"#.into()) },
            &mut |e| ev.push(e)).unwrap();
        assert_eq!(ev.len(), 2);
    }
}
