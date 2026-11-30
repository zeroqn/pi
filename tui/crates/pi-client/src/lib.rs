//! Single-threaded ratatui event loop; the driver that speaks to `pi --mode rpc` runs on a tokio task off
//! the UI thread. `AgentHandles` carries that task's envelope channel, `dispatch()` processes the `Action`s
//! `App::update()` returns, and scroll and drag events are coalesced from the queue to avoid jank.

pub mod animation;
pub mod app;
mod appearance;
#[doc(hidden)]
pub mod bench_support;
pub mod chat;
mod clipboard;
mod connect;
mod clock;
mod color_compat;
mod components;
mod decor_worker;
pub use components::command::{BUILTIN_COMMANDS, BuiltinAction, BuiltinCommand};
pub use components::keybindings;
mod highlight;
pub use highlight::highlight_ansi;
pub mod image;
mod markdown;
mod plugin_types;
pub use markdown::text_to_lines;
mod render_worker;
pub mod repaint;
mod selection;
pub mod splash;
mod storage_writer;
mod styled;
mod text_buffer;
mod theme;
mod trust_card;
mod tty_probe;
pub use theme::BUNDLED_THEMES;
pub use trust_card::ask_trust;
pub mod update;
pub mod wrap;

pub mod driver;
mod event_loop;
mod input;
mod present;
mod terminal;
mod terminal_image;

use std::time::Instant;

use color_eyre::Result;
use pi_agent::session::{StoreError, save_new};
use pi_config::UiConfig;
use pi_storage::StateDir;
use pi_storage::blocking;
use pi_storage::id::MakiId;
use pi_storage::sessions::{SAVE_FAILED, SessionClaim, SessionError};

/// The tabs keep their own name, but the type is the same one the drivers
/// persist, by construction rather than by coincidence.
pub use pi_agent::session::StoredSession as AppSession;

/// A session a tab has open, with the right to write it. Kept as one value so a
/// tab never gets a session without its claim, and the claim follows the
/// session across `/reload` and into every snapshot the storage writer queues.
pub struct OpenSession {
    pub session: AppSession,
    pub claim: SessionClaim,
}

impl OpenSession {
    pub fn fresh(model_spec: &str, cwd: &str, storage: &StateDir) -> Self {
        let claim = SessionClaim::fresh(storage);
        let mut session = AppSession::new(model_spec, cwd);
        session.id = claim.id();
        Self { session, claim }
    }

    pub fn load(id: MakiId, storage: &StateDir) -> Result<Self, SessionError> {
        let (session, claim) = AppSession::claim_and_load(id, storage)?;
        Ok(Self { session, claim }.named_from_transcript())
    }

    /// [`Self::load`] with a busy claim waited out on the tokio timer. The
    /// parse is CPU work, so it still goes to the blocking pool.
    pub(crate) async fn load_async(id: MakiId, storage: StateDir) -> Result<Self, SessionError> {
        let claim = SessionClaim::acquire_async(id, &storage).await?;
        blocking(move || {
            let session = AppSession::load_claimed(&claim, &storage)?;
            Ok(Self { session, claim }.named_from_transcript())
        })
        .await
    }

    /// A session read back from disk keeps the name the file carries, with one exception: a session
    /// nothing has ever named still carries storage's default, and its transcript is right here. Every
    /// file written before the first prompt named a session is in that state, so the fix for those is a
    /// derive at the one seam every load passes through (`--resume <path>`, `--continue`, and the
    /// picker's switch, which loads through here too).
    ///
    /// The name reaches disk on the tab's first `checkpoint`, like every other title change: this is a
    /// load, and the storage writer is the only thing that writes a session.
    fn named_from_transcript(mut self) -> Self {
        self.session.update_title_if_default(None);
        self
    }

    /// For a session no tab opens. The write lands before this returns, so a
    /// caller told the id already finds it in a listing.
    pub(crate) fn store(self, storage: &StateDir) -> Result<MakiId, StoreError> {
        save_new(self.session, &self.claim, storage)
    }
}

#[cfg(test)]
impl OpenSession {
    /// For sessions a test built by hand. Production code claims before it
    /// reads, see [`Self::load`].
    pub(crate) fn claimed(session: AppSession, storage: &StateDir) -> Self {
        let claim = SessionClaim::acquire(session.id, storage).expect("a session no test holds");
        Self { session, claim }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pi_providers::Message;
    use pi_storage::sessions::{SESSIONS_DIR, title_from};

    const MODEL: &str = "deepseek/deepseek-flash";
    const CWD: &str = "/tmp";
    const PROMPT: &str = "wire the picker rows";
    const ANSWER: &str = "answer: by naming it from the first prompt";

    /// A scratch store with the sessions directory in it, and nothing else.
    fn storage(dir: &tempfile::TempDir) -> StateDir {
        let storage = StateDir::from_path(dir.path().to_path_buf());
        storage.ensure_subdir(SESSIONS_DIR).expect("the sessions dir");
        storage
    }

    /// Writes a session the way a build without the derive left one on disk, and lets go of the claim:
    /// `load` takes one of its own, and a lock this test kept would be a conflict rather than a read.
    fn written(storage: &StateDir, title: Option<&str>, said: bool) -> MakiId {
        let mut open = OpenSession::fresh(MODEL, CWD, storage);
        if said {
            open.session.push_message(Message::user(PROMPT.into()));
            open.session.push_message(Message::assistant(vec![
                pi_providers::ContentBlock::Text { text: ANSWER.into() },
            ]));
        }
        if let Some(title) = title {
            open.session.set_title(title.into());
        }
        open.claim.persist(&open.session).expect("the fixture file");
        let id = open.session.id;
        // The claim's file handle is the lock; letting go of it is what makes `load` able to read.
        drop(open);
        id
    }

    /// A file written before anything named the session, the way every session on a user's disk was
    /// written before the first prompt named one. `OpenSession::load` is the seam `--resume <path>`,
    /// `--continue` and the picker's switch all pass through, so this is what repairs those files.
    #[test]
    fn loading_an_unnamed_session_names_it_from_its_transcript() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let storage = storage(&dir);
        let id = written(&storage, None, true);
        assert_eq!(
            AppSession::load(id, &storage).expect("the file just written").title,
            title_from(None),
            "the fixture really is unnamed"
        );

        let loaded = OpenSession::load(id, &storage).expect("the file just written");

        assert_eq!(loaded.session.title, PROMPT);
    }

