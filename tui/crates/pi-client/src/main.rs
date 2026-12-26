//! `rpi` — the ratatui client, driven by a `pi --mode rpc` host.
//!
//! This is the v2 binary: maki's carried widget layer renders, and every turn comes from a real host
//! process. What it does, in order, because the order is the contract:
//!
//! 1. **Draw first, connect in the background.** A live `pi --mode rpc` answers `get_state` thirteen
//!    seconds after it is spawned — every extension loads before it says anything — so the client paints the
//!    chrome it already knows (splash, composer, footer) and spawns the driver as a task. `get_state` /
//!    `get_available_models` / `get_messages` / `get_commands` are adopted onto the focused tab when they
//!    arrive: the footer's model, the `/` palette and a seeded transcript are still only ever what the host
//!    said, but the screen shows nothing but the truth *while* it waits: a `connecting to pi… 3.4 s` row,
//!    the composer taking keys, and Ctrl-C working.
//! 2. **One host, one tab.** The focused session owns the child; a recorded fixture stands in for it
//!    (`PI_TUI_REPLAY`), which is how the rendering path is proved without a provider.
//! 3. **Then hand over to the event loop**, which owns input, painting, the request channel and the
//!    connection still in flight.
//!
//! Flags: `--help`, `--version` (the version, then the commit it was built from), a trailing prompt that is
//! submitted on the first frame, and the session
//! flags — `--continue` (`-c`, or `PI_TUI_CONTINUE=1`) for the newest session of this directory, `--resume
//! [path]` for a named one and `--resume` alone for the picker. Everything else is environment:
//! `PI_TUI_HOST` (the command line to run instead of `pi --mode rpc`) and `PI_TUI_REPLAY` (a recorded JSONL
//! file).
//!
//! ## The two stores, and which one is which
//!
//! A session is **two files**: this client's own log (`pi_storage`, under `$XDG_STATE_HOME/pi/sessions`)
//! and pi's session file, which holds the conversation. The second is the authority and the first is its
//! mirror: on every frame, whatever the host holds (`get_messages` at connect, then one row per
//! `message_end`) is written into the tab's session, so the log is the transcript the client rendered and a
//! resume paints it in milliseconds. `switch_session` is how the host moves to the second, and the client
//! session's meta record keeps its path in `host_session`. Resuming therefore has two shapes:
//!
//! - the file is one this client wrote → its mirror paints at once, the host is switched to the pi file the
//!   record names (or told to start fresh when it names none), and the answer replaces any row the mirror
//!   was missing;
//! - the file is pi's own (`--resume ~/.pi/agent/sessions/...`) → the host is the only witness, so the tab
//!   starts empty and the same mirror fills it, in the same `OpenSession` shape a fresh session takes.
//!
//! A `/reload` reconnects: the event loop's shutdown closes the pump's command channel, which kills the
//! child's process group, so the next generation gets a fresh host. The tabs survive in memory, which is what
//! the reload is for, and the focused one's pi file is switched in before the handshake, so the conversation
//! continues in the file it was already in.

