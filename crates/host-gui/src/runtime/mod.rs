use std::time::Duration;

use tokio::runtime::Handle;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tracing::debug;

use crate::state::{RuntimeEvent, UiCommand};

pub struct RuntimeBridge {
    cmd_tx: UnboundedSender<UiCommand>,
    event_rx: UnboundedReceiver<RuntimeEvent>,
}

impl RuntimeBridge {
    pub fn spawn(handle: Handle, ctx: egui::Context) -> Self {
        let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<UiCommand>();
        let (event_tx, event_rx) = mpsc::unbounded_channel::<RuntimeEvent>();

        handle.spawn(async move {
            while let Some(cmd) = cmd_rx.recv().await {
                match cmd {
                    UiCommand::SendAgentPrompt {
                        prompt,
                        active_file,
                    } => {
                        debug!("processing agent prompt on Tokio worker");
                        tokio::time::sleep(Duration::from_millis(320)).await;

                        let file_ctx = active_file.unwrap_or_else(|| "no active file".into());
                        let reply = format!(
                            "Simulated async reply (active context: {}):\nReceived \"{}\".\n\nWire your agent backend in crates/host-gui/src/runtime/mod.rs.",
                            file_ctx,
                            prompt.trim()
                        );

                        if event_tx.send(RuntimeEvent::AgentReply(reply)).is_err() {
                            break;
                        }
                        ctx.request_repaint();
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
