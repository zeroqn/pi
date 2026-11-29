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
//! Flags: `--help`, `--version`, a trailing prompt that is submitted on the first frame, and the session
//! flags — `--continue` (`-c`, or `PI_TUI_CONTINUE=1`) for the newest session of this directory, `--resume
//! [path]` for a named one and `--resume` alone for the picker. Everything else is environment:
//! `PI_TUI_HOST` (the command line to run instead of `pi --mode rpc`) and `PI_TUI_REPLAY` (a recorded JSONL
//! file).
//!
//! ## The two stores, and which one is which
//!
//! A session is **two files**: this client's own log (`pi_storage`, the transcript it rendered, under
//! `$XDG_STATE_HOME/pi/sessions`) and pi's session file, which holds the conversation the model continues
//! from. `switch_session` is how the host moves to the second, and the client session's meta record keeps
//! its path in `host_session`. Resuming therefore has two shapes:
//!
//! - the file is one this client wrote → its transcript is the tab's, and the host is switched to the pi
//!   file the record names (or told to start fresh when it names none);
//! - the file is pi's own (`--resume ~/.pi/agent/sessions/...`) → the host is the only witness, so the tab
//!   is built from `get_state` + `get_messages` after the switch, in the same `OpenSession` shape a fresh
//!   session takes.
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
use pi_storage::id::MakiId;
use pi_storage::sessions::{SESSIONS_DIR, jsonl_path, scan_sessions};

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

/// What the command line asked the client to open.
enum Startup {
    /// Nothing named: a fresh session, which is what this client has always done.
    Fresh,
    /// A session this client wrote. Its own file is the transcript, and its meta record names the pi
    /// session the host has to be switched to.
    Session(OpenSession),
    /// A session file pi wrote, which this client never saw: the host is the only witness, so the tab
    /// adopts what `get_state` + `get_messages` answer once the switch lands.
    Host(std::path::PathBuf),
    /// `--resume` with no path: the picker opens over the list instead of a guessed session.
    Pick,
}

