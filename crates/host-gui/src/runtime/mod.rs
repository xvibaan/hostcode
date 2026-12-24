//! Async Tokio runtime bridge connecting `host-gui` to HostCode's real backends:
//! - Agent execution (`host_agent::chat`, `host_agent::tooloop`, `host_ai_api::runtime`)
//! - Trust-gated terminal (`host_core::terminal::run_in_workspace`)
//! - Doctor diagnostics (`host_ai_api::doctor`, `host_ai_api::provider`, `host_core::picker`)
//! - End-to-end downloads (`crate::downloads`: Ollama pulls + direct HTTPS downloads)

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use host_agent::chat::{chat, ChatConfig, ChatMessage as AgentChatMessage};
use host_agent::research::{open_page, search, BrowserPage, ResearchResult};
use host_agent::sandbox::{Capabilities, Sandbox};
use host_agent::tooloop::{run_loop, Executor, LiveTurn};
use host_agent::transport::{custom_api_host, CurlTransport};
use host_ai_api::doctor::Health;
use host_ai_api::runtime::Runtime as MissionRuntime;
use host_ai_api::{provider, slot, CancelToken, TrustGate};
use host_core::terminal::run_in_workspace;
use host_core::Workspace;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tracing::debug;

use crate::downloads::{
    download_file_via_curl, list_ollama_models, pull_ollama_model, DownloadReceipt, DownloadSpec,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentRunMode {
    /// Live single-turn chat via configured cloud provider or local Ollama (`host_agent::chat`).
    Chat,
    /// Model-driven tool execution loop (`host_agent::tooloop::run_loop`) inside the sandbox.
    ToolLoop,
    /// Offline/local deterministic mission plan + bounded runtime (`host_ai_api::runtime::Runtime`).
    MissionPlan,
}

impl AgentRunMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Chat => "Chat",
            Self::ToolLoop => "Tool Loop",
            Self::MissionPlan => "Mission Plan (Offline)",
        }
    }
}

#[derive(Debug, Clone)]
pub enum UiCommand {
    SendAgentPrompt {
        session_id: usize,
        prompt: String,
        provider_id: String,
        model: String,
        custom_api: Option<crate::state::CustomApiProfile>,
        workspace_root: PathBuf,
        trusted: bool,
        allow_write: bool,
        allow_run: bool,
        approve_side_effects: bool,
        active_file_path: Option<String>,
        active_file_content: Option<String>,
        mode: AgentRunMode,
    },
    CancelAgent,
    RunTerminalCommand {
        workspace_root: PathBuf,
        trusted: bool,
        command_line: String,
    },
    RunDoctor {
        workspace_root: PathBuf,
        trusted: bool,
    },
    RefreshOllamaModels {
        endpoint: String,
    },
    StartDownload {
        task_id: usize,
        spec: DownloadSpec,
    },
    CancelDownload {
        task_id: usize,
    },
    SearchWeb {
        query: String,
        trusted: bool,
    },
    OpenWebPage {
        url: String,
        trusted: bool,
    },
}

#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    AgentReply {
        session_id: usize,
        content: String,
        events: Vec<String>,
        checkpoint: Option<String>,
    },
    AgentError {
        session_id: usize,
        error: String,
    },
    TerminalFinished {
        command_line: String,
        status: Option<i32>,
        stdout: String,
        stderr: String,
        truncated: bool,
        error: Option<String>,
    },
    DoctorFinished {
        checks: Vec<(String, Health, String)>,
    },
    OllamaModelsRefreshed {
        reachable: bool,
        models: Vec<String>,
        detail: String,
    },
    DownloadProgress {
        task_id: usize,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        status_text: String,
    },
    DownloadFinished {
        task_id: usize,
        result: Result<DownloadReceipt, String>,
    },
    WebSearchFinished {
        results: Result<Vec<ResearchResult>, String>,
    },
    WebPageFinished {
        page: Result<BrowserPage, String>,
    },
}