use std::io::IsTerminal;
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use color_eyre::Result;
use color_eyre::eyre::eyre;
use pi_client::{
    EventLoopParams, OpenSession, PendingConnection, RunOutcome, driver, driver::host::HostConfig, run,
};
use pi_config::UiConfig;
use pi_config::project::TrustState;
use pi_config::ProjectConfig;
use pi_providers::ModelList;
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
                    "rpi — the ratatui client for pi\n\n\
                     Usage: rpi [SESSION FLAGS] [PROMPT]\n\n\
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
                // The commit is stamped at build time (`build.rs`), so a shipped binary can say what it was
                // built from. A build that could not learn it prints the version alone.
                match option_env!("RPI_COMMIT") {
                    Some(commit) => println!("rpi {} ({commit})", env!("CARGO_PKG_VERSION")),
                    None => println!("rpi {}", env!("CARGO_PKG_VERSION")),
                }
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
        let host_name = host_name(&host_config);
        // Only a `PI_TUI_HOST` line can be "not executable"; a replay or `pi` on PATH has no variable to
        // unset, so the failure's hint is offered only when that is what is being driven.
        let host_env = match host_config.replay {
            Some(_) => None,
            None => std::env::var("PI_TUI_HOST").ok(),
        };
        // A recorded fixture only carries the answers it was recorded with, so a missing one must not cost
        // the minute a booting host is given.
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
        // The tabs the UI opens with are the client's own knowledge: a reload carries them, a resumed
        // session brings its file, and a fresh one starts empty. The host's conversation lands on the tab
        // later, when it answers, which is what lets the first frame paint now: the event loop mirrors
        // whatever transcript the host holds into the tab, every frame it changes.
        let carried_tabs = carried.take();
        let resume_host = resume_host(startup.as_ref(), carried_tabs.as_ref());
        let (sessions, focused) = match carried_tabs {
            Some((tabs, focused)) => (tabs, focused),
            None => {
                let open = match startup {
                    Some(Startup::Session(open)) => open,
                    _ => OpenSession::fresh(&no_model_spec(), &cwd.to_string_lossy(), &storage),
                };
                (vec![open], 0)
            }
        };
        // The model the footer draws before the host names one: the focused tab's own spec, so a resumed
        // session keeps what its file says while the host boots.
        let model = sessions
            .get(focused)
            .map(|open| driver::model_before_connect(&open.session.model))
            .unwrap_or_else(driver::placeholder_model);

        // Spawned, not awaited: the UI below prints its first frame in milliseconds and adopts the answer
        // when the host has booted its extensions (13 s for a live pi on this box, 15 s for the AOT host).
        let connecting = PendingConnection::new(
            host_name,
            host_env,
            driver::connect_in_background(
                host_config,
                Arc::clone(&available_models),
                timeout,
                resume_host,
            ),
        );

        let params = EventLoopParams {
            model,
            commands: Vec::new(),
            sessions,
            focused,
            startup_warnings: Vec::new(),
            // Both arrive with the connection: the host's own line (`host: rpc`) and the session it opened.
            startup_notice: None,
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
            driver: None,
            connecting: Some(connecting),
            open_picker,
        };
        match run(params, prompt.take()).await? {
            RunOutcome::Exit { session_id, .. } => {
                if let Some(id) = session_id {
                    let file = jsonl_path(&storage.path().join(SESSIONS_DIR), id);
                    if let Some(hint) = resume_hint(&file, std::io::stdout().is_terminal()) {
                        println!("{hint}");
                    }
                }
                return Ok(());
            }
            RunOutcome::Reload { tabs, focused } => {
                carried = Some((tabs, focused));
            }
        }
    }
}

/// The hint `rpi` prints after leaving the alternate screen, shaped like pi's own exit hint: the
/// command that resumes this session, on its own line so it can be selected. Nothing is printed when
/// stdout is not a terminal or the session file is not on disk, as pi does.
fn resume_hint(session_file: &std::path::Path, stdout_is_tty: bool) -> Option<String> {
    if !stdout_is_tty || !session_file.is_file() {
        return None;
    }
    let path = session_file.to_string_lossy();
    Some(format!(
        "To resume this session:\nrpi --resume {}",
        shell_words::quote(&path)
    ))
}

