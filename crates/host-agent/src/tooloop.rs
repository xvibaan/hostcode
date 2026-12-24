//! V26 model-driven tool execution loop. Original code.
//!
//! Principle: the model proposes, the host disposes. Every tool call
//! the model emits passes the sandbox capability gate; writes are
//! staged and commands are held until an explicit approval callback
//! says yes; unknown tools are denied, never guessed. The loop is
//! bounded (hard step budget, cancel flag checked every turn) and
//! side-effecting calls carry an idempotency key so a resumed run
//! never replays a write or command it already executed.
//!
//! Honest label: the loop is proven with scripted/fake transports in
//! tests. A live provider call needs the owner's own API key in the
//! environment and is not claimed as tested here.

use crate::chat::{build_chat_request, ChatConfig, ChatMessage, ProviderKind};
use crate::sandbox::{Sandbox, SandboxError};
use crate::transport::{send_with_retry, RetryPolicy, Transport, TransportError};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// Raw JSON object text for the arguments.
    pub args_json: String,
}

impl ToolCall {
    pub fn arg(&self, key: &str) -> Option<String> {
        crate::json_string_field(&self.args_json, key)
    }
    /// Idempotency key: stable hash of name + arguments.
    pub fn key(&self) -> String {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in self.name.bytes().chain(self.args_json.bytes()) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("{}:{h:016x}", self.name)
    }
    pub fn is_side_effect(&self) -> bool {
        matches!(self.name.as_str(), "propose_write" | "run_command")
    }
}

/// Tool definitions advertised to OpenAI-compatible providers.
pub const TOOL_DEFS_JSON: &str = concat!(
    "[",
    "{\"type\":\"function\",\"function\":{\"name\":\"read_file\",\"description\":\"Read a workspace file\",\"parameters\":{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"}},\"required\":[\"path\"]}}},",
    "{\"type\":\"function\",\"function\":{\"name\":\"list_dir\",\"description\":\"List a workspace directory\",\"parameters\":{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"}}}}},",
    "{\"type\":\"function\",\"function\":{\"name\":\"search_text\",\"description\":\"Search workspace text\",\"parameters\":{\"type\":\"object\",\"properties\":{\"query\":{\"type\":\"string\"}},\"required\":[\"query\"]}}},",
    "{\"type\":\"function\",\"function\":{\"name\":\"web_search\",\"description\":\"Search the public web and return source links\",\"parameters\":{\"type\":\"object\",\"properties\":{\"query\":{\"type\":\"string\"}},\"required\":[\"query\"]}}},",
    "{\"type\":\"function\",\"function\":{\"name\":\"open_page\",\"description\":\"Read a public HTTPS page as text; scripts and redirects are not run\",\"parameters\":{\"type\":\"object\",\"properties\":{\"url\":{\"type\":\"string\"}},\"required\":[\"url\"]}}},",
    "{\"type\":\"function\",\"function\":{\"name\":\"propose_write\",\"description\":\"Stage a file write for owner approval\",\"parameters\":{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"},\"content\":{\"type\":\"string\"}},\"required\":[\"path\",\"content\"]}}},",
    "{\"type\":\"function\",\"function\":{\"name\":\"run_command\",\"description\":\"Run an allowlisted program, held for owner approval\",\"parameters\":{\"type\":\"object\",\"properties\":{\"program\":{\"type\":\"string\"},\"args\":{\"type\":\"array\",\"items\":{\"type\":\"string\"}}},\"required\":[\"program\"]}}}",
    "]"
);

const ANTHROPIC_WEB_TOOLS_JSON: &str = concat!(
    "[",
    "{\"name\":\"web_search\",\"description\":\"Search the public web and return source links\",\"input_schema\":{\"type\":\"object\",\"properties\":{\"query\":{\"type\":\"string\"}},\"required\":[\"query\"]}},",
    "{\"name\":\"open_page\",\"description\":\"Read a public HTTPS page as text; scripts and redirects are not run\",\"input_schema\":{\"type\":\"object\",\"properties\":{\"url\":{\"type\":\"string\"}},\"required\":[\"url\"]}}",
    "]"
);

