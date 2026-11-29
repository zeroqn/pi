//! The client half of the driver boundary.
//!
//! **This is the module the `pi --mode rpc` driver lands in.** What a ticket filling it writes here: the
//! host spawn (one child process per tab), its JSONL framing, the translation of the host's `AgentEvent`s
//! into the [`Envelope`]s `agent_rx` yields, and the command channel back out (`prompt`, `steer`,
//! `follow_up`, `abort`, `set_model`). The handles below are named for the agent because they carry the
//! agent's events; the module is named for the process behind them.
//!
//! A tab does not run an agent. pi's agent is a child process spoken to over `pi --mode rpc`, so what the
//! render side needs from it is one channel pair plus a task handle: envelopes arrive on `agent_rx`, the
//! driver writes on `agent_tx`, and [`join_all`] waits the tasks out at shutdown.
//!
//! **The task that writes into `agent_tx` does not exist yet.** It is the RPC driver — one host process per
//! tab, its JSONL framing, its translation into [`Envelope`] — and until it lands nothing writes there, so
//! a tab today shows its stored transcript and streams nothing. [`AgentHandles::detached`] is what stands a
//! tab up in that meantime; `agent_rx` is the channel the driver's events will arrive on, and `agent_tx` is
//! the sender it will be handed.
//!
//! What is deliberately absent, and must not be added back: maki's agent loop, its seed and params, the
//! shared queue the loop drained, the model slots it was respawned onto, its session mailbox and its run
//! cancels. All of them were the in-process agent, and pi answers every one of them either on the wire
//! (`prompt`/`steer`/`follow_up`, `abort`, `set_model`) or not at all.

use std::time::Duration;

use pi_agent::Envelope;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_util::task::AbortOnDropHandle;
use tracing::{info, warn};

/// One tab's event channel and the task behind it.
///
/// The output channel is per-tab and survives whatever serves it, so anyone still holding a sender can
/// always deliver; stale events are filtered by `run_id`, not by closing the channel.
pub(crate) struct AgentHandles {
    pub(crate) agent_rx: UnboundedReceiver<Envelope>,
    pub(crate) agent_tx: UnboundedSender<Envelope>,
    task: AbortOnDropHandle<()>,
}

impl AgentHandles {
    /// A tab with no driver behind it yet.
    ///
    /// The channels are real, so `agent_rx` can be polled and `agent_tx` handed to the driver when it
    /// exists; the task is already finished, so shutdown has nothing to wait for and nothing to kill.
    pub(crate) fn detached() -> Self {
        let (agent_tx, agent_rx) = unbounded_channel();
        Self {
            agent_rx,
            agent_tx,
            task: AbortOnDropHandle::new(tokio::spawn(async {})),
        }
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    /// Hand back the task, dropping every channel so the loop can wind down. The caller awaits all tabs at
    /// once via [`join_all`] instead of paying a serial timeout per tab.
    pub(crate) fn into_task(self) -> AbortOnDropHandle<()> {
        self.task
    }
}

/// Wait for every agent task under one shared timeout, not one per task. A task that panicked was logged
/// when it did, and the shutdown after this still has to run, so it only ends its own wait.
pub(crate) async fn join_all(tasks: Vec<AbortOnDropHandle<()>>, timeout: Duration) {
    info!(
        count = tasks.len(),
        "waiting for agents to finish (timeout {timeout:?})"
    );
    let joined = tokio::time::timeout(timeout, async {
        for task in tasks {
            if let Err(error) = task.await {
                warn!(%error, "agent task failed");
            }
        }
    })
    .await;
    if joined.is_err() {
        warn!("agents did not finish within {timeout:?}, forcing shutdown");
    }
}
