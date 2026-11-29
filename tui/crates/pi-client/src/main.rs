//! `pi-client` — the ratatui client, driven by a `pi --mode rpc` host.
//!
//! This is the v2 binary: maki's carried widget layer renders, and every turn comes from a real host
//! process. What it does, in order, because the order is the contract:
//!
//! 1. **Connect before drawing.** `pi --mode rpc` is spawned, and `get_state` / `get_available_models` /
//!    `get_messages` / `get_commands` are answered before the first frame, so the model in the footer, the
//!    `/` palette and a seeded transcript are all something the host said.
//! 2. **One host, one tab.** The focused session owns the child; a recorded fixture stands in for it
//!    (`PI_TUI_REPLAY`), which is how the rendering path is proved without a provider.
//! 3. **Then hand over to the event loop**, which owns input, painting and the request channel.
//!
//! Flags: `--help`, `--version`, and a trailing prompt that is submitted on the first frame. Everything else
//! is environment: `PI_TUI_HOST` (the command line to run instead of `pi --mode rpc`) and `PI_TUI_REPLAY` (a
//! recorded JSONL file).
//!
//! A `/reload` reconnects: the event loop's shutdown closes the pump's command channel, which kills the
//! child's process group, so the next generation gets a fresh host. The tabs survive in memory, which is what
//! the reload is for.

use std::sync::Arc;

use arc_swap::ArcSwapOption;
use color_eyre::Result;
use color_eyre::eyre::eyre;
use pi_client::{
    EventLoopParams, OpenSession, RunOutcome, driver, driver::host::HostConfig, run,
};
use pi_config::UiConfig;
use pi_config::project::TrustState;
use pi_config::ProjectConfig;
use pi_providers::{Model, ModelList};
use pi_storage::StateDir;

/// How much of the client's own log to keep.
const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;
const INPUT_HISTORY_SIZE: usize = 500;

fn main() -> Result<()> {
    color_eyre::install()?;
    // A multi-threaded runtime: the host's pipes, the pump and the storage writer are tasks, and the event
    // loop `block_on`s on the main thread, so nothing they do can hold the painter.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async_main())
}

async fn async_main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut prompt_parts: Vec<String> = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "pi-client — the ratatui client for pi\n\n\
                     Usage: pi-client [PROMPT]\n\n\
                     Environment:\n  \
                     PI_TUI_HOST            command line to run instead of `pi --mode rpc`\n  \
                     PI_TUI_REPLAY          replay a recorded JSONL file instead of spawning a host\n  \
                     PI_TUI_REPLAY_PACE_MS  milliseconds between replayed lines (default 4)"
                );
                return Ok(());
            }
            "--version" | "-V" => {
                println!("pi-client {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            // Everything else is the prompt: the host's own flags belong in `PI_TUI_HOST`.
            other => prompt_parts.push(other.to_string()),
        }
    }
    let initial_prompt = (!prompt_parts.is_empty()).then(|| prompt_parts.join(" "));

    let storage = StateDir::resolve()?;
    let cwd = std::env::current_dir()?;
    // The first generation opens a fresh session. A reload reuses the tabs it handed back.
    let mut carried: Option<(Vec<OpenSession>, usize)> = None;
    let mut prompt = initial_prompt;

    loop {
        let available_models: Arc<ArcSwapOption<ModelList>> = Arc::new(ArcSwapOption::empty());
        let host_config = HostConfig::from_env();
        let host_kind = host_config
            .replay
            .as_ref()
            .map(|path| format!("replay {}", path.display()))
            .unwrap_or_else(|| host_config.argv.join(" "));
        // A recorded fixture only carries the answers it was recorded with, so a missing one must not cost
        // the twenty seconds a booting host is given.
        let timeout = if host_config.replay.is_some() {
            std::time::Duration::from_secs(1)
        } else {
            driver::HANDSHAKE_TIMEOUT
        };
        let (driver, info) =
            driver::Driver::connect_within(host_config, Arc::clone(&available_models), timeout)
                .await
                .map_err(|error| eyre!("{error}"))?;
        let connected = driver.into_connected();

        let model = pick_model(&info);
        let (sessions, focused) = match carried.take() {
            Some((tabs, focused)) => (tabs, focused),
            None => {
                let mut open =
                    OpenSession::fresh(&model.spec(), &cwd.to_string_lossy(), &storage);
                if let Some(name) = info.session.name.clone() {
                    open.session.set_title(name);
                }
                // A host session arrives already projected by `get_messages`; the client's own file is
                // written from what it renders, so the host's history seeds it.
                for message in &info.messages {
                    open.session.push_message(message.clone());
                }
                (vec![open], 0)
            }
        };

        let mut startup_warnings = info.warnings.clone();
        startup_warnings.push(format!("host: {host_kind}"));
        let params = EventLoopParams {
            model,
            commands: info.commands.clone(),
            sessions,
            focused,
            startup_warnings,
            startup_notice: info.session.label(),
            startup_alert: None,
            storage: storage.clone(),
            ui_config: UiConfig::default(),
            input_history_size: INPUT_HISTORY_SIZE,
            max_log_bytes: MAX_LOG_BYTES,
            exit_on_done: false,
            project_config: ProjectConfig::discover(&cwd),
            // Nothing in this client loads a project's gated files yet, so an answer could cover no file the
            // user was shown; `Inert` is what `App::new` assumes for the same reason.
            trust: TrustState::Inert,
            available_models,
            driver: Some(connected),
        };
        match run(params, prompt.take()).await? {
            RunOutcome::Exit { .. } => return Ok(()),
            RunOutcome::Reload { tabs, focused } => {
                carried = Some((tabs, focused));
            }
        }
    }
}

/// The model the tab opens on: the host's current one, else the first the catalogue lists, else a placeholder
/// that says so. `get_state.model` is absent when pi has no model selected, which is a state, not an error.
fn pick_model(info: &driver::ConnectInfo) -> Model {
    if let Some(model) = info.session.model.clone() {
        return model;
    }
    if let Some(model) = info.models.models.first() {
        return model.clone();
    }
    Model {
        provider: "none".to_string(),
        id: "no-model".to_string(),
        name: "no model".to_string(),
        api: None,
        context_window: 0,
        max_tokens: 0,
        pricing: pi_providers::ModelPricing::default(),
        input: Vec::new(),
        reasoning: false,
    }
}
