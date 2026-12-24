//! HostCode agent runtime — original clean-room code by ViBAAN.
//!
//! V11: live HTTPS transport (trust-gated system `curl`, no shell, secret
//!      only via stdin config, never in argv/logs) + chat client with
//!      bounded retry. Zero third-party dependencies: TLS is delegated to
//!      the system curl binary instead of a bundled TLS stack.
//! V12: sandboxed workspace tools (see `sandbox` module when present).
//!
//! Fail-closed everywhere: no trust, no network; unknown host, no network;
//! secret in a header value or config file, rejected.

pub mod chat;
pub mod research;
pub mod sandbox;
pub mod tooloop;
pub mod transport;

/// Redact anything that looks like a bearer/API secret from text that may
/// be shown to the user or written to a proof card. Conservative: whole
/// token replaced, surrounding text kept.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for token in text.split_inclusive(|c: char| c.is_whitespace()) {
        let trimmed = token.trim_end();
        let suffix = &token[trimmed.len()..];
        if looks_like_secret(trimmed) {
            out.push_str("[redacted]");
            out.push_str(suffix);
        } else {
            out.push_str(token);
        }
    }
    out
}

fn looks_like_secret(token: &str) -> bool {
    let t = token.trim_matches(|c| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')'));
    if t.len() < 16 {
        return false;
    }
    // Common key prefixes, plus long opaque tokens with mixed classes.
    const PREFIXES: [&str; 6] = ["sk-", "sk-ant-", "AIza", "gsk_", "xai-", "ghp_"];
    if PREFIXES.iter().any(|p| t.starts_with(p)) {
        return true;
    }
    let classes = [
        t.chars().any(|c| c.is_ascii_lowercase()),
        t.chars().any(|c| c.is_ascii_uppercase()),
        t.chars().any(|c| c.is_ascii_digit()),
    ]
    .iter()
    .filter(|b| **b)
    .count();
    t.len() >= 32
        && classes == 3
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Escape a string for inclusion inside a JSON string literal.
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

/// Extract and unescape the first JSON string value for `key`, e.g.
/// `"content": "..."`. Deliberately small: first match wins, which matches
/// the shape of the provider responses HostCode consumes. Returns None
/// when the key or a well-formed string is absent (fail-closed parsing).
pub fn json_string_field<'a>(json: &'a str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0;
    loop {
        let at = json[search_from..].find(&needle)? + search_from;
        let rest = json[at + needle.len()..].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('"') {
                return parse_json_string(rest);
            }
        }
        search_from = at + needle.len();
    }
}

fn parse_json_string(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000c}'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
    None // unterminated string
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_hides_keys_keeps_words() {
        let s = redact("key sk-1234567890abcdefghij failed for model host-1");
        assert!(!s.contains("sk-1234"), "{s}");
        assert!(s.contains("failed for model host-1"), "{s}");
    }

    #[test]
    fn json_escape_and_extract_roundtrip() {
        let body = format!("{{\"content\":\"{}\"}}", json_escape("a\"b\nc\\d"));
        assert_eq!(json_string_field(&body, "content").unwrap(), "a\"b\nc\\d");
        assert_eq!(json_string_field(&body, "missing"), None);
        assert_eq!(json_string_field("{\"content\":123}", "content"), None);
    }
}