/// Tokenize a command line into `(program, args)` without invoking a shell.
/// Supports single quotes, double quotes, and backslash escapes.
pub fn parse_command_line(input: &str) -> Result<(String, Vec<String>), String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;

    for ch in input.chars() {
        if escape {
            current.push(ch);
            escape = false;
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                current.push(ch);
            }
            continue;
        }
        if in_double {
            match ch {
                '"' => in_double = false,
                '\\' => escape = true,
                c => current.push(c),
            }
            continue;
        }
        match ch {
            '\'' => in_single = true,
            '"' => in_double = true,
            '\\' => escape = true,
            c if c.is_whitespace() => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }

    if in_single || in_double {
        return Err("Unclosed quote in command".into());
    }
    if escape {
        current.push('\\');
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    if tokens.is_empty() {
        return Err("Empty command".into());
    }
    let program = tokens.remove(0);
    Ok((program, tokens))
}

fn build_chat_config(
    provider_id: &str,
    model: &str,
    custom_api: Option<&crate::state::CustomApiProfile>,
) -> Result<ChatConfig, String> {
    let m = model.trim();
    if let Some(profile) = custom_api.filter(|profile| profile.id == provider_id) {
        profile.validate()?;
        return Ok(ChatConfig {
            kind: host_agent::chat::ProviderKind::OpenAiCompatible,
            base_url: profile.base_url.trim_end_matches('/').to_string(),
            model: if m.is_empty() {
                profile.model.clone()
            } else {
                m.into()
            },
            secret_env: Some(profile.secret_env.clone()),
            max_tokens: 2048,
            timeout: std::time::Duration::from_secs(60),
        });
    }
    match provider_id {
        "openai" | "openai-api" => Ok(ChatConfig::openai(if m.is_empty() {
            "gpt-4o-mini"
        } else {
            m
        })),
        "gemini" | "gemini-api" => Ok(ChatConfig::gemini(if m.is_empty() {
            "gemini-2.0-flash"
        } else {
            m
        })),
        "anthropic" | "anthropic-api" => Ok(ChatConfig::anthropic(if m.is_empty() {
            "claude-sonnet-4-5"
        } else {
            m
        })),
        "groq" => Ok(ChatConfig {
            kind: host_agent::chat::ProviderKind::OpenAiCompatible,
            base_url: "https://api.groq.com/openai/v1".into(),
            model: if m.is_empty() {
                "llama-3.3-70b-versatile".into()
            } else {
                m.into()
            },
            secret_env: Some("GROQ_API_KEY".into()),
            max_tokens: 2048,
            timeout: std::time::Duration::from_secs(60),
        }),
        "openrouter" => Ok(ChatConfig {
            kind: host_agent::chat::ProviderKind::OpenAiCompatible,
            base_url: "https://openrouter.ai/api/v1".into(),
            model: if m.is_empty() {
                "openai/gpt-4o-mini".into()
            } else {
                m.into()
            },
            secret_env: Some("OPENROUTER_API_KEY".into()),
            max_tokens: 2048,
            timeout: std::time::Duration::from_secs(60),
        }),
        "ollama" | "ollama-local" => Ok(ChatConfig::ollama(if m.is_empty() {
            "qwen2.5-coder:3b"
        } else {
            m
        })),
        other => Err(format!("Unknown or unready provider '{}'", other)),
    }
}

