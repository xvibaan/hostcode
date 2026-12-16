//! V4: LSP client core — zero-dependency JSON value, JSON-RPC framing,
//! request builders (initialize / didOpen / hover / definition /
//! completion), diagnostics parsing, and a trust-gated server launcher.
//! Fail-closed: a language server never starts in an untrusted workspace,
//! and server output is size-capped and secret-redacted before display.

use crate::{redact_secrets, Workspace};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// Minimal JSON value (enough for LSP messages).
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    pub fn obj(pairs: Vec<(&str, Json)>) -> Json {
        Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.get(key),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Num(n) => Some(*n as i64),
            _ => None,
        }
    }

    pub fn to_string_compact(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }
    fn write(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 9e15 {
                    out.push_str(&format!("{}", *n as i64));
                } else {
                    out.push_str(&format!("{n}"));
                }
            }
            Json::Str(s) => write_json_string(s, out),
            Json::Arr(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    v.write(out);
                }
                out.push(']');
            }
            Json::Obj(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 { out.push(','); }
                    write_json_string(k, out);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }

    pub fn parse(text: &str) -> Result<Json, String> {
        let bytes: Vec<char> = text.chars().collect();
        let mut pos = 0usize;
        let v = parse_value(&bytes, &mut pos)?;
        skip_ws(&bytes, &mut pos);
        if pos != bytes.len() {
            return Err(format!("trailing data at {pos}"));
        }
        Ok(v)
    }
}

fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn skip_ws(b: &[char], pos: &mut usize) {
    while *pos < b.len() && b[*pos].is_whitespace() {
        *pos += 1;
    }
}

fn parse_value(b: &[char], pos: &mut usize) -> Result<Json, String> {
    skip_ws(b, pos);
    match b.get(*pos) {
        Some('{') => {
            *pos += 1;
            let mut map = BTreeMap::new();
            skip_ws(b, pos);
            if b.get(*pos) == Some(&'}') {
                *pos += 1;
                return Ok(Json::Obj(map));
            }
            loop {
                skip_ws(b, pos);
                let key = match parse_value(b, pos)? {
                    Json::Str(s) => s,
                    _ => return Err("object key must be string".into()),
                };
                skip_ws(b, pos);
                if b.get(*pos) != Some(&':') {
                    return Err("expected ':'".into());
                }
                *pos += 1;
                let val = parse_value(b, pos)?;
                map.insert(key, val);
                skip_ws(b, pos);
                match b.get(*pos) {
                    Some(',') => *pos += 1,
                    Some('}') => {
                        *pos += 1;
                        return Ok(Json::Obj(map));
                    }
                    _ => return Err("expected ',' or '}'".into()),
                }
            }
        }
        Some('[') => {
            *pos += 1;
            let mut arr = Vec::new();
            skip_ws(b, pos);
            if b.get(*pos) == Some(&']') {
                *pos += 1;
                return Ok(Json::Arr(arr));
            }
            loop {
                arr.push(parse_value(b, pos)?);
                skip_ws(b, pos);
                match b.get(*pos) {
                    Some(',') => *pos += 1,
                    Some(']') => {
                        *pos += 1;
                        return Ok(Json::Arr(arr));
                    }
                    _ => return Err("expected ',' or ']'".into()),
                }
            }
        }
        Some('"') => Ok(Json::Str(parse_string(b, pos)?)),
        Some('t') => expect_lit(b, pos, "true", Json::Bool(true)),
        Some('f') => expect_lit(b, pos, "false", Json::Bool(false)),
        Some('n') => expect_lit(b, pos, "null", Json::Null),
        Some(c) if *c == '-' || c.is_ascii_digit() => {
            let start = *pos;
            while *pos < b.len()
                && (b[*pos].is_ascii_digit() || matches!(b[*pos], '-' | '+' | '.' | 'e' | 'E'))
            {
                *pos += 1;
            }
            let s: String = b[start..*pos].iter().collect();
            s.parse::<f64>()
                .map(Json::Num)
                .map_err(|_| format!("bad number {s}"))
        }
        _ => Err(format!("unexpected char at {pos}")),
    }
}