async fn async_main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut prompt_parts: Vec<String> = Vec::new();
    let mut resume: Option<Option<String>> = None;
    let mut cont = std::env::var_os("PI_TUI_CONTINUE").is_some_and(|value| value != "0");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "pi-client — the ratatui client for pi\n\n\
                     Usage: pi-client [SESSION FLAGS] [PROMPT]\n\n\
                     Sessions:\n  \
                     -c, --continue         open the newest session of this directory\n      \
                     --resume [PATH]    open a named session file (a client session, or one of pi's), or\n                         \
                     the picker when no path is given\n\n\
                     Environment:\n  \
                     PI_TUI_HOST            command line to run instead of `pi --mode rpc`\n  \
                     PI_TUI_REPLAY          replay a recorded JSONL file instead of spawning a host\n  \
                     PI_TUI_REPLAY_PACE_MS  milliseconds between replayed lines (default 4)\n  \
                     PI_TUI_CONTINUE        set to 1 for --continue"
                );
                return Ok(());
            }
            "--version" | "-V" => {
                println!("pi-client {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--continue" | "-c" => cont = true,
            "--resume" | "-r" => {
                // A following word that is not a flag is the path; anything else leaves the picker.
                let path = args
                    .next()
                    .filter(|next| !next.starts_with('-') && !next.is_empty());
                resume = Some(path);
            }
            // Everything else is the prompt: the host's own flags belong in `PI_TUI_HOST`.
            other => prompt_parts.push(other.to_string()),
        }
    }
    let initial_prompt = (!prompt_parts.is_empty()).then(|| prompt_parts.join(" "));

    let storage = StateDir::resolve()?;
    let cwd = std::env::current_dir()?;
    let startup = match resume {
        Some(Some(path)) => resolve_session(std::path::Path::new(&path), &storage)?,
        Some(None) => Startup::Pick,
        None if cont => continue_session(&storage, &cwd)?,
        None => Startup::Fresh,
    };
    // The flags name a session once: a reload carries the tabs it handed back instead.
    let mut first = Some(startup);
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
        // What the tab opens is decided before the host is asked anything, because one command —
        // `switch_session` — has to go out *before* the handshake: it replaces the host's whole session
        // object, so every other answer would describe the session it replaced.
        let startup = first.take();
        // `--resume` with no path: the list opens over the first frame, not a guessed session.
        let open_picker = matches!(startup, Some(Startup::Pick));
        let resume_host = match &startup {
            // A session this client wrote: the pi file its record names, when that file is still there.
            Some(Startup::Session(open)) => open
                .session
                .meta
                .host_session
                .as_ref()
                .map(std::path::PathBuf::from)
                .filter(|path| path.exists()),
            // pi's own session: the host opens it, and the tab is built from what it then reports.
            Some(Startup::Host(path)) => Some(path.clone()),
            _ => None,
        };
        let (driver, info) = driver::Driver::connect_within(
            host_config,
            Arc::clone(&available_models),
            timeout,
            resume_host,
        )
        .await
        .map_err(|error| eyre!("{error}"))?;
        let connected = driver.into_connected();

        let model = pick_model(&info);
        let (sessions, focused) = match carried.take() {
            Some((tabs, focused)) => (tabs, focused),
            None => {
                let mut open = match startup {
                    // Its own transcript, rendered before: the host was switched to the same
                    // conversation, so nothing is seeded from `get_messages`.
                    Some(Startup::Session(open)) => open,
                    _ => {
                        let mut open =
                            OpenSession::fresh(&model.spec(), &cwd.to_string_lossy(), &storage);
                        if let Some(name) = info.session.name.clone() {
                            open.session.set_title(name);
                        }
                        // A host session arrives already projected by `get_messages`; the client's own
                        // file is written from what it renders, so the host's history seeds it.
                        for message in &info.messages {
                            open.session.push_message(message.clone());
                        }
                        open
                    }
                };
                // The pointer a later `--continue` needs. pi assigns the file at `new_session` and only
                // creates it once the session holds a message, so an empty session names a path that is
                // not on disk yet — which is why a resume checks for the file first.
                if let Some(file) = info.session.session_file.clone() {
                    open.session.meta.host_session = Some(file.to_string_lossy().into_owned());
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
            open_picker,
        };
        match run(params, prompt.take()).await? {
            RunOutcome::Exit { .. } => return Ok(()),
            RunOutcome::Reload { tabs, focused } => {
                carried = Some((tabs, focused));
            }
        }
    }
}

/// The session `--resume <path>` names.
///
/// A file this client wrote is named by its id alone — [`jsonl_path`] derives the name from the id, so
/// "the path is this id's file in this directory" is the whole test. Anything else that exists is handed
/// to the host: pi's own session format is pi's to read, and `switch_session` is how it gets asked.
fn resolve_session(
    path: &std::path::Path,
    storage: &StateDir,
) -> Result<Startup> {
    let path = std::path::absolute(path)?;
    let dir = storage.path().join(SESSIONS_DIR);
    let id = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(|stem| stem.parse::<MakiId>().ok());
    if let Some(id) = id
        && jsonl_path(&dir, id) == path
    {
        let open = OpenSession::load(id, storage)
            .map_err(|error| eyre!("cannot open {}: {error}", path.display()))?;
        return Ok(Startup::Session(open));
    }
    if path.is_file() {
        // pi's own session file: the host reads it, and the tab is built from what it answers.
        return Ok(Startup::Host(path));
    }
    Err(eyre!("no session file at {}", path.display()))
}

/// `--continue`: the newest session this client saved for {cwd}, which is what the flag means — a
/// session belongs to the directory it was started in, and `pi` scopes its own files the same way.
fn continue_session(storage: &StateDir, cwd: &std::path::Path) -> Result<Startup> {
    let dir = storage.ensure_subdir(SESSIONS_DIR)?;
    let newest = scan_sessions(&dir)?
        .into_iter()
        .find(|summary| std::path::Path::new(&summary.cwd) == cwd);
    let Some(summary) = newest else {
        eprintln!(
            "pi-client: no saved session for {}, starting a fresh one",
            cwd.display()
        );
        return Ok(Startup::Fresh);
    };
    let open = OpenSession::load(summary.id, storage)
        .map_err(|error| eyre!("cannot open {}: {error}", summary.id))?;
    Ok(Startup::Session(open))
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