fn execute_agent_prompt(
    prompt: &str,
    provider_id: &str,
    model: &str,
    custom_api: Option<&crate::state::CustomApiProfile>,
    workspace_root: &PathBuf,
    trusted: bool,
    allow_write: bool,
    allow_run: bool,
    approve_side_effects: bool,
    active_file_path: Option<&str>,
    active_file_content: Option<&str>,
    mode: AgentRunMode,
    cancel_flag: &Arc<AtomicBool>,
) -> Result<(String, Vec<String>, Option<String>), String> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err("Prompt cannot be empty".into());
    }

    match mode {
        AgentRunMode::MissionPlan => {
            let mut rt = MissionRuntime::new(trimmed, 10);
            let gate = TrustGate {
                read: true,
                write: trusted && allow_write,
                terminal: trusted && allow_run,
                network: false,
            };
            let token = CancelToken::new();
            if cancel_flag.load(Ordering::SeqCst) {
                token.cancel();
            }
            let final_state = rt.run(&gate, &token);
            let proof = rt.proof().render();
            let checkpoint = rt.checkpoint();
            let summary = format!(
                "Mission Runtime [{:?}]\nCheckpoint: {}\n\n{}",
                final_state, checkpoint, proof
            );
            Ok((summary, rt.events, Some(checkpoint)))
        }
        AgentRunMode::Chat => {
            let cfg = build_chat_config(provider_id, model, custom_api)?;
            let additional_allowed_hosts = custom_api
                .filter(|profile| profile.id == provider_id)
                .map(|profile| custom_api_host(&profile.base_url))
                .transpose()
                .map_err(|error| error.to_string())?
                .into_iter()
                .collect();
            let transport = CurlTransport {
                trusted,
                curl_program: "curl".into(),
                additional_allowed_hosts,
            };
            let mut messages = vec![AgentChatMessage::system(
                "You are HostCode Agent, a concise and accurate Rust/software engineering assistant.",
            )];

            let mut user_body = String::new();
            if let Some(path) = active_file_path {
                user_body.push_str(&format!("Active file: {}\n", path));
                if let Some(content) = active_file_content {
                    let snippet: String = host_agent::redact(content).chars().take(3000).collect();
                    if !snippet.trim().is_empty() {
                        user_body.push_str("```\n");
                        user_body.push_str(&snippet);
                        user_body.push_str("\n```\n\n");
                    }
                }
            }
            user_body.push_str(trimmed);
            messages.push(AgentChatMessage::user(user_body));

            let reply = chat(&transport, &cfg, &messages).map_err(|e| e.to_string())?;
            Ok((
                host_agent::redact(&reply),
                vec![format!("chat via {} ({})", provider_id, cfg.model)],
                None,
            ))
        }
        AgentRunMode::ToolLoop => {
            if !trusted {
                return Err(
                    "Workspace is not trusted; enable 'Trust Workspace' before running Tool Loop (fail-closed)."
                        .into(),
                );
            }
            let cfg = build_chat_config(provider_id, model, custom_api)?;
            let additional_allowed_hosts = custom_api
                .filter(|profile| profile.id == provider_id)
                .map(|profile| custom_api_host(&profile.base_url))
                .transpose()
                .map_err(|error| error.to_string())?
                .into_iter()
                .collect();
            let sandbox = Sandbox::new(
                workspace_root,
                trusted,
                Capabilities {
                    read: true,
                    write: allow_write,
                    run: allow_run,
                },
            )
            .map_err(|e| e.to_string())?;

            let approver = move |_summary: &str| approve_side_effects;
            let mut exec = Executor::new(sandbox, &approver);
            let mut turn = LiveTurn {
                transport: CurlTransport {
                    trusted,
                    curl_program: "curl".into(),
                    additional_allowed_hosts,
                },
                cfg: cfg.clone(),
            };
            let goal_with_ctx = if let Some(path) = active_file_path {
                format!("Active file: {}\n\n{}", path, trimmed)
            } else {
                trimmed.to_string()
            };
            let report = run_loop(&mut turn, &mut exec, &goal_with_ctx, 8, cancel_flag);
            let checkpoint = exec.checkpoint();
            let mut text = format!(
                "Tool Loop [{:?}] · {} step(s)\n",
                report.state, report.steps
            );
            if !report.final_text.trim().is_empty() {
                text.push('\n');
                text.push_str(&host_agent::redact(&report.final_text));
            }
            Ok((
                text,
                report.events,
                if checkpoint.is_empty() {
                    None
                } else {
                    Some(checkpoint)
                },
            ))
        }
    }
}

fn execute_terminal_command(
    workspace_root: &PathBuf,
    trusted: bool,
    command_line: &str,
) -> RuntimeEvent {
    let parsed = match parse_command_line(command_line) {
        Ok(p) => p,
        Err(err) => {
            return RuntimeEvent::TerminalFinished {
                command_line: command_line.to_string(),
                status: None,
                stdout: String::new(),
                stderr: String::new(),
                truncated: false,
                error: Some(err),
            };
        }
    };

    let mut ws = Workspace::new(workspace_root.clone());
    if trusted {
        ws.grant_trust();
    }
    let arg_refs: Vec<&str> = parsed.1.iter().map(String::as_str).collect();
    match run_in_workspace(&ws, &parsed.0, &arg_refs) {
        Ok(out) => RuntimeEvent::TerminalFinished {
            command_line: command_line.to_string(),
            status: out.status,
            stdout: out.stdout,
            stderr: out.stderr,
            truncated: out.truncated,
            error: None,
        },
        Err(err) => RuntimeEvent::TerminalFinished {
            command_line: command_line.to_string(),
            status: None,
            stdout: String::new(),
            stderr: String::new(),
            truncated: false,
            error: Some(err.to_string()),
        },
    }
}