fn expect_lit(b: &[char], pos: &mut usize, lit: &str, val: Json) -> Result<Json, String> {
    for ch in lit.chars() {
        if b.get(*pos) != Some(&ch) {
            return Err(format!("expected {lit}"));
        }
        *pos += 1;
    }
    Ok(val)
}

fn parse_string(b: &[char], pos: &mut usize) -> Result<String, String> {
    if b.get(*pos) != Some(&'"') {
        return Err("expected string".into());
    }
    *pos += 1;
    let mut out = String::new();
    loop {
        match b.get(*pos) {
            None => return Err("unterminated string".into()),
            Some('"') => {
                *pos += 1;
                return Ok(out);
            }
            Some('\\') => {
                *pos += 1;
                match b.get(*pos) {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('/') => out.push('/'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('b') => out.push('\u{0008}'),
                    Some('f') => out.push('\u{000c}'),
                    Some('u') => {
                        let hex: String = b
                            .get(*pos + 1..*pos + 5)
                            .ok_or("bad \\u escape")?
                            .iter()
                            .collect();
                        let code = u32::from_str_radix(&hex, 16)
                            .map_err(|_| "bad \\u escape".to_string())?;
                        // Surrogate pairs: combine when a low surrogate follows.
                        if (0xD800..0xDC00).contains(&code)
                            && b.get(*pos + 5) == Some(&'\\')
                            && b.get(*pos + 6) == Some(&'u')
                        {
                            let hex2: String = b
                                .get(*pos + 7..*pos + 11)
                                .ok_or("bad surrogate")?
                                .iter()
                                .collect();
                            let low = u32::from_str_radix(&hex2, 16)
                                .map_err(|_| "bad surrogate".to_string())?;
                            let combined =
                                0x10000 + ((code - 0xD800) << 10) + (low.wrapping_sub(0xDC00));
                            out.push(char::from_u32(combined).unwrap_or('\u{fffd}'));
                            *pos += 10;
                        } else {
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                            *pos += 4;
                        }
                    }
                    _ => return Err("bad escape".into()),
                }
                *pos += 1;
            }
            Some(c) => {
                out.push(*c);
                *pos += 1;
            }
        }
    }
}

/// LSP base-protocol framing: `Content-Length: N\r\n\r\n<body>`.
pub fn frame_message(body: &str) -> Vec<u8> {
    format!("Content-Length: {}\r\n\r\n{}", body.len(), body).into_bytes()
}

/// Read one framed message. Returns Ok(None) on clean EOF.
pub fn read_message<R: BufRead>(reader: &mut R) -> std::io::Result<Option<String>> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            content_length = v.trim().parse().ok();
        }
    }
    let len = content_length.ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "missing Content-Length")
    })?;
    if len > 16 * 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "LSP message too large (cap 16MiB)",
        ));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn request(id: i64, method: &str, params: Json) -> String {
    Json::obj(vec![
        ("jsonrpc", Json::Str("2.0".into())),
        ("id", Json::Num(id as f64)),
        ("method", Json::Str(method.into())),
        ("params", params),
    ])
    .to_string_compact()
}

fn notification(method: &str, params: Json) -> String {
    Json::obj(vec![
        ("jsonrpc", Json::Str("2.0".into())),
        ("method", Json::Str(method.into())),
        ("params", params),
    ])
    .to_string_compact()
}

pub fn initialize_request(id: i64, root_uri: &str) -> String {
    request(
        id,
        "initialize",
        Json::obj(vec![
            ("processId", Json::Null),
            ("rootUri", Json::Str(root_uri.into())),
            (
                "capabilities",
                Json::obj(vec![
                    (
                        "textDocument",
                        Json::obj(vec![
                            ("hover", Json::obj(vec![])),
                            ("definition", Json::obj(vec![])),
                            ("completion", Json::obj(vec![])),
                            (
                                "publishDiagnostics",
                                Json::obj(vec![("relatedInformation", Json::Bool(false))]),
                            ),
                        ]),
                    ),
                    ("workspace", Json::obj(vec![])),
                ]),
            ),
            (
                "clientInfo",
                Json::obj(vec![
                    ("name", Json::Str("HostCode".into())),
                    ("version", Json::Str(env!("CARGO_PKG_VERSION").into())),
                ]),
            ),
        ]),
    )
}