/// The pi session file this generation's host is switched to before the handshake.
///
/// A resumed start names it: the pi file the tab's record keeps, or the one `--resume` named. A reload names
/// it too, from the tab it hands back — only the focused tab gets a host, so its file is the one to reopen.
/// Without that, the fresh host opens a session of its own and the tab goes on showing a conversation its
/// host cannot continue: pi answers with an empty projection, and the first turn after the reload replaces
/// the tab's transcript with it.
fn resume_host(
    startup: Option<&Startup>,
    carried: Option<&(Vec<OpenSession>, usize)>,
) -> Option<std::path::PathBuf> {
    // The pointer is a path as the tab recorded it, and a file that is gone is no session to resume.
    let recorded = |open: &OpenSession| {
        open.session
            .meta
            .host_session
            .as_ref()
            .map(std::path::PathBuf::from)
            .filter(|path| path.exists())
    };
    match startup {
        // A session this client wrote: the pi file its record names, when that file is still there.
        Some(Startup::Session(open)) => recorded(open),
        // pi's own session: the host opens it, and the tab is built from what it then reports.
        Some(Startup::Host(path)) => Some(path.clone()),
        _ => carried
            .and_then(|(tabs, focused)| tabs.get(*focused))
            .and_then(recorded),
    }
}

/// What to call the host in the status row, and in `host: …` once it is up: `pi` for the default command
/// line, the program's own name for a `PI_TUI_HOST` one, the recording's for a replay.
fn host_name(config: &HostConfig) -> String {
    match &config.replay {
        Some(path) => path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "replay".to_string()),
        None => config
            .argv
            .first()
            .map(|program| {
                std::path::Path::new(program)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| program.clone())
            })
            .unwrap_or_else(|| "pi".to_string()),
    }
}

/// The spec a fresh session records before any host has named a model.
fn no_model_spec() -> String {
    driver::placeholder_model().spec()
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
            "rpi: no saved session for {}, starting a fresh one",
            cwd.display()
        );
        return Ok(Startup::Fresh);
    };
    let open = OpenSession::load(summary.id, storage)
        .map_err(|error| eyre!("cannot open {}: {error}", summary.id))?;
    Ok(Startup::Session(open))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tab whose record names `host_session`, built the way the tabs a reload hands back are: an
    /// in-memory session one generation carried into the next.
    fn tab(storage: &StateDir, host_session: Option<&std::path::Path>) -> OpenSession {
        let mut open = OpenSession::fresh(&no_model_spec(), "/tmp", storage);
        open.session.meta.host_session =
            host_session.map(|path| path.to_string_lossy().into_owned());
        open
    }

    #[test]
    fn the_resume_hint_names_the_saved_session_file_on_a_terminal() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("my session.jsonl");
        let missing = tmp.path().join("gone.jsonl");
        std::fs::write(&file, "{}\n").unwrap();

        assert_eq!(
            resume_hint(&file, false),
            None,
            "redirected output is not a terminal to print a hint to"
        );
        assert_eq!(
            resume_hint(&missing, true),
            None,
            "a session file that is not on disk is nothing to resume"
        );
        let hint = resume_hint(&file, true).expect("a saved session has a hint");
        let file_text = file.to_string_lossy();
        let expected_path = shell_words::quote(&file_text);
        assert_eq!(
            hint,
            format!("To resume this session:\nrpi --resume {expected_path}")
        );
    }

    #[test]
    fn a_reload_resumes_the_focused_tabs_host_session() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StateDir::from_path(tmp.path().to_path_buf());
        let pi_file = tmp.path().join("pi-session.jsonl");
        std::fs::write(&pi_file, "{}\n").unwrap();
        let carried = (vec![tab(&storage, None), tab(&storage, Some(&pi_file))], 1);

        assert_eq!(
            resume_host(None, Some(&carried)),
            Some(pi_file),
            "the reload's host must open the conversation the focused tab already shows"
        );
    }

    #[test]
    fn a_reload_of_a_tab_with_no_pi_session_starts_one() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StateDir::from_path(tmp.path().to_path_buf());
        let gone = tmp.path().join("deleted-session.jsonl");
        let carried = (vec![tab(&storage, Some(&gone))], 0);

        assert_eq!(
            resume_host(None, Some(&carried)),
            None,
            "a file that is gone is no session to resume, and a fresh one is what a resumed start does"
        );
    }
}