fn execute_doctor(workspace_root: &PathBuf, trusted: bool) -> Vec<(String, Health, String)> {
    let mut checks = Vec::new();

    match std::process::Command::new("curl").arg("--version").output() {
        Ok(o) if o.status.success() => {
            let v = String::from_utf8_lossy(&o.stdout);
            checks.push((
                "curl".into(),
                Health::Pass,
                v.lines().next().unwrap_or("curl present").to_string(),
            ));
        }
        _ => checks.push((
            "curl".into(),
            Health::Fail,
            "system curl not found; HTTPS provider calls and downloads unavailable".into(),
        )),
    }

    checks.push((
        "workspace-trust".into(),
        if trusted { Health::Pass } else { Health::Warn },
        if trusted {
            format!("trusted ({})", workspace_root.display())
        } else {
            format!(
                "untrusted (fail-closed): terminal & live agent calls blocked ({})",
                workspace_root.display()
            )
        },
    ));

    let configured: Vec<&str> = provider::CATALOG
        .iter()
        .filter(|p| !p.local && provider::is_configured(p))
        .map(|p| p.id)
        .collect();
    if configured.is_empty() {
        checks.push((
            "provider-keys".into(),
            Health::Warn,
            "no cloud API key in env (OPENAI_API_KEY / GEMINI_API_KEY / ANTHROPIC_API_KEY / GROQ_API_KEY / OPENROUTER_API_KEY)".into(),
        ));
    } else {
        checks.push((
            "provider-keys".into(),
            Health::Pass,
            format!(
                "env keys configured: {} (values never shown)",
                configured.join(", ")
            ),
        ));
    }

    let ollama_check = list_ollama_models("http://127.0.0.1:11434");
    match ollama_check {
        Ok(models) if !models.is_empty() => checks.push((
            "ollama-local".into(),
            Health::Pass,
            format!(
                "reachable with {} model(s): {}",
                models.len(),
                models.join(", ")
            ),
        )),
        Ok(_) => checks.push((
            "ollama-local".into(),
            Health::Warn,
            "reachable on 127.0.0.1:11434, but 0 models pulled (use Downloads panel)".into(),
        )),
        Err(e) => checks.push(("ollama-local".into(), Health::Warn, e)),
    }

    let inbuilt = slot::default_slots()
        .into_iter()
        .find(|s| s.id == "host-inbuilt");
    if let Some(s) = inbuilt {
        checks.push((
            "host-inbuilt".into(),
            if s.ready { Health::Pass } else { Health::Warn },
            if s.ready {
                "ready".into()
            } else {
                "reserved slot not ready (requires 180/180 benchmark + owner approval)".into()
            },
        ));
    }

    checks.push((
        "desktop-control".into(),
        Health::Pass,
        "OFF / disabled by default (no OS automation active)".into(),
    ));

    checks
}

pub struct RuntimeBridge {
    cmd_tx: UnboundedSender<UiCommand>,
    event_rx: UnboundedReceiver<RuntimeEvent>,
}