pub fn initialized_notification() -> String {
    notification("initialized", Json::obj(vec![]))
}

pub fn did_open_notification(uri: &str, language_id: &str, version: i64, text: &str) -> String {
    notification(
        "textDocument/didOpen",
        Json::obj(vec![(
            "textDocument",
            Json::obj(vec![
                ("uri", Json::Str(uri.into())),
                ("languageId", Json::Str(language_id.into())),
                ("version", Json::Num(version as f64)),
                ("text", Json::Str(text.into())),
            ]),
        )]),
    )
}

fn position_request(id: i64, method: &str, uri: &str, line: i64, character: i64) -> String {
    request(
        id,
        method,
        Json::obj(vec![
            (
                "textDocument",
                Json::obj(vec![("uri", Json::Str(uri.into()))]),
            ),
            (
                "position",
                Json::obj(vec![
                    ("line", Json::Num(line as f64)),
                    ("character", Json::Num(character as f64)),
                ]),
            ),
        ]),
    )
}

pub fn hover_request(id: i64, uri: &str, line: i64, character: i64) -> String {
    position_request(id, "textDocument/hover", uri, line, character)
}

pub fn definition_request(id: i64, uri: &str, line: i64, character: i64) -> String {
    position_request(id, "textDocument/definition", uri, line, character)
}

pub fn completion_request(id: i64, uri: &str, line: i64, character: i64) -> String {
    position_request(id, "textDocument/completion", uri, line, character)
}

pub fn shutdown_request(id: i64) -> String {
    request(id, "shutdown", Json::Null)
}

pub fn exit_notification() -> String {
    notification("exit", Json::Null)
}

/// One diagnostic from `textDocument/publishDiagnostics`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: i64,
    pub character: i64,
    pub severity: i64, // 1 Error, 2 Warning, 3 Information, 4 Hint
    pub message: String,
}

impl Diagnostic {
    pub fn severity_name(&self) -> &'static str {
        match self.severity {
            1 => "error",
            2 => "warning",
            3 => "info",
            _ => "hint",
        }
    }
}

/// Parse a publishDiagnostics notification; other messages yield None.
pub fn parse_diagnostics(msg: &Json) -> Option<(String, Vec<Diagnostic>)> {
    if msg.get("method")?.as_str()? != "textDocument/publishDiagnostics" {
        return None;
    }
    let params = msg.get("params")?;
    let uri = params.get("uri")?.as_str()?.to_string();
    let mut out = Vec::new();
    for d in params.get("diagnostics")?.as_arr()? {
        let start = d.get("range").and_then(|r| r.get("start"));
        out.push(Diagnostic {
            line: start.and_then(|s| s.get("line")).and_then(Json::as_i64).unwrap_or(0),
            character: start
                .and_then(|s| s.get("character"))
                .and_then(Json::as_i64)
                .unwrap_or(0),
            severity: d.get("severity").and_then(Json::as_i64).unwrap_or(1),
            message: redact_secrets(d.get("message").and_then(Json::as_str).unwrap_or("")),
        });
    }
    Some((uri, out))
}