const GEMINI_WEB_TOOLS_JSON: &str = concat!(
    "[{\"functionDeclarations\":[",
    "{\"name\":\"web_search\",\"description\":\"Search the public web and return source links\",\"parameters\":{\"type\":\"object\",\"properties\":{\"query\":{\"type\":\"string\"}},\"required\":[\"query\"]}},",
    "{\"name\":\"open_page\",\"description\":\"Read a public HTTPS page as text; scripts and redirects are not run\",\"parameters\":{\"type\":\"object\",\"properties\":{\"url\":{\"type\":\"string\"}},\"required\":[\"url\"]}}",
    "]}]"
);

fn balanced_object(s: &str, start: usize) -> Option<String> {
    let bytes = s.as_bytes();
    if bytes.get(start) != Some(&b'{') {
        return None;
    }
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(s[start..=i].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

/// Parse tool calls out of a provider response body. Bounded and
/// fail-closed: shapes we do not recognise yield no calls, and the
/// caller treats the reply as plain text. Handles OpenAI-compatible
/// `tool_calls[].function`, Anthropic `tool_use` blocks and Gemini
/// `functionCall` parts.
pub fn parse_tool_calls(body: &str) -> Vec<ToolCall> {
    let mut calls = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = body[from..].find("\"name\"") {
        let at = from + rel;
        let window_end = (at + 600).min(body.len());
        let window = &body[at..window_end];
        let Some(name) = crate::json_string_field(window, "name") else {
            from = at + 6;
            continue;
        };
        // A real tool call has arguments/input/args nearby; a plain
        // "name" field elsewhere in the payload does not.
        let args = if let Some(a) = crate::json_string_field(window, "arguments") {
            Some(a)
        } else if let Some(pos) = window.find("\"input\"").or_else(|| window.find("\"args\"")) {
            window[pos..]
                .find('{')
                .and_then(|o| balanced_object(window, pos + o))
        } else {
            None
        };
        if let Some(args_json) = args {
            let id = crate::json_string_field(&body[at.saturating_sub(200)..at], "id")
                .unwrap_or_else(|| format!("call-{}", calls.len() + 1));
            if !calls
                .iter()
                .any(|c: &ToolCall| c.name == name && c.args_json == args_json)
            {
                calls.push(ToolCall {
                    id,
                    name,
                    args_json,
                });
            }
        }
        from = at + 6;
        if calls.len() >= 16 {
            break; // hard cap: a reply cannot flood the executor
        }
    }
    calls
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutcome {
    pub content: String,
    /// True when the call is staged/held waiting for owner approval.
    pub held: bool,
    pub denied: bool,
}

impl ToolOutcome {
    fn ok(content: String) -> Self {
        Self {
            content,
            held: false,
            denied: false,
        }
    }
    fn held(content: String) -> Self {
        Self {
            content,
            held: true,
            denied: false,
        }
    }
    fn denied(content: String) -> Self {
        Self {
            content,
            held: false,
            denied: true,
        }
    }
}

/// Executes model tool calls against the sandbox, behind approval.
pub struct Executor<'a> {
    pub sandbox: Sandbox,
    /// Asked before a staged write is applied or a command runs.
    /// Receives a human summary; returning false holds the call.
    pub approver: &'a dyn Fn(&str) -> bool,
    executed: HashSet<String>,
    pub events: Vec<String>,
}

impl<'a> Executor<'a> {
    pub fn new(sandbox: Sandbox, approver: &'a dyn Fn(&str) -> bool) -> Self {
        Self {
            sandbox,
            approver,
            executed: HashSet::new(),
            events: Vec::new(),
        }
    }

    /// Checkpoint of executed side-effect keys; restore before resume
    /// so finished writes/commands are never replayed.
    pub fn checkpoint(&self) -> String {
        let mut keys: Vec<&String> = self.executed.iter().collect();
        keys.sort();
        keys.iter()
            .map(|k| k.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }
    pub fn restore(&mut self, checkpoint: &str) {
        self.executed = checkpoint
            .split(',')
            .filter(|k| !k.is_empty())
            .map(|k| k.to_string())
            .collect();
    }

    pub fn execute(&mut self, call: &ToolCall) -> ToolOutcome {
        let key = call.key();
        if call.is_side_effect() && self.executed.contains(&key) {
            self.events
                .push(format!("duplicate suppressed {}", call.name));
            return ToolOutcome::ok(format!(
                "duplicate {} suppressed (already executed, key {key})",
                call.name
            ));
        }
        let outcome = self.dispatch(call);
        if call.is_side_effect() && !outcome.held && !outcome.denied {
            self.executed.insert(key);
        }
        self.events.push(format!(
            "{} -> {}",
            call.name,
            if outcome.held {
                "held for approval"
            } else if outcome.denied {
                "denied"
            } else {
                "ok"
            }
        ));
        outcome
    }

    fn err(e: SandboxError) -> ToolOutcome {
        ToolOutcome::denied(crate::redact(&e.to_string()))
    }

    fn dispatch(&mut self, call: &ToolCall) -> ToolOutcome {
        match call.name.as_str() {
            "read_file" => match call.arg("path") {
                Some(p) => match self.sandbox.read_file(&p) {
                    Ok(text) => ToolOutcome::ok(crate::redact(&text)),
                    Err(e) => Self::err(e),
                },
                None => ToolOutcome::denied("read_file needs path".into()),
            },
            "list_dir" => {
                let p = call.arg("path").unwrap_or_else(|| ".".into());
                match self.sandbox.list_dir(&p) {
                    Ok(items) => ToolOutcome::ok(items.join("\n")),
                    Err(e) => Self::err(e),
                }
            }
            "search_text" => match call.arg("query") {
                Some(q) => match self.sandbox.search_text(&q) {
                    Ok(hits) => ToolOutcome::ok(hits.join("\n")),
                    Err(e) => Self::err(e),
                },
                None => ToolOutcome::denied("search_text needs query".into()),
            },
            "web_search" => match call.arg("query") {
                Some(query) => match crate::research::search(&query, self.sandbox.is_trusted()) {
                    Ok(results) => ToolOutcome::ok(
                        results
                            .into_iter()
                            .map(|r| {
                                format!(
                                    "{}\n{}\n{}",
                                    crate::redact(&r.title),
                                    r.url,
                                    crate::redact(&r.snippet)
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n\n"),
                    ),
                    Err(err) => ToolOutcome::denied(err.to_string()),
                },
                None => ToolOutcome::denied("web_search needs query".into()),
            },
            "open_page" => match call.arg("url") {
                Some(url) => match crate::research::open_page(&url, self.sandbox.is_trusted()) {
                    Ok(page) => ToolOutcome::ok(format!(
                        "Title: {}\nSource: {}\n\n{}",
                        crate::redact(&page.title),
                        page.url,
                        crate::redact(&page.text)
                    )),
                    Err(err) => ToolOutcome::denied(err.to_string()),
                },
                None => ToolOutcome::denied("open_page needs url".into()),
            },
            "propose_write" => {
                let (Some(path), Some(content)) = (call.arg("path"), call.arg("content")) else {
                    return ToolOutcome::denied("propose_write needs path and content".into());
                };
                match self.sandbox.propose_write(&path, &content) {
                    Ok(staged) => {
                        let summary = staged.summary();
                        if (self.approver)(&format!("apply write: {summary}")) {
                            match self.sandbox.apply_write(&staged, true) {
                                Ok(()) => ToolOutcome::ok(format!("write applied: {summary}")),
                                Err(e) => Self::err(e),
                            }
                        } else {
                            ToolOutcome::held(format!(
                                "write staged, owner approval required: {summary}"
                            ))
                        }
                    }
                    Err(e) => Self::err(e),
                }
            }
            "run_command" => {
                let Some(program) = call.arg("program") else {
                    return ToolOutcome::denied("run_command needs program".into());
                };
                let args = string_array(&call.args_json, "args");
                let summary = format!("run {program} {}", args.join(" "));
                if !(self.approver)(&summary) {
                    return ToolOutcome::held(format!(
                        "command held, owner approval required: {summary}"
                    ));
                }
                let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                match self
                    .sandbox
                    .run(&program, &arg_refs, Duration::from_secs(60))
                {
                    Ok(out) => ToolOutcome::ok(format!(
                        "exit={:?}\n{}\n{}",
                        out.exit_code, out.stdout, out.stderr
                    )),
                    Err(e) => Self::err(e),
                }
            }
            other => ToolOutcome::denied(format!("unknown tool denied: {other}")),
        }
    }
}

/// Extract a JSON string array field, e.g. `"args":["a","b"]`.
fn string_array(json: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    let Some(at) = json.find(&needle) else {
        return Vec::new();
    };
    let rest = &json[at + needle.len()..];
    let (Some(open), Some(close)) = (rest.find('['), rest.find(']')) else {
        return Vec::new();
    };
    if close < open {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur = &rest[open + 1..close];
    while let Some(q) = cur.find('"') {
        let tail = &cur[q..];
        // Reuse the string parser via a synthetic object.
        let synthetic = format!("{{\"v\":{}}}", &tail[..tail.len().min(4096)]);
        match crate::json_string_field(&synthetic, "v") {
            Some(v) => {
                let consumed = v.len() + 2;
                out.push(v);
                if consumed >= tail.len() {
                    break;
                }
                cur = &tail[consumed..];
            }
            None => break,
        }
        if out.len() >= 32 {
            break;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelReply {
    pub text: String,
    pub calls: Vec<ToolCall>,
}

/// One model turn. Tests script it; production uses [`LiveTurn`].
pub trait TurnSource {
    fn turn(&mut self, messages: &[ChatMessage]) -> Result<ModelReply, TransportError>;
}

/// Live provider turn over the V11 transport. The secret is read from
/// the environment by the transport and handed to curl on stdin; it
/// never appears in argv, logs or this struct.
pub struct LiveTurn<T: Transport> {
    pub transport: T,
    pub cfg: ChatConfig,
}

impl<T: Transport> TurnSource for LiveTurn<T> {
    fn turn(&mut self, messages: &[ChatMessage]) -> Result<ModelReply, TransportError> {
        let mut req = build_chat_request(&self.cfg, messages);
        if req.body.ends_with('}') {
            let tools = match self.cfg.kind {
                ProviderKind::OpenAiCompatible | ProviderKind::OllamaLocal => {
                    Some((TOOL_DEFS_JSON, "\"tool_choice\":\"auto\""))
                }
                ProviderKind::Anthropic => Some((ANTHROPIC_WEB_TOOLS_JSON, "")),
                ProviderKind::Gemini => Some((GEMINI_WEB_TOOLS_JSON, "")),
            };
            if let Some((definitions, extra)) = tools {
                req.body = format!(
                    "{},\"tools\":{}{}{}",
                    req.body.trim_end_matches('}'),
                    definitions,
                    if extra.is_empty() { "" } else { "," },
                    extra
                );
                req.body.push('}');
            }
        }
        let resp = send_with_retry(
            &self.transport,
            &req,
            RetryPolicy::default(),
            &std::thread::sleep,
        )?;
        let text = crate::json_string_field(&resp.body, "content")
            .or_else(|| crate::json_string_field(&resp.body, "text"))
            .unwrap_or_default();
        Ok(ModelReply {
            text,
            calls: parse_tool_calls(&resp.body),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopState {
    Done,
    Held,
    BudgetExhausted,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone)]
pub struct LoopReport {
    pub state: LoopState,
    pub final_text: String,
    pub steps: usize,
    pub events: Vec<String>,
}

/// Bounded model<->tool loop. Stops honestly on hold, budget, cancel
/// or provider failure; never loops forever, never fakes execution.
pub fn run_loop<S: TurnSource>(
    source: &mut S,
    executor: &mut Executor,
    goal: &str,
    budget: usize,
    cancel: &AtomicBool,
) -> LoopReport {
    let mut messages = vec![
        ChatMessage::system(
            "You are the HostCode agent. Use tools to inspect the workspace. \
             Use web_search and open_page for public web research and cite their source URLs. \
             Writes and commands need owner approval and may be held.",
        ),
        ChatMessage::user(goal.to_string()),
    ];
    let mut events = Vec::new();
    for step in 1..=budget.max(1) {
        if cancel.load(Ordering::SeqCst) {
            return LoopReport {
                state: LoopState::Cancelled,
                final_text: String::new(),
                steps: step - 1,
                events,
            };
        }
        let reply = match source.turn(&messages) {
            Ok(r) => r,
            Err(e) => {
                events.push(format!("provider error: {}", crate::redact(&e.to_string())));
                return LoopReport {
                    state: LoopState::Failed,
                    final_text: String::new(),
                    steps: step,
                    events,
                };
            }
        };
        if reply.calls.is_empty() {
            events.push(format!("step {step}: final answer"));
            return LoopReport {
                state: LoopState::Done,
                final_text: reply.text,
                steps: step,
                events,
            };
        }
        if !reply.text.is_empty() {
            messages.push(ChatMessage {
                role: "assistant".into(),
                content: reply.text.clone(),
            });
        }
        for call in &reply.calls {
            let outcome = executor.execute(call);
            events.push(format!(
                "step {step}: {} {}",
                call.name,
                if outcome.held {
                    "held"
                } else if outcome.denied {
                    "denied"
                } else {
                    "ok"
                }
            ));
            if outcome.held {
                return LoopReport {
                    state: LoopState::Held,
                    final_text: outcome.content,
                    steps: step,
                    events,
                };
            }
            messages.push(ChatMessage::user(format!(
                "tool_result {}: {}",
                call.name,
                outcome.content.chars().take(8000).collect::<String>()
            )));
        }
    }
    LoopReport {
        state: LoopState::BudgetExhausted,
        final_text: String::new(),
        steps: budget.max(1),
        events,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::Capabilities;
    use crate::transport::HttpResponse;
    use std::cell::RefCell;
    use std::path::PathBuf;

    fn root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hostcode-tooloop-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.txt"), "namaste host\n").unwrap();
        dir
    }
    fn caps() -> Capabilities {
        Capabilities {
            read: true,
            write: true,
            run: true,
        }
    }
    struct Scripted(Vec<ModelReply>);
    impl TurnSource for Scripted {
        fn turn(&mut self, _m: &[ChatMessage]) -> Result<ModelReply, TransportError> {
            Ok(if self.0.is_empty() {
                ModelReply {
                    text: "done".into(),
                    calls: vec![],
                }
            } else {
                self.0.remove(0)
            })
        }
    }
    fn call(name: &str, args: &str) -> ToolCall {
        ToolCall {
            id: "c1".into(),
            name: name.into(),
            args_json: args.into(),
        }
    }

    #[test]
    fn read_then_final_answer() {
        let dir = root("read");
        let approve = |_: &str| false;
        let mut ex = Executor::new(Sandbox::new(&dir, true, caps()).unwrap(), &approve);
        let mut src = Scripted(vec![
            ModelReply {
                text: String::new(),
                calls: vec![call("read_file", "{\"path\":\"note.txt\"}")],
            },
            ModelReply {
                text: "file says namaste".into(),
                calls: vec![],
            },
        ]);
        let r = run_loop(&mut src, &mut ex, "read note", 5, &AtomicBool::new(false));
        assert_eq!(r.state, LoopState::Done);
        assert_eq!(r.final_text, "file says namaste");
    }

    #[test]
    fn write_held_without_approval_file_unchanged() {
        let dir = root("held");
        let approve = |_: &str| false;
        let mut ex = Executor::new(Sandbox::new(&dir, true, caps()).unwrap(), &approve);
        let mut src = Scripted(vec![ModelReply {
            text: String::new(),
            calls: vec![call(
                "propose_write",
                "{\"path\":\"note.txt\",\"content\":\"changed\\n\"}",
            )],
        }]);
        let r = run_loop(&mut src, &mut ex, "edit", 5, &AtomicBool::new(false));
        assert_eq!(r.state, LoopState::Held);
        assert_eq!(
            std::fs::read_to_string(dir.join("note.txt")).unwrap(),
            "namaste host\n"
        );
    }

    #[test]
    fn write_applied_with_approval_and_not_replayed() {
        let dir = root("apply");
        let approve = |_: &str| true;
        let mut ex = Executor::new(Sandbox::new(&dir, true, caps()).unwrap(), &approve);
        let c = call(
            "propose_write",
            "{\"path\":\"note.txt\",\"content\":\"new\\n\"}",
        );
        assert!(!ex.execute(&c).held);
        assert_eq!(
            std::fs::read_to_string(dir.join("note.txt")).unwrap(),
            "new\n"
        );
        // Same call again (resume replay): suppressed, not re-applied.
        let again = ex.execute(&c);
        assert!(again.content.contains("duplicate"));
        // Checkpoint/restore keeps the suppression across restarts.
        let cp = ex.checkpoint();
        let mut ex2 = Executor::new(Sandbox::new(&dir, true, caps()).unwrap(), &approve);
        ex2.restore(&cp);
        assert!(ex2.execute(&c).content.contains("duplicate"));
    }

    #[test]
    fn unknown_tool_and_secret_file_denied() {
        let dir = root("deny");
        std::fs::write(dir.join(".env"), "KEY=x\n").unwrap();
        let approve = |_: &str| true;
        let mut ex = Executor::new(Sandbox::new(&dir, true, caps()).unwrap(), &approve);
        assert!(ex.execute(&call("delete_everything", "{}")).denied);
        assert!(ex.execute(&call("read_file", "{\"path\":\".env\"}")).denied);
        assert!(
            ex.execute(&call("read_file", "{\"path\":\"../outside\"}"))
                .denied
        );
    }

    #[test]
    fn browser_tools_are_advertised_and_fail_closed_without_trust() {
        assert!(TOOL_DEFS_JSON.contains("\"name\":\"web_search\""));
        assert!(TOOL_DEFS_JSON.contains("\"name\":\"open_page\""));
        let dir = root("web-deny");
        let approve = |_: &str| true;
        let mut executor = Executor::new(Sandbox::new(&dir, false, caps()).unwrap(), &approve);
        let search = executor.execute(&call("web_search", "{\"query\":\"Rust\"}"));
        assert!(search.denied);
        assert!(search.content.contains("untrusted"));
        let open = executor.execute(&call("open_page", "{\"url\":\"https://example.com/\"}"));
        assert!(open.denied);
        assert!(open.content.contains("untrusted"));
    }

    #[test]
    fn browser_tool_schemas_are_sent_for_all_provider_kinds() {
        struct Capture(RefCell<String>);
        impl Transport for Capture {
            fn send(
                &self,
                req: &crate::transport::HttpRequest,
            ) -> Result<HttpResponse, TransportError> {
                *self.0.borrow_mut() = req.body.clone();
                Ok(HttpResponse {
                    status: 200,
                    body: r#"{"choices":[{"message":{"content":"ready"}}]}"#.into(),
                })
            }
        }

        for kind in [
            ProviderKind::OpenAiCompatible,
            ProviderKind::Anthropic,
            ProviderKind::Gemini,
            ProviderKind::OllamaLocal,
        ] {
            let capture = Capture(RefCell::new(String::new()));
            let config = ChatConfig {
                kind,
                base_url: "https://example.com/v1".into(),
                model: "test-model".into(),
                secret_env: None,
                max_tokens: 128,
                timeout: Duration::from_secs(5),
            };
            let mut turn = LiveTurn {
                transport: capture,
                cfg: config,
            };
            turn.turn(&[ChatMessage::user("search this")]).unwrap();
            let body = turn.transport.0.borrow();
            assert!(body.contains("\"name\":\"web_search\""), "{kind:?}: {body}");
            assert!(body.contains("\"name\":\"open_page\""), "{kind:?}: {body}");
        }
    }

    #[test]
    fn command_held_then_approved_runs() {
        let dir = root("cmd");
        let no = |_: &str| false;
        let mut ex = Executor::new(Sandbox::new(&dir, true, caps()).unwrap(), &no);
        let c = call("run_command", "{\"program\":\"pwd\",\"args\":[]}");
        assert!(ex.execute(&c).held);
        let yes = |_: &str| true;
        let mut ex2 = Executor::new(Sandbox::new(&dir, true, caps()).unwrap(), &yes);
        let out = ex2.execute(&c);
        assert!(!out.denied && out.content.contains("exit=Some(0)"));
        // Non-allowlisted program denied even with approval.
        let bad = call(
            "run_command",
            "{\"program\":\"rm\",\"args\":[\"-rf\",\".\"]}",
        );
        assert!(ex2.execute(&bad).denied);
    }

    #[test]
    fn budget_and_cancel_stop_loop() {
        let dir = root("budget");
        let approve = |_: &str| false;
        let mut ex = Executor::new(Sandbox::new(&dir, true, caps()).unwrap(), &approve);
        let mut src = Scripted(vec![
            ModelReply {
                text: String::new(),
                calls: vec![call("list_dir", "{}")],
            },
            ModelReply {
                text: String::new(),
                calls: vec![call("list_dir", "{}")],
            },
            ModelReply {
                text: String::new(),
                calls: vec![call("list_dir", "{}")],
            },
        ]);
        let r = run_loop(&mut src, &mut ex, "loop", 2, &AtomicBool::new(false));
        assert_eq!(r.state, LoopState::BudgetExhausted);
        let cancel = AtomicBool::new(true);
        let r2 = run_loop(&mut src, &mut ex, "loop", 5, &cancel);
        assert_eq!(r2.state, LoopState::Cancelled);
    }

    #[test]
    fn parse_provider_tool_call_shapes() {
        let openai = "{\"choices\":[{\"message\":{\"content\":null,\"tool_calls\":[{\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\\\"a.rs\\\"}\"}}]}}]}";
        let calls = parse_tool_calls(openai);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].arg("path").unwrap(), "a.rs");
        let anthropic = "{\"content\":[{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"search_text\",\"input\":{\"query\":\"fn main\"}}]}";
        let calls = parse_tool_calls(anthropic);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].arg("query").unwrap(), "fn main");
        let gemini = "{\"candidates\":[{\"content\":{\"parts\":[{\"functionCall\":{\"name\":\"list_dir\",\"args\":{\"path\":\"src\"}}}]}}]}";
        let calls = parse_tool_calls(gemini);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "list_dir");
        // Plain text reply: no calls invented.
        assert!(parse_tool_calls("{\"content\":\"hello name\"}").is_empty());
    }

    struct FakeTransport {
        bodies: RefCell<Vec<String>>,
        seen_tools: RefCell<bool>,
    }
    impl Transport for FakeTransport {
        fn send(
            &self,
            req: &crate::transport::HttpRequest,
        ) -> Result<HttpResponse, TransportError> {
            if req.body.contains("\"tools\"") {
                *self.seen_tools.borrow_mut() = true;
            }
            Ok(HttpResponse {
                status: 200,
                body: self.bodies.borrow_mut().remove(0),
            })
        }
    }

    #[test]
    fn live_turn_over_fake_transport_executes_tool() {
        let dir = root("live");
        let approve = |_: &str| false;
        let mut ex = Executor::new(Sandbox::new(&dir, true, caps()).unwrap(), &approve);
        let fake = FakeTransport {
            bodies: RefCell::new(vec![
                "{\"choices\":[{\"message\":{\"tool_calls\":[{\"id\":\"1\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\\\"note.txt\\\"}\"}}]}}]}".into(),
                "{\"choices\":[{\"message\":{\"content\":\"padh liya\"}}]}".into(),
            ]),
            seen_tools: RefCell::new(false),
        };
        let mut live = LiveTurn {
            transport: fake,
            cfg: ChatConfig::openai("gpt-test"),
        };
        let r = run_loop(&mut live, &mut ex, "note padho", 5, &AtomicBool::new(false));
        assert_eq!(r.state, LoopState::Done);
        assert_eq!(r.final_text, "padh liya");
        assert!(*live.transport.seen_tools.borrow());
    }
}