impl RuntimeBridge {
    pub fn spawn(handle: Handle, ctx: egui::Context) -> Self {
        let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<UiCommand>();
        let (event_tx, event_rx) = mpsc::unbounded_channel::<RuntimeEvent>();

        let agent_cancel = Arc::new(AtomicBool::new(false));
        let download_cancels: Arc<Mutex<HashMap<usize, Arc<AtomicBool>>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let worker_handle = handle.clone();
        handle.spawn(async move {
            while let Some(cmd) = cmd_rx.recv().await {
                match cmd {
                    UiCommand::CancelAgent => {
                        agent_cancel.store(true, Ordering::SeqCst);
                    }
                    UiCommand::SendAgentPrompt {
                        session_id,
                        prompt,
                        provider_id,
                        model,
                        custom_api,
                        workspace_root,
                        trusted,
                        allow_write,
                        allow_run,
                        approve_side_effects,
                        active_file_path,
                        active_file_content,
                        mode,
                    } => {
                        debug!("executing agent prompt ({:?}) on Tokio worker", mode);
                        agent_cancel.store(false, Ordering::SeqCst);
                        let cancel = Arc::clone(&agent_cancel);
                        let tx = event_tx.clone();
                        let ctx_clone = ctx.clone();

                        worker_handle.spawn_blocking(move || {
                            let res = execute_agent_prompt(
                                &prompt,
                                &provider_id,
                                &model,
                                custom_api.as_ref(),
                                &workspace_root,
                                trusted,
                                allow_write,
                                allow_run,
                                approve_side_effects,
                                active_file_path.as_deref(),
                                active_file_content.as_deref(),
                                mode,
                                &cancel,
                            );
                            let ev = match res {
                                Ok((content, events, checkpoint)) => RuntimeEvent::AgentReply {
                                    session_id,
                                    content,
                                    events,
                                    checkpoint,
                                },
                                Err(error) => RuntimeEvent::AgentError { session_id, error },
                            };
                            let _ = tx.send(ev);
                            ctx_clone.request_repaint();
                        });
                    }
                    UiCommand::RunTerminalCommand {
                        workspace_root,
                        trusted,
                        command_line,
                    } => {
                        let tx = event_tx.clone();
                        let ctx_clone = ctx.clone();
                        worker_handle.spawn_blocking(move || {
                            let ev =
                                execute_terminal_command(&workspace_root, trusted, &command_line);
                            let _ = tx.send(ev);
                            ctx_clone.request_repaint();
                        });
                    }
                    UiCommand::RunDoctor {
                        workspace_root,
                        trusted,
                    } => {
                        let tx = event_tx.clone();
                        let ctx_clone = ctx.clone();
                        worker_handle.spawn_blocking(move || {
                            let checks = execute_doctor(&workspace_root, trusted);
                            let _ = tx.send(RuntimeEvent::DoctorFinished { checks });
                            ctx_clone.request_repaint();
                        });
                    }
                    UiCommand::RefreshOllamaModels { endpoint } => {
                        let tx = event_tx.clone();
                        let ctx_clone = ctx.clone();
                        worker_handle.spawn_blocking(move || {
                            let ev = match list_ollama_models(&endpoint) {
                                Ok(models) => RuntimeEvent::OllamaModelsRefreshed {
                                    reachable: true,
                                    detail: format!("{} model(s) installed", models.len()),
                                    models,
                                },
                                Err(detail) => RuntimeEvent::OllamaModelsRefreshed {
                                    reachable: false,
                                    models: Vec::new(),
                                    detail,
                                },
                            };
                            let _ = tx.send(ev);
                            ctx_clone.request_repaint();
                        });
                    }
                    UiCommand::StartDownload { task_id, spec } => {
                        let cancel = Arc::new(AtomicBool::new(false));
                        if let Ok(mut map) = download_cancels.lock() {
                            map.insert(task_id, Arc::clone(&cancel));
                        }
                        let cancels_ref = Arc::clone(&download_cancels);
                        let tx = event_tx.clone();
                        let ctx_clone = ctx.clone();

                        worker_handle.spawn_blocking(move || {
                            let progress_tx = tx.clone();
                            let progress_ctx = ctx_clone.clone();
                            let mut emit_progress =
                                move |downloaded_bytes: u64,
                                      total_bytes: Option<u64>,
                                      status_text: String| {
                                    let _ = progress_tx.send(RuntimeEvent::DownloadProgress {
                                        task_id,
                                        downloaded_bytes,
                                        total_bytes,
                                        status_text,
                                    });
                                    progress_ctx.request_repaint();
                                };

                            let result = match spec {
                                DownloadSpec::DirectFile {
                                    url,
                                    filename,
                                    dest_dir,
                                    expected_sha256,
                                } => download_file_via_curl(
                                    &url,
                                    &filename,
                                    &dest_dir,
                                    expected_sha256.as_deref(),
                                    &cancel,
                                    &mut emit_progress,
                                ),
                                DownloadSpec::OllamaPull {
                                    model_tag,
                                    endpoint,
                                } => pull_ollama_model(
                                    &endpoint,
                                    &model_tag,
                                    &cancel,
                                    &mut emit_progress,
                                ),
                            };

                            if let Ok(mut map) = cancels_ref.lock() {
                                map.remove(&task_id);
                            }
                            let _ = tx.send(RuntimeEvent::DownloadFinished { task_id, result });
                            ctx_clone.request_repaint();
                        });
                    }
                    UiCommand::CancelDownload { task_id } => {
                        if let Ok(map) = download_cancels.lock() {
                            if let Some(flag) = map.get(&task_id) {
                                flag.store(true, Ordering::SeqCst);
                            }
                        }
                    }
                    UiCommand::SearchWeb { query, trusted } => {
                        let tx = event_tx.clone();
                        let ctx_clone = ctx.clone();
                        worker_handle.spawn_blocking(move || {
                            let results = search(&query, trusted).map_err(|e| e.to_string());
                            let _ = tx.send(RuntimeEvent::WebSearchFinished { results });
                            ctx_clone.request_repaint();
                        });
                    }
                    UiCommand::OpenWebPage { url, trusted } => {
                        let tx = event_tx.clone();
                        let ctx_clone = ctx.clone();
                        worker_handle.spawn_blocking(move || {
                            let page = open_page(&url, trusted).map_err(|e| e.to_string());
                            let _ = tx.send(RuntimeEvent::WebPageFinished { page });
                            ctx_clone.request_repaint();
                        });
                    }
                }
            }
        });

        Self { cmd_tx, event_rx }
    }