/// Extract a human-readable hover text from a hover response result.
pub fn hover_text(result: &Json) -> Option<String> {
    let contents = result.get("contents")?;
    let text = match contents {
        Json::Str(s) => s.clone(),
        Json::Obj(_) => contents.get("value")?.as_str()?.to_string(),
        Json::Arr(items) => items
            .iter()
            .filter_map(|i| match i {
                Json::Str(s) => Some(s.clone()),
                _ => i.get("value").and_then(Json::as_str).map(str::to_string),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return None,
    };
    Some(redact_secrets(&text))
}

/// Extract (uri, line, character) targets from a definition result
/// (single Location, Location[], or LocationLink[]).
pub fn definition_targets(result: &Json) -> Vec<(String, i64, i64)> {
    let one = |loc: &Json| -> Option<(String, i64, i64)> {
        let uri = loc
            .get("uri")
            .or_else(|| loc.get("targetUri"))?
            .as_str()?
            .to_string();
        let range = loc
            .get("range")
            .or_else(|| loc.get("targetSelectionRange"))
            .or_else(|| loc.get("targetRange"))?;
        let start = range.get("start")?;
        Some((
            uri,
            start.get("line").and_then(Json::as_i64).unwrap_or(0),
            start.get("character").and_then(Json::as_i64).unwrap_or(0),
        ))
    };
    match result {
        Json::Arr(items) => items.iter().filter_map(one).collect(),
        Json::Obj(_) => one(result).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Completion labels from a completion result (array or {items:[...]}).
pub fn completion_labels(result: &Json, cap: usize) -> Vec<String> {
    let items: &[Json] = match result {
        Json::Arr(a) => a,
        _ => match result.get("items") {
            Some(Json::Arr(a)) => a,
            _ => &[],
        },
    };
    items
        .iter()
        .filter_map(|i| i.get("label").and_then(Json::as_str))
        .take(cap)
        .map(redact_secrets)
        .collect()
}

/// A running language server. Launch is trust-gated (fail-closed) and the
/// server gets no shell: program + args pass through as-is.
pub struct LspServer {
    child: Child,
    reader: BufReader<std::process::ChildStdout>,
    next_id: i64,
    /// Last stderr lines from the server (capped, redacted on display),
    /// so a server that dies at startup says why instead of a bare EOF.
    stderr_tail: Arc<Mutex<Vec<String>>>,
}

impl LspServer {
    pub fn launch(
        workspace: &Workspace,
        program: &str,
        args: &[&str],
    ) -> Result<LspServer, Box<dyn std::error::Error>> {
        workspace.require_trusted()?;
        let mut child = Command::new(program)
            .args(args)
            .current_dir(workspace.root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take().ok_or("no server stdout")?;
        let stderr_tail: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        if let Some(stderr) = child.stderr.take() {
            let tail = Arc::clone(&stderr_tail);
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines() {
                    let Ok(line) = line else { break };
                    if let Ok(mut buf) = tail.lock() {
                        buf.push(line);
                        if buf.len() > 20 {
                            buf.remove(0);
                        }
                    }
                }
            });
        }
        Ok(LspServer {
            child,
            reader: BufReader::new(stdout),
            next_id: 1,
            stderr_tail,
        })
    }

    fn send(&mut self, body: &str) -> std::io::Result<()> {
        let stdin = self.child.stdin.as_mut().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::BrokenPipe, "server stdin closed")
        })?;
        stdin.write_all(&frame_message(body))?;
        stdin.flush()
    }

    /// Send a request and wait for its response, collecting any
    /// diagnostics notifications that arrive meanwhile.
    pub fn call(
        &mut self,
        build: impl FnOnce(i64) -> String,
    ) -> Result<(Json, Vec<(String, Vec<Diagnostic>)>), Box<dyn std::error::Error>> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&build(id))?;
        let mut diagnostics = Vec::new();
        loop {
            let Some(raw) = read_message(&mut self.reader)? else {
                // Give the stderr thread a moment to deliver the reason.
                std::thread::sleep(std::time::Duration::from_millis(50));
                let detail = self
                    .stderr_tail
                    .lock()
                    .ok()
                    .and_then(|buf| buf.last().cloned())
                    .map(|line| format!(": {}", redact_secrets(line.trim())))
                    .unwrap_or_default();
                return Err(format!("language server closed the connection{detail}").into());
            };
            let msg = Json::parse(&raw)?;
            if let Some(d) = parse_diagnostics(&msg) {
                diagnostics.push(d);
                continue;
            }
            if msg.get("id").and_then(Json::as_i64) == Some(id) {
                if let Some(err) = msg.get("error") {
                    let message = err
                        .get("message")
                        .and_then(Json::as_str)
                        .unwrap_or("unknown LSP error");
                    return Err(redact_secrets(message).into());
                }
                return Ok((msg.get("result").cloned().unwrap_or(Json::Null), diagnostics));
            }
            // Other notifications/requests from the server are ignored.
        }
    }

    pub fn notify(&mut self, body: &str) -> std::io::Result<()> {
        self.send(body)
    }

    /// Read pending diagnostics without sending anything (non-blocking
    /// callers should use `call`; this drains until EOF or first batch).
    pub fn shutdown(mut self) {
        let _ = self.call(shutdown_request);
        let _ = self.send(&exit_notification());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let v = Json::parse(r#"{"a":[1,2.5,"x\né",true,null],"b":{"c":"d"}}"#).unwrap();
        assert_eq!(v.get("b").unwrap().get("c").unwrap().as_str(), Some("d"));
        let s = v.to_string_compact();
        assert_eq!(Json::parse(&s).unwrap(), v);
    }

    #[test]
    fn json_escapes_and_surrogates() {
        let v = Json::parse(r#""\ud83d\ude00 \"q\"""#).unwrap();
        assert_eq!(v.as_str(), Some("😀 \"q\""));
        assert!(Json::parse("{bad").is_err());
        assert!(Json::parse("[1,]").is_err());
    }

    #[test]
    fn framing_round_trip() {
        let body = initialize_request(1, "file:///tmp/ws");
        let framed = frame_message(&body);
        let mut reader = BufReader::new(&framed[..]);
        let got = read_message(&mut reader).unwrap().unwrap();
        assert_eq!(got, body);
        assert!(read_message(&mut reader).unwrap().is_none());
    }

    #[test]
    fn request_builders_shape() {
        let init = Json::parse(&initialize_request(7, "file:///w")).unwrap();
        assert_eq!(init.get("method").unwrap().as_str(), Some("initialize"));
        assert_eq!(init.get("id").unwrap().as_i64(), Some(7));
        let open = Json::parse(&did_open_notification("file:///w/a.rs", "rust", 1, "fn main(){}"))
            .unwrap();
        assert_eq!(
            open.get("params").unwrap().get("textDocument").unwrap()
                .get("languageId").unwrap().as_str(),
            Some("rust")
        );
        let def = Json::parse(&definition_request(3, "file:///w/a.rs", 4, 9)).unwrap();
        assert_eq!(def.get("method").unwrap().as_str(), Some("textDocument/definition"));
    }

    #[test]
    fn diagnostics_parse_and_redact() {
        let msg = Json::parse(
            r#"{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":"file:///w/a.rs","diagnostics":[{"range":{"start":{"line":2,"character":5},"end":{"line":2,"character":9}},"severity":1,"message":"api_key = sk-live-1234567890abcdef bad"}]}}"#,
        )
        .unwrap();
        let (uri, diags) = parse_diagnostics(&msg).unwrap();
        assert_eq!(uri, "file:///w/a.rs");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].line, 2);
        assert_eq!(diags[0].severity_name(), "error");
        assert!(!diags[0].message.contains("sk-live"));
        assert!(parse_diagnostics(&Json::parse(r#"{"method":"x"}"#).unwrap()).is_none());
    }

    #[test]
    fn hover_definition_completion_extract() {
        let hover = Json::parse(r#"{"contents":{"kind":"markdown","value":"fn main()"}}"#).unwrap();
        assert_eq!(hover_text(&hover).unwrap(), "fn main()");
        let def = Json::parse(
            r#"[{"uri":"file:///w/b.rs","range":{"start":{"line":10,"character":3},"end":{"line":10,"character":7}}}]"#,
        )
        .unwrap();
        assert_eq!(
            definition_targets(&def),
            vec![("file:///w/b.rs".to_string(), 10, 3)]
        );
        let comp = Json::parse(r#"{"items":[{"label":"println"},{"label":"print"}]}"#).unwrap();
        assert_eq!(completion_labels(&comp, 10), vec!["println", "print"]);
        assert_eq!(completion_labels(&comp, 1), vec!["println"]);
    }

    #[test]
    fn launch_blocked_when_untrusted() {
        let ws = Workspace::new(std::path::PathBuf::from("."));
        assert!(ws.require_trusted().is_err());
        assert!(LspServer::launch(&ws, "rust-analyzer", &[]).is_err());
    }
}