    /// The other half of the same rule: a session with nothing said in it has no name to derive, so it
    /// keeps the default and the picker says `(untitled)` instead of inventing one.
    #[test]
    fn loading_a_session_nobody_has_spoken_in_keeps_the_default() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let storage = storage(&dir);
        let id = written(&storage, None, false);

        let loaded = OpenSession::load(id, &storage).expect("the file just written");

        assert_eq!(loaded.session.title, title_from(None));
    }

    /// A name the file already carries is not second-guessed, whatever it says.
    #[test]
    fn loading_a_named_session_keeps_its_name() {
        let dir = tempfile::tempdir().expect("a scratch dir");
        let storage = storage(&dir);
        let id = written(&storage, Some("a name of its own"), true);

        let loaded = OpenSession::load(id, &storage).expect("the file just written");

        assert_eq!(loaded.session.title, "a name of its own");
    }
}

/// Width of the controlling terminal, if any. Answers even when stdout is
/// redirected, so callers that care gate on [`std::io::IsTerminal`].
pub fn terminal_width() -> Option<u16> {
    crossterm::terminal::size().ok().map(|(w, _)| w)
}

pub use connect::PendingConnection;
pub use event_loop::EventLoopParams;

/// How a UI generation ended. On `Reload`, each tab carries its in-memory session so the caller reopens
/// everything without re-reading from disk, and its claim, so no other process can take the session while
/// the UI rebuilds.
pub enum RunOutcome {
    Exit {
        session_id: Option<MakiId>,
        code: i32,
    },
    Reload {
        tabs: Vec<OpenSession>,
        focused: usize,
    },
}

pub async fn run(params: EventLoopParams, initial_prompt: Option<String>) -> Result<RunOutcome> {
    // The one place a UI generation starts, so the one place the user's `[ui]` settings are read. Ticket
    // 04 recorded the hole: `UiConfig::load` existed and nothing called it, so the client ignored its
    // config file. A file that half-parses gives every setting it did parse, and each problem is a flash.
    let mut params = params;
    match pi_storage::paths::config_dir() {
        Ok(dir) => {
            let (config, warnings) = UiConfig::load(&dir.join("config.toml"));
            params.ui_config = config;
            params.startup_warnings.extend(warnings);
        }
        Err(error) => params
            .startup_warnings
            .push(format!("no config directory, using defaults: {error}")),
    }
    // What the window's own cells are painted with. Applied with the rest of the config rather than with
    // the theme, because it outlives a theme switch: the theme picker changes the colours, not this.
    if let Some(warning) = theme::set_window_background(&params.ui_config.background) {
        params.startup_warnings.push(warning);
    }
    let params = params;
    let report = {
        let (_guard, mut terminal) = terminal::TerminalGuard::init(params.max_log_bytes)?;
        color_compat::init();
        // The probe answers two questions at once: which theme a `light/dark` pair wants, and what
        // colour a blended band has to be mixed with. Either one is a reason to ask.
        // A band blender needs the field's colour whenever the field is the terminal's and the percentage
        // leaves anything to blend. Naming none is the common case: the default shade applies on a
        // transparent window, so the probe asks by default rather than only for a `light/dark` pair.
        let field_needed = params.ui_config.band_opacity != Some(100) && !theme::window_is_painted();
        appearance::init(params.ui_config.theme.as_ref(), field_needed);
        // A blend with nothing to mix against leaves the theme's colour, which looks exactly like the
        // setting being ignored. Say so instead of letting the user wonder.
        let mut params = params;
        if params.ui_config.band_opacity.unwrap_or(pi_config::BAND_OPACITY_ON_TERMINALS_FIELD) < 100
            && theme::background() == ratatui::style::Color::Reset
            && appearance::background_rgb().is_none()
        {
            params.startup_warnings.push(
                "ui.band_opacity: the terminal did not report its background, so bands keep the theme's colour"
                    .to_owned(),
            );
        }
        let el = event_loop::EventLoop::new(&mut terminal, params).await?;
        el.run(initial_prompt).await?
    };
    // Nothing is going to ask for a file list after the last frame, and a walk
    // of a large tree has no business burning cores through teardown.
    pi_agent::cancel_walks();
    let event_loop::ShutdownReport {
        exit,
        tabs,
        focused,
        unsaved,
    } = report;
    for id in unsaved {
        eprintln!("{SAVE_FAILED}{id}");
    }
    Ok(match exit {
        components::ExitRequest::Reload => RunOutcome::Reload { tabs, focused },
        exit => {
            let session_id = tabs
                .get(focused)
                .filter(|tab| app::session_has_content(&tab.session))
                .map(|tab| tab.session.id);
            let started = Instant::now();
            drop(tabs);
            tracing::info!(
                elapsed_ms = started.elapsed().as_millis() as u64,
                "session buffers dropped"
            );
            RunOutcome::Exit {
                session_id,
                code: exit.code(),
            }
        }
    })
}