    pub fn send(&self, cmd: UiCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn drain_events(&mut self) -> Vec<RuntimeEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            events.push(ev);
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_api_profile_builds_openai_compatible_chat_config() {
        let profile = crate::state::CustomApiProfile {
            id: "custom-1".into(),
            name: "Example".into(),
            base_url: "https://api.example.com/v1".into(),
            model: "custom-coder".into(),
            secret_env: "EXAMPLE_API_KEY".into(),
        };
        let cfg = build_chat_config("custom-1", "", Some(&profile)).unwrap();
        assert_eq!(
            cfg.kind,
            host_agent::chat::ProviderKind::OpenAiCompatible
        );
        assert_eq!(cfg.base_url, "https://api.example.com/v1");
        assert_eq!(cfg.model, "custom-coder");
        assert_eq!(cfg.secret_env.as_deref(), Some("EXAMPLE_API_KEY"));
        assert!(build_chat_config("custom-1", "", None).is_err());
    }

    #[test]
    fn command_line_tokenizer_handles_quotes_and_errors() {
        let (prog, args) = parse_command_line("git commit -m \"hello world\" 'v1'").unwrap();
        assert_eq!(prog, "git");
        assert_eq!(args, vec!["commit", "-m", "hello world", "v1"]);
        assert!(parse_command_line("   ").is_err());
        assert!(parse_command_line("echo \"unclosed").is_err());
    }

    #[test]
    fn terminal_backend_respects_workspace_trust() {
        let cwd = std::env::current_dir().unwrap();
        let blocked = execute_terminal_command(&cwd, false, "echo hi");
        match blocked {
            RuntimeEvent::TerminalFinished { error, .. } => {
                assert!(error.unwrap_or_default().contains("not trusted"));
            }
            _ => panic!("expected TerminalFinished"),
        }

        let ok = execute_terminal_command(&cwd, true, "echo hostcode-gui-term-ok");
        match ok {
            RuntimeEvent::TerminalFinished {
                status,
                stdout,
                error,
                ..
            } => {
                assert!(error.is_none());
                assert_eq!(status, Some(0));
                assert!(stdout.contains("hostcode-gui-term-ok"));
            }
            _ => panic!("expected TerminalFinished"),
        }
    }

    #[test]
    fn mission_plan_mode_runs_real_runtime_and_redacts() {
        let cwd = std::env::current_dir().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let (summary, events, checkpoint) = execute_agent_prompt(
            "audit Cargo.toml",
            "ollama-local",
            "qwen2.5-coder:3b",
            None,
            &cwd,
            false,
            false,
            false,
            false,
            None,
            None,
            AgentRunMode::MissionPlan,
            &cancel,
        )
        .unwrap();
        assert!(summary.contains("PROOF CARD"));
        assert!(summary.contains("Blocked"));
        assert!(!events.is_empty());
        assert!(checkpoint.is_some());
    }

    #[test]
    fn doctor_reports_desktop_control_off() {
        let cwd = std::env::current_dir().unwrap();
        let checks = execute_doctor(&cwd, false);
        assert!(checks
            .iter()
            .any(|(name, health, detail)| name == "desktop-control"
                && *health == Health::Pass
                && detail.contains("OFF")));
    }
}
