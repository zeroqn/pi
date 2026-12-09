//! Session files: the right to write one, the meta every session carries, and
//! the append-only log primitives.
//!
//! A session lives as `sessions/<id>.jsonl`, one JSON record per line, so a
//! save costs the delta rather than the transcript. The format is maki's,
//! field for field and tag for tag: a session this client wrote is still the
//! file the widgets and the picker were built against, and moving the crate
//! must not change what lands on disk.
//!
//! This module owns the *file* — the claim, the record envelopes, the cursors,
//! the divergence rules and the archive a shrink parks its old turns in. It
//! does not own the *document*: the transcript, its tool outputs and its
//! subagent histories are `pi-agent`'s type, so [`SessionDocument`] is the seam
//! between them and neither crate names the other's data.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::{info, warn};

use crate::id::{MakiId, MakiIdParseError};
use crate::lock::{Lock, LockError};
use crate::{StateDir, StorageError, atomic_write};

/// 3: messages write `kind` as a bare tag with `facts` beside it. Bump it only
/// when an older build would lose data reading the new shape; additive changes
/// (new fields, new block types) need no bump.
pub const LOG_FORMAT_VERSION: u32 = 3;
/// The refusal is all a user who rolled back across a format bump gets, so it
/// says which way to go and which format it found.
const NEWER_LOG_FORMAT: &str = "written by a newer pi client, log format";
/// The directory under the state dir holding one `<id>.jsonl` per session. The
/// picker's list is `scan_sessions` over it, because pi's RPC has no session
/// list to ask.
pub const SESSIONS_DIR: &str = "sessions";
/// Printed on stderr when a transcript never reached disk. Nobody reads a
/// `warn!` in a scripted run or a status bar that is about to close, and the
/// next start would quietly continue a session missing a turn.
pub const SAVE_FAILED: &str = "pi: failed to save session ";
const EPOCH_CHANGED: &str = "messages were rewritten";
const FILE_CHANGED_UNDERNEATH: &str = "file changed underneath";
/// Exported because the guard lives with the document: only it can tell that
/// its message list shrank or that it dropped the frame they were sent under.
pub const CURSOR_AHEAD: &str = "cursor ahead of session";
pub const FRAME_DROPPED: &str = "frame was dropped";
const LOG_BLOATED: &str = "too many stale meta records";
/// Every append leaves a whole meta record behind and only the last one is ever
/// read. Past this many, the log is rewritten and they all go away at once.
const MAX_APPENDS: usize = 512;
/// Where a rewrite that drops turns parks the log first, as `archive/<id>/`.
const ARCHIVE_DIR: &str = "archive";
/// Beside `<seq>.jsonl`, what sealed that window.
const ARCHIVE_META_EXT: &str = "meta";
/// Where [`SessionClaim`] keeps its lock files, as `locks/<id>`. Not `<id>.lock`
/// next to the log, because the sessions dir is read on every scan and would
/// wade through one lock file per session.
const LOCKS_DIR: &str = "locks";
/// A `msg` line starts with this. Matching the prefix beats parsing the log.
const MSG_PREFIX: &[u8] = br#"{"t":"msg""#;
/// The two thinking modes that are neither an effort level nor a token count.
/// `Display`, `parse_setting` and the thinking picker all spell them from here,
/// so every surface offers exactly the strings the parser accepts.
pub const THINKING_OFF: &str = "off";
pub const THINKING_ADAPTIVE: &str = "adaptive";

/// Hands out the token that tags one append-only run of a message list.
/// Process wide, so two runs never pick the same number.
static EPOCH: AtomicU64 = AtomicU64::new(1);

pub fn next_epoch() -> u64 {
    EPOCH.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug)]
pub enum SessionError {
    Storage(StorageError),
    VersionMismatch {
        found: u32,
        expected: u32,
    },
    NewerLogFormat {
        found: u32,
    },
    IdMismatch {
        log_id: MakiId,
        given_id: MakiId,
    },
    CorruptHeaderId {
        path: String,
        raw_id: String,
        source: MakiIdParseError,
    },
    MissingHeader {
        path: String,
    },
    LogDiverged {
        reason: &'static str,
    },
    Busy {
        id: MakiId,
    },
    ClaimMismatch {
        claim_id: MakiId,
        given_id: MakiId,
    },
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(error) => error.fmt(f),
            Self::VersionMismatch { found, expected } => write!(
                f,
                "incompatible session version {found} (expected {expected})"
            ),
            Self::NewerLogFormat { found } => write!(
                f,
                "session log {NEWER_LOG_FORMAT} {found}; this build reads up to {LOG_FORMAT_VERSION}"
            ),
            Self::IdMismatch { log_id, given_id } => {
                write!(f, "session ID mismatch: log owns {log_id}, got {given_id}")
            }
            Self::CorruptHeaderId {
                path,
                raw_id,
                source,
            } => write!(
                f,
                "session log {path} has header id {raw_id:?} that is not a valid id: {source}"
            ),
            Self::MissingHeader { path } => {
                write!(f, "session log {path} has no header record")
            }
            Self::LogDiverged { reason } => {
                write!(f, "session log diverged ({reason}); rewrite required")
            }
            Self::Busy { id } => {
                write!(f, "session {id} is open in another pi client process")
            }
            Self::ClaimMismatch { claim_id, given_id } => write!(
                f,
                "session {given_id} cannot be written while holding the claim on {claim_id}"
            ),
        }
    }
}

impl std::error::Error for SessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Storage(error) => Some(error),
            Self::CorruptHeaderId { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<StorageError> for SessionError {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

impl SessionError {
    /// "Nothing was ever written here", as opposed to "something is there and
    /// this process could not read it". A caller that creates a session when
    /// the load fails has to tell the two apart, or it answers an unreadable
    /// session by overwriting it.
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Storage(StorageError::NotFound(_)))
    }

    /// Another client owns this session. Unlike other read failures, the caller
    /// must not answer this one by starting a new session: the transcript is
    /// fine, it just belongs to someone else, and moving on quietly would hide
    /// the conflict.
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Busy { .. })
    }
}

/// The right to write one session. Every write takes one and reads the id out
/// of it, so "which session may I replace" has exactly one answer.
///
/// Take it before reading the transcript, not just before writing. Two clients
/// that both read first would still take turns clobbering each other, and the
/// second would build a whole conversation on a stale copy.
///
/// Clones share one lock, released when the last clone drops. That is how a
/// snapshot queued for the writer task keeps its session locked until it lands,
/// without the process ever claiming the same id twice.
#[derive(Clone)]
pub struct SessionClaim(Arc<ClaimInner>);

struct ClaimInner {
    id: MakiId,
    /// Where the transcript would be, so [`Drop`] can ask whether there is one.
    dir: PathBuf,
    /// `None` where the filesystem cannot lock (some NFS, a read-only state
    /// dir). Refusing to run there would break setups that work today, so the
    /// claim still gates every write but protects nothing.
    lock: Option<Lock>,
    origin: ClaimOrigin,
    /// Where [`SessionClaim::persist`] appends next. It lives on the claim
    /// because a cursor is only safe while nobody else can write the file. Kept
    /// past its claim, it could append to a file another process replaced.
    cursor: Mutex<Option<SessionLog>>,
}

/// Whether the id was minted here or came off disk. A minted id can never have
/// anything at its path, so its last claim can skip the filesystem question.
enum ClaimOrigin {
    Fresh,
    Existing,
}

impl fmt::Debug for SessionClaim {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionClaim")
            .field("id", &self.0.id)
            .field("locked", &self.0.lock.is_some())
            .finish()
    }
}

impl SessionClaim {
    fn new(id: MakiId, dir: PathBuf, lock: Option<Lock>, origin: ClaimOrigin) -> Self {
        Self(Arc::new(ClaimInner {
            id,
            dir,
            lock,
            origin,
            cursor: Mutex::default(),
        }))
    }

    pub fn acquire(id: MakiId, dir: &StateDir) -> Result<Self, SessionError> {
        Self::acquire_in(id, &dir.ensure_subdir(SESSIONS_DIR)?)
    }

    /// Retries for a moment before calling the session busy. Claims are dropped
    /// and retaken all the time (a tab swaps sessions, a delete retakes what a
    /// closed tab let go), and a pi child caught between fork and exec still
    /// holds a copy of the fd we just closed. A real holder outlasts the retry,
    /// see [`Lock::acquire_retrying`].
    pub fn acquire_in(id: MakiId, dir: &Path) -> Result<Self, SessionError> {
        Self::from_lock(
            id,
            dir,
            Lock::acquire_retrying(&lock_path(dir, id)),
            ClaimOrigin::Existing,
        )
    }

    /// [`Self::acquire`] with the retry on the tokio timer instead of a
    /// sleeping thread.
    pub async fn acquire_async(id: MakiId, dir: &StateDir) -> Result<Self, SessionError> {
        let sessions_dir = dir.path().join(SESSIONS_DIR);
        tokio::fs::create_dir_all(&sessions_dir)
            .await
            .map_err(StorageError::from)?;
        let lock = Lock::acquire_retrying_async(lock_path(&sessions_dir, id)).await;
        Self::from_lock(id, &sessions_dir, lock, ClaimOrigin::Existing)
    }

    fn from_lock(
        id: MakiId,
        dir: &Path,
        lock: Result<Lock, LockError>,
        origin: ClaimOrigin,
    ) -> Result<Self, SessionError> {
        match lock {
            Ok(lock) => Ok(Self::new(id, dir.to_path_buf(), Some(lock), origin)),
            Err(LockError::Held { .. }) => Err(SessionError::Busy { id }),
            Err(LockError::Io { path, source }) => {
                warn!(
                    error = %source,
                    path = %path.display(),
                    session_id = %id,
                    "cannot lock session; concurrent writes to it are unprotected"
                );
                Ok(Self::new(id, dir.to_path_buf(), None, origin))
            }
        }
    }

    /// A claim on a newly minted id. Nobody else can hold an id nobody has
    /// seen, so this never fails.
    pub fn fresh(dir: &StateDir) -> Self {
        let id = MakiId::generate();
        let sessions_dir = dir.path().join(SESSIONS_DIR);
        let lock = Lock::acquire(&lock_path(&sessions_dir, id));
        Self::from_lock(id, &sessions_dir, lock, ClaimOrigin::Fresh).unwrap_or_else(|e| {
            warn!(error = %e, session_id = %id, "fresh session left unprotected");
            Self::new(id, sessions_dir, None, ClaimOrigin::Fresh)
        })
    }

    /// Whether a writer holds `id` right now. Unlike [`Self::acquire`] it never
    /// waits and never takes the claim, so a reader asking is never slowed down
    /// and never gets in a writer's way.
    pub fn is_held(id: MakiId, dir: &StateDir) -> bool {
        let path = lock_path(&dir.path().join(SESSIONS_DIR), id);
        matches!(Lock::acquire_shared(&path), Err(LockError::Held { .. }))
    }

    pub fn id(&self) -> MakiId {
        self.0.id
    }

    /// The sessions directory this claim writes into.
    pub fn dir(&self) -> &Path {
        &self.0.dir
    }

    /// Writes `session` the cheapest sound way: an append while the cursor this
    /// claim keeps still describes the file, a full rewrite otherwise.
    pub fn persist(&self, session: &impl SessionDocument) -> Result<(), SessionError> {
        let mut cursor = self.0.cursor.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(log) = cursor.as_mut() {
            // A failed append rolls the file back to the last full record, so
            // the cursor still fits. Keeping it saves a second full write, the
            // last thing a failing disk needs. Only divergence makes it stale.
            match log.append(self, session) {
                Err(SessionError::LogDiverged { .. }) => {}
                appended => return appended,
            }
        }
        *cursor = None;
        *cursor = Some(SessionLog::rewrite_claimed(&self.0.dir, self, session)?);
        Ok(())
    }

    /// For writes that bypass [`Self::persist`], which leave the cursor
    /// pointing at a file that is gone.
    fn forget_cursor(&self) {
        *self.0.cursor.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The one check between a claim and a write.
    fn allows(&self, id: MakiId) -> Result<(), SessionError> {
        match self.0.id == id {
            true => Ok(()),
            false => Err(SessionError::ClaimMismatch {
                claim_id: self.0.id,
                given_id: id,
            }),
        }
    }
}

impl Drop for ClaimInner {
    /// Every run claims an id before it knows whether a turn will happen, so a
    /// client opened and quit leaves a lock file for an id with no session, and
    /// so does a delete. The last holder is the only one who knows nothing will
    /// write the id again, so it removes the file. Otherwise `locks/` grows by
    /// one file per session ever created.
    ///
    /// The lock is still held here, since fields drop after this body, so a
    /// process that opened the file before the unlink has to wait for us. It
    /// then locks a file nobody else can find. That is harmless, because only
    /// ids without a transcript get here and there is nothing to clobber.
    fn drop(&mut self) {
        if self.lock.is_some() && !self.has_transcript() {
            let _ = fs::remove_file(lock_path(&self.dir, self.id));
        }
    }
}

impl ClaimInner {
    fn has_transcript(&self) -> bool {
        match self.origin {
            ClaimOrigin::Fresh => jsonl_path(&self.dir, self.id).exists(),
            ClaimOrigin::Existing => locate_session_file(&self.dir, self.id).is_some(),
        }
    }
}

fn locks_dir(dir: &Path) -> PathBuf {
    dir.join(LOCKS_DIR)
}

fn lock_path(dir: &Path, id: MakiId) -> PathBuf {
    locks_dir(dir).join(id.to_string())
}

/// The one place that decides what a session's file is called, so a reader that
/// lists sessions and a writer that appends to one cannot disagree.
pub fn jsonl_path(dir: &Path, id: MakiId) -> PathBuf {
    dir.join(format!("{id}.jsonl"))
}

/// The first user message's text, read from the head of the file and no further.
///
/// A session's header carries its title, and a title is only written when something names it — so a file
/// written before anything did still says "New session" (or whatever the default is) in its header, while
/// its very first record after the header is the prompt that would name it. A picker that shows the default
/// for every old session is useless, and reading whole transcripts to fix that is not affordable for a list
/// of a hundred files, so this reads at most `limit` bytes and stops at the first user message.
pub fn first_user_text_head(path: &Path, limit: usize) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file.take(limit as u64));
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return None,
            Ok(_) => {}
            Err(_) => return None,
        }
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if record.get("t").and_then(Value::as_str) != Some("msg") {
            continue;
        }
        let Some(message) = record.get("d") else { continue };
        if message.get("role").and_then(Value::as_str) != Some("user") {
            continue;
        }
        return match message.get("content") {
            Some(Value::String(text)) => Some(text.clone()),
            Some(Value::Array(blocks)) => blocks.iter().find_map(|block| {
                block
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            }),
            _ => None,
        };
    }
}

fn locate_session_file(dir: &Path, id: MakiId) -> Option<PathBuf> {
    let path = jsonl_path(dir, id);
    path.exists().then_some(path)
}

/// Per-model token breakdown entry. Shaped like `pi_providers::TokenUsage` with
/// the two extra money fields a resumed session needs, because the deserializer
/// that reads this lives in the session file and must not depend on a newer
/// idea of what a usage counter is.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StoredTokenUsage {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub cache_creation: u64,
    #[serde(default)]
    pub cache_read: u64,
    /// What the turns billed, in USD. Prices move (some providers by the hour),
    /// so re-pricing these counters later would be fiction. `None` on unpriced
    /// models, and on entries written before we recorded it until the next load
    /// settles an estimate into them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    /// What the same turn would have billed at the provider's published list
    /// price, kept only for subsidised (flat-subscription) models. `None` on
    /// every ordinary turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subsidised_list_cost: Option<f64>,
}

impl StoredTokenUsage {
    pub fn total_input(&self) -> u64 {
        self.input
            .saturating_add(self.cache_read)
            .saturating_add(self.cache_creation)
    }

    pub fn total(&self) -> u64 {
        self.total_input().saturating_add(self.output)
    }
}

impl std::ops::AddAssign for StoredTokenUsage {
    fn add_assign(&mut self, rhs: Self) {
        self.input = self.input.saturating_add(rhs.input);
        self.output = self.output.saturating_add(rhs.output);
        self.cache_creation = self.cache_creation.saturating_add(rhs.cache_creation);
        self.cache_read = self.cache_read.saturating_add(rhs.cache_read);
        add_cost(&mut self.cost, rhs.cost);
        add_cost(&mut self.subsidised_list_cost, rhs.subsidised_list_cost);
    }
}

/// The wire's usage block carries no money, so a running bill reads the stored
/// row's counters and keeps its own.
impl From<StoredTokenUsage> for pi_providers::TokenUsage {
    fn from(stored: StoredTokenUsage) -> Self {
        Self {
            input: stored.input,
            output: stored.output,
            cache_creation: stored.cache_creation,
            cache_read: stored.cache_read,
            cost: stored.cost,
        }
    }
}

impl From<pi_providers::TokenUsage> for StoredTokenUsage {
    fn from(usage: pi_providers::TokenUsage) -> Self {
        Self {
            input: usage.input,
            output: usage.output,
            cache_creation: usage.cache_creation,
            cache_read: usage.cache_read,
            cost: usage.cost,
            subsidised_list_cost: None,
        }
    }
}

/// The one way costs are summed, re-exported by `pi-providers` so every running
/// total agrees: `None` until the first priced turn shows up, and from there it
/// only grows.
pub fn add_cost(total: &mut Option<f64>, addend: Option<f64>) {
    if let Some(addend) = addend {
        *total = Some(total.unwrap_or_default() + addend);
    }
}

/// Everything the tab mirrors from its own live state into the session file:
/// what the user set and left half-typed, never what a finished turn produced.
///
/// Built field by field by the app so a new field has to pick a side, which is
/// why there is no `Default`-spread anywhere: a new field would silently join
/// the persisted set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionMeta {
    #[serde(default)]
    pub session_rules: Vec<StoredRule>,
    #[serde(default)]
    pub context_size: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_draft: Option<String>,
    /// Which plugin writers held the draft, `None` when none did.
    ///
    /// Stays a field even though nothing writes it any more: pi has no plugin
    /// runtime to attribute a rewrite to, so every write passes `None`, but
    /// dropping it would change the on-disk format for every session already
    /// written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_draft_writers: Option<StoredWriters>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queued_messages: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<StoredThinking>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fast: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub workflow: bool,
    /// `None` when the user never set yolo for this session, which is what
    /// makes `--yolo` a property of the invocation rather than of the log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yolo: Option<bool>,
    /// Background tasks the model was promised a result for and has not read.
    /// Whatever is left here on resume died with the process that ran it, and
    /// the model is told so instead of waiting forever.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_background: Vec<String>,
    /// The `pi --mode rpc` session file this tab mirrors, as `get_state`'s
    /// `sessionFile` reported it.
    ///
    /// A pointer, never content: the conversation is pi's, the transcript
    /// beside it is what this client rendered. Resuming sends
    /// `switch_session{sessionPath}` and both halves come back together. `None`
    /// for a session whose host file pi never created — it makes one only once
    /// the session holds a message — and for one written before this field
    /// existed, which resumes on its transcript alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_session: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StoredEffect {
    Allow,
    Deny,
}

/// What the plugins that wrote a draft held, kept only as far as a reload can
/// vouch for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StoredWriters {
    /// Each of them could send a prompt, which takes `agent` and
    /// `session_write`, like the sender of a turn a rewind or a fork brought
    /// back.
    Agent,
    /// Their grants were lost, so they hold nothing. A value from a newer build
    /// lands here too, so it costs the draft its writers and not the whole meta
    /// line.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRule {
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    pub effect: StoredEffect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThinkingParseError {
    Unknown(String),
    BudgetZero,
}

impl std::fmt::Display for ThinkingParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(value) => write!(
                f,
                "unknown thinking value {value:?} (use off, adaptive, minimal, low, medium, high, or a token budget)"
            ),
            Self::BudgetZero => f.write_str("thinking budget must be greater than zero"),
        }
    }
}

impl std::error::Error for ThinkingParseError {}

/// Floor for every token budget sent to a provider; some APIs reject smaller
/// values.
pub const MIN_THINKING_BUDGET: u32 = 1024;

/// pi's thinking levels are `pi-providers`', because they are the vocabulary
/// `set_thinking_level` speaks: re-exported here so the thousands of session
/// sites that say `pi_storage::sessions::Effort` keep meaning one type.
pub use pi_providers::Effort;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub enum StoredThinking {
    Off,
    Adaptive,
    Effort { level: Effort },
    Budget { tokens: u32 },
}

impl StoredThinking {
    /// The one string-to-thinking parser: `/thinking`, the config file and the
    /// saved-session reader all delegate here, so every surface offers exactly
    /// the strings the parser accepts.
    pub fn parse_setting(input: &str) -> Result<Self, ThinkingParseError> {
        match input.trim() {
            THINKING_OFF => Ok(Self::Off),
            THINKING_ADAPTIVE => Ok(Self::Adaptive),
            other => {
                if let Some(level) = Effort::parse(other) {
                    return Ok(Self::Effort { level });
                }
                match other.parse::<u32>() {
                    Ok(0) => Err(ThinkingParseError::BudgetZero),
                    Ok(tokens) => Ok(Self::Budget { tokens }),
                    Err(_) => Err(ThinkingParseError::Unknown(other.to_string())),
                }
            }
        }
    }
}

/// A budget is an absolute token count, and pi's wire carries levels instead
/// (`off`/`minimal`/`low`/`medium`/`high`). Asking for the model's own default
/// is the closest honest projection: the client cannot name the number, and
/// dropping to `off` would discard the intent entirely.
impl From<StoredThinking> for pi_providers::ThinkingConfig {
    fn from(stored: StoredThinking) -> Self {
        match stored {
            StoredThinking::Off => Self::Off,
            StoredThinking::Adaptive | StoredThinking::Budget { .. } => Self::Adaptive,
            StoredThinking::Effort { level } => Self::Effort(level),
        }
    }
}

impl From<pi_providers::ThinkingConfig> for StoredThinking {
    fn from(thinking: pi_providers::ThinkingConfig) -> Self {
        match thinking {
            pi_providers::ThinkingConfig::Off => Self::Off,
            pi_providers::ThinkingConfig::Adaptive => Self::Adaptive,
            pi_providers::ThinkingConfig::Effort(level) => Self::Effort { level },
        }
    }
}

/// Inverse of [`StoredThinking::parse_setting`].
impl fmt::Display for StoredThinking {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => f.write_str(THINKING_OFF),
            Self::Adaptive => f.write_str(THINKING_ADAPTIVE),
            Self::Effort { level } => f.write_str(level.as_str()),
            Self::Budget { tokens } => write!(f, "{tokens}"),
        }
    }
}

/// The `tools` array the messages went out with, so a reader sending its own
/// request on top of them lands on the same cache prefix. Only valid on the
/// model it was fitted for: another model has no cache to hit and may reject
/// the wire, so the model travels with it.
#[derive(Clone)]
pub struct SessionTools {
    pub model: String,
    pub wire: Arc<Value>,
}

/// One subagent a session spawned, mirrored so a reload can rebuild its tab.
///
/// pi's children are separate pi sessions, not events, so what is kept here is
/// the bookkeeping the tab needs to reopen: which call spawned it, what model
/// and thinking it ran on, and what it cost. The transcript itself is the
/// child's own session file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredSubagent {
    pub tool_use_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Absent on subagents written before this was recorded, and the one flag
    /// that says whether `fast` below is the subagent's or just a default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<StoredThinking>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fast: bool,
    /// The plugin that opened it, absent on a task a tool call spawned. Kept
    /// because it is string-typed task bookkeeping, not a runtime handle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<Arc<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    /// Unix seconds. Absent on subagents written before they were recorded, and
    /// `ended_at` on one killed mid-run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
}

pub trait TitleSource {
    fn first_user_text(&self) -> Option<&str>;
}

/// A pasted code block bakes `\n` into a title and skews width-based padding in
/// single-line UI like the picker, so every title entry point calls this.
/// Titles reach terminals as they are, and an imported one may hold anything, so
/// control characters split words too: a leftover ESC or BEL could write the
/// clipboard (OSC 52) or fake a link.
pub fn normalize_title(title: &str) -> String {
    title
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn generate_title<M: TitleSource>(messages: &[M]) -> String {
    title_from(messages.iter().find_map(|m| m.first_user_text()))
}

/// The cap the picker and the window title rely on: a title is one line and
/// short enough to leave room for the session's age beside it.
pub fn title_from(text: Option<&str>) -> String {
    let Some(text) = text.map(str::trim).filter(|t| !t.is_empty()) else {
        return DEFAULT_TITLE.into();
    };
    let text = normalize_title(text);

    if text.len() <= MAX_TITLE_LEN {
        return text;
    }

    let boundary = text.floor_char_boundary(MAX_TITLE_LEN);
    let truncated = &text[..boundary];
    match truncated.rfind(' ') {
        Some(pos) if pos > MAX_TITLE_LEN / 2 => format!("{}…", &truncated[..pos]),
        _ => format!("{truncated}…"),
    }
}

const DEFAULT_TITLE: &str = "New session";
const MAX_TITLE_LEN: usize = 60;

// -- the JSONL record envelope --

/// One JSONL record, tag included. Every shape that lands in a session file is
/// spelled here, because the file format belongs to storage: the document that
/// fills the records in supplies values, never tags.
// A `Meta` line carries a whole `SessionMeta`, so this enum is as large as one.
// Boxing it would add an allocation to exactly the path the log exists to make
// cheap, and a line is built, written and dropped inside one call.
#[allow(clippy::large_enum_variant)]
#[derive(Serialize)]
#[serde(tag = "t")]
enum RecordLine {
    #[serde(rename = "header")]
    Header {
        v: u32,
        id: MakiId,
        model: String,
        cwd: String,
        created_at: u64,
    },
    #[serde(rename = "msg")]
    Msg { d: Value },
    #[serde(rename = "out")]
    Out { id: String, d: Value },
    #[serde(rename = "sub_msg")]
    SubMsg { sub: String, d: Value },
    #[serde(rename = "frame")]
    Frame { d: Value },
    /// Written on every append. The last one wins on load.
    #[serde(rename = "meta")]
    Meta {
        title: String,
        token_usage: StoredTokenUsage,
        updated_at: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        subagents: Vec<StoredSubagent>,
        #[serde(default, skip_serializing_if = "HashMap::is_empty")]
        usage_by_model: HashMap<String, StoredTokenUsage>,
        #[serde(flatten)]
        meta: SessionMeta,
    },
}

/// The header record's fields, as the document spells them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHeader {
    pub id: MakiId,
    pub model: String,
    pub cwd: String,
    pub created_at: u64,
}

/// The trailing meta record's fields: the session's own counters plus the
/// per-tab state the app mirrors. Spelled as one struct so a rewrite and an
/// append cannot write different metas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionMetaRecord {
    pub title: String,
    pub token_usage: StoredTokenUsage,
    pub updated_at: u64,
    pub subagents: Vec<StoredSubagent>,
    pub usage_by_model: HashMap<String, StoredTokenUsage>,
    pub meta: SessionMeta,
}

/// One thing an append writes. The log owns the envelope and the order; the
/// document owns the values, so a message's shape can change without touching
/// the file's.
#[derive(Debug, Clone)]
pub enum SessionRecord {
    Msg(Value),
    ToolOutput { id: String, d: Value },
    SubMsg { sub: String, d: Value },
    Frame(Value),
}

impl From<SessionRecord> for RecordLine {
    fn from(record: SessionRecord) -> Self {
        match record {
            SessionRecord::Msg(d) => Self::Msg { d },
            SessionRecord::ToolOutput { id, d } => Self::Out { id, d },
            SessionRecord::SubMsg { sub, d } => Self::SubMsg { sub, d },
            SessionRecord::Frame(d) => Self::Frame { d },
        }
    }
}

/// What the log has already written, so the next append starts where the last
/// one stopped instead of rewriting the transcript.
///
/// The document fills it and compares it: only it knows which messages, tool
/// outputs, subagent transcripts and frame it is holding now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriteCursor {
    pub messages: usize,
    pub tool_ids: BTreeSet<String>,
    pub sub_messages: BTreeMap<String, usize>,
    /// An opaque tag for the prefix frame the messages were sent under, `None`
    /// when none was recorded.
    pub frame: Option<String>,
}

/// The seam between storage and the crate that owns the session document.
///
/// Storage keeps everything that decides *whether* a write is sound — the claim,
/// the file, the cursors, the divergence rules, the archive — and asks the
/// document only for the records and the facts it cannot know. Implemented by
/// `pi_agent::session`'s type, so neither crate has to name the other's data.
pub trait SessionDocument {
    fn id(&self) -> MakiId;

    /// `(epoch, rewrites)`: appending is sound only while both still describe
    /// the file. The owner mints a new pair whenever it replaces a collection
    /// in place, which is what voids an append cursor.
    fn run(&self) -> (u64, u64);

    /// The header record: only a rewrite writes it, so a changed model voids
    /// the cursor rather than appending.
    fn header(&self) -> SessionHeader;

    /// The trailing meta record.
    fn meta_record(&self) -> SessionMetaRecord;

    /// The cursor a write of this document leaves behind.
    fn cursor(&self) -> WriteCursor;

    /// The records an append adds, given what the log has already written.
    ///
    /// Returns [`SessionError::LogDiverged`] with [`CURSOR_AHEAD`] or
    /// [`FRAME_DROPPED`] when the saved cursor no longer describes this
    /// document: nothing is written and [`SessionClaim::persist`] starts the
    /// file over instead.
    fn appended(&self, seen: &WriteCursor) -> Result<Vec<SessionRecord>, SessionError>;

    /// Every record after the header, in order: what a rewrite writes.
    fn records(&self) -> Result<Vec<SessionRecord>, SessionError>;

    /// Whether the log at `on_disk` holds turns this document no longer has.
    /// A compaction or a rewind drops turns, and a rewrite that dropped them
    /// parks the old file in the archive first.
    fn lost_turns(&self, on_disk: &Path) -> bool {
        let _ = on_disk;
        false
    }

    /// Why the next rewrite that drops turns would park the log, and when the
    /// document was last touched. Defaulted, so a document that keeps no history
    /// archives without a reason instead of refusing to write.
    fn sealed(&self) -> (SealedBy, u64) {
        (SealedBy::Unknown, 0)
    }
}

/// A shared handle to a document is a document.
///
/// The client keeps its tab's session behind an `Arc` so a queued snapshot costs
/// a refcount bump rather than a copy, and the storage writer then hands the log
/// `&Arc<StoredSession>`. A blanket impl is what lets the log — and
/// [`SessionClaim::persist`] — take either the handle or the value, since Rust
/// does not deref-coerce behind `impl Trait`.
impl<T: SessionDocument + ?Sized> SessionDocument for Arc<T> {
    fn id(&self) -> MakiId {
        (**self).id()
    }

    fn run(&self) -> (u64, u64) {
        (**self).run()
    }

    fn header(&self) -> SessionHeader {
        (**self).header()
    }

    fn meta_record(&self) -> SessionMetaRecord {
        (**self).meta_record()
    }

    fn cursor(&self) -> WriteCursor {
        (**self).cursor()
    }

    fn appended(&self, seen: &WriteCursor) -> Result<Vec<SessionRecord>, SessionError> {
        (**self).appended(seen)
    }

    fn records(&self) -> Result<Vec<SessionRecord>, SessionError> {
        (**self).records()
    }

    fn lost_turns(&self, on_disk: &Path) -> bool {
        (**self).lost_turns(on_disk)
    }

    fn sealed(&self) -> (SealedBy, u64) {
        (**self).sealed()
    }
}

// -- SessionLog: append-only persistence --

/// The cursor half of a log: what is on disk, so the next append can start after
/// it. Held by [`SessionClaim`], because a cursor is only safe while nobody else
/// can write the file.
pub struct SessionLog {
    session_id: MakiId,
    file: File,
    /// The document's `run()` at the last write. Appending is sound only while
    /// it stays the same.
    saved_run: (u64, u64),
    /// Length of the file after the last write. Anything else means someone
    /// truncated, deleted or wrote it, and an append would corrupt it.
    saved_len: u64,
    cursor: WriteCursor,
    appends: usize,
    /// Serialized trailing meta record; lets `append` persist meta-only changes
    /// (title, draft, updated_at) instead of dropping them.
    saved_meta: Vec<u8>,
}

fn meta_line(record: &SessionMetaRecord) -> Result<Vec<u8>, SessionError> {
    let mut buf = Vec::new();
    append_record(
        &mut buf,
        &RecordLine::Meta {
            title: record.title.clone(),
            token_usage: record.token_usage,
            updated_at: record.updated_at,
            subagents: record.subagents.clone(),
            usage_by_model: record.usage_by_model.clone(),
            meta: record.meta.clone(),
        },
    )?;
    Ok(buf)
}

fn append_record(buf: &mut Vec<u8>, record: &RecordLine) -> Result<(), SessionError> {
    serde_json::to_writer(&mut *buf, record).map_err(StorageError::from)?;
    buf.push(b'\n');
    Ok(())
}

/// Compaction and rewind hand the log a message list without some turns it
/// holds, and writing that out would lose them. So the old file first gets a
/// second name under `archive/<id>/`, where it stays until the session is
/// deleted: the turns a compaction drops are history too. Its own path is
/// untouched until the rename, so [`SessionLog::rewrite`] keeps its
/// crash-safety promise.
fn archive_if_dropping(dir: &Path, session: &impl SessionDocument) {
    let path = jsonl_path(dir, session.id());
    if !session.lost_turns(&path) {
        return;
    }

    let archive_dir = dir.join(ARCHIVE_DIR).join(session.id().to_string());
    if let Err(e) = fs::create_dir_all(&archive_dir) {
        warn!(error = %e, session_id = %session.id(), "cannot create session archive dir");
        return;
    }
    let next = next_archive_seq(&archive_dir);
    let archive_path = archive_dir.join(format!("{next}.jsonl"));
    if let Err(e) = link_archive(&path, &archive_path) {
        warn!(
            error = %e,
            session_id = %session.id(),
            "cannot archive session log before dropping rewrite"
        );
        return;
    }
    // The live log is about to be renamed away. If the archive's directory
    // entry is not durable by then, a crash frees the only inode holding the
    // dropped turns, which is the loss this whole function exists to prevent.
    crate::sync_parent_dir(&archive_path);
    let (sealed_by, sealed_at) = session.sealed();
    write_archive_meta(&archive_path, sealed_by, sealed_at);
    info!(
        session_id = %session.id(),
        sealed_by = sealed_by.as_str(),
        archive = %archive_path.display(),
        "archived session log before dropping rewrite"
    );
}

/// The archive is a second name for the log's current inode. The rewrite
/// renames a fresh file over the path, so the old bytes stay whole under the new
/// name and not one of them is copied. Filesystems with no links (FAT32 on a
/// stick) fall back to a plain copy.
fn link_archive(from: &Path, to: &Path) -> Result<(), std::io::Error> {
    if fs::hard_link(from, to).is_err() {
        // `create_new` first: the name is only free if the seq scan saw every
        // archive, and `fs::copy` would truncate the one it collided with.
        OpenOptions::new().write(true).create_new(true).open(to)?;
        fs::copy(from, to).inspect_err(|_| {
            let _ = fs::remove_file(to);
        })?;
    }
    Ok(())
}

/// The next `<seq>.jsonl`, counting up from the newest name already there. A
/// number cannot step back the way a clock does after an NTP fix or a suspend,
/// so the order is always the truth. The sidecar's mtime says when.
fn next_archive_seq(archive_dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(archive_dir) else {
        return 1;
    };
    let newest = entries.flatten().filter_map(|entry| {
        let path = entry.path();
        if !is_jsonl(&path) {
            return None;
        }
        path.file_stem()?.to_str()?.parse::<u64>().ok()
    });
    newest.max().map_or(1, |seq| seq + 1)
}

fn is_jsonl(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "jsonl")
}

/// What sealed a window: the rewrite that parked its log under
/// `archive/<id>/`. Recorded beside the file, because the archive is the old log
/// and cannot say why it was replaced.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SealedBy {
    /// The turns were summarized away.
    Compaction,
    /// The turns were cut off.
    Rewind,
    /// Written before this build recorded the reason.
    #[default]
    #[serde(other)]
    Unknown,
}

impl SealedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Compaction => "compaction",
            Self::Rewind => "rewind",
        }
    }
}

/// An archived window without its messages, so listing windows never parses a
/// transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveWindow {
    pub seq: u64,
    pub sealed_at: u64,
    pub sealed_by: SealedBy,
}

/// What sealed an archive, written next to it as `<seq>.meta`.
#[derive(Serialize, Deserialize)]
struct ArchiveMeta {
    #[serde(default)]
    sealed_by: SealedBy,
    #[serde(default)]
    sealed_at: u64,
}

/// The session's archived windows, oldest first.
pub fn archives_oldest_first(archive_dir: &Path) -> Vec<ArchiveWindow> {
    let Ok(entries) = fs::read_dir(archive_dir) else {
        return Vec::new();
    };
    let mut windows: Vec<ArchiveWindow> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !is_jsonl(&path) {
                return None;
            }
            let meta = read_archive_meta(&path);
            Some(ArchiveWindow {
                seq: path.file_stem()?.to_str()?.parse().ok()?,
                sealed_at: meta.sealed_at,
                sealed_by: meta.sealed_by,
            })
        })
        .collect();
    windows.sort_unstable_by_key(|window| window.seq);
    windows
}

fn archive_meta_path(archive: &Path) -> PathBuf {
    archive.with_extension(ARCHIVE_META_EXT)
}

/// An archive written before the sidecar existed answers `Unknown` and the time
/// its file was last written, which is the closest thing to a seal time it still
/// holds.
fn read_archive_meta(archive: &Path) -> ArchiveMeta {
    fs::read(archive_meta_path(archive))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or(ArchiveMeta {
            sealed_by: SealedBy::Unknown,
            sealed_at: fs::metadata(archive)
                .ok()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |age| age.as_secs()),
        })
}

fn write_archive_meta(archive: &Path, sealed_by: SealedBy, sealed_at: u64) {
    let meta = ArchiveMeta {
        sealed_by,
        sealed_at,
    };
    let path = archive_meta_path(archive);
    let written = serde_json::to_vec(&meta)
        .map_err(StorageError::from)
        .and_then(|data| atomic_write(&path, &data));
    match written {
        Ok(()) => crate::sync_parent_dir(&path),
        Err(e) => warn!(
            error = %e,
            archive = %archive.display(),
            "cannot record what sealed a session archive"
        ),
    }
}

impl SessionLog {
    /// Starts the file over: writes the whole log through a rename, so a crash
    /// mid-write leaves the old one intact. A rewrite that drops messages
    /// (compaction, rewind) parks the previous file under `archive/<id>/`
    /// first, and the archives go only when the session is deleted.
    ///
    /// The only way to get a usable cursor onto a file this process did not
    /// write: a cursor read back from disk describes the session that was
    /// loaded, never the live one.
    ///
    /// Drops the claim's own cursor, since its file is the one renamed over.
    pub fn rewrite(
        dir: &Path,
        claim: &SessionClaim,
        session: &impl SessionDocument,
    ) -> Result<Self, SessionError> {
        claim.forget_cursor();
        Self::rewrite_claimed(dir, claim, session)
    }

    /// [`Self::rewrite`] for [`SessionClaim::persist`], which holds the cursor
    /// it is about to replace.
    fn rewrite_claimed(
        dir: &Path,
        claim: &SessionClaim,
        session: &impl SessionDocument,
    ) -> Result<Self, SessionError> {
        claim.allows(session.id())?;
        fs::create_dir_all(dir).map_err(StorageError::from)?;
        let path = jsonl_path(dir, session.id());
        let tmp = path.with_extension("jsonl.tmp");

        let mut tmp_file = File::create(&tmp).map_err(StorageError::from)?;
        write_full_session(&mut tmp_file, session)?;
        tmp_file.sync_data().map_err(StorageError::from)?;
        // Last thing before the rename: only a write that lands may archive the
        // log it replaces.
        archive_if_dropping(dir, session);
        fs::rename(&tmp, &path).map_err(StorageError::from)?;
        crate::sync_parent_dir(&path);

        let file = OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(StorageError::from)?;
        Self::cursor_from(session, file)
    }

    pub fn session_id(&self) -> MakiId {
        self.session_id
    }

    /// The claim looks redundant, since a log only comes from a rewrite, which
    /// took one. It is here so a log kept after its claim was dropped cannot
    /// append.
    pub fn append(
        &mut self,
        claim: &SessionClaim,
        session: &impl SessionDocument,
    ) -> Result<(), SessionError> {
        claim.allows(session.id())?;
        self.require_same_id(session)?;
        self.ensure_appendable(session)?;

        let mut buf = Vec::new();
        for record in session.appended(&self.cursor)? {
            append_record(&mut buf, &RecordLine::from(record))?;
        }

        let meta = meta_line(&session.meta_record())?;
        if buf.is_empty() && meta == self.saved_meta {
            return Ok(());
        }
        buf.extend_from_slice(&meta);

        if let Err(e) = self
            .file
            .write_all(&buf)
            .and_then(|()| self.file.sync_data())
        {
            // A failed write can leave partial bytes; roll back to the last
            // record boundary so the file matches the unadvanced cursor and a
            // retry appends cleanly instead of duplicating records.
            let _ = self.file.set_len(self.saved_len);
            return Err(StorageError::from(e).into());
        }

        self.saved_len += buf.len() as u64;
        self.appends += 1;
        self.cursor = session.cursor();
        self.saved_meta = meta;
        Ok(())
    }

    fn cursor_from(session: &impl SessionDocument, file: File) -> Result<Self, SessionError> {
        let saved_len = file.metadata().map(|m| m.len()).unwrap_or_default();
        Ok(Self {
            session_id: session.id(),
            file,
            saved_run: session.run(),
            saved_len,
            cursor: session.cursor(),
            appends: 0,
            saved_meta: meta_line(&session.meta_record())?,
        })
    }

    fn require_same_id(&self, session: &impl SessionDocument) -> Result<(), SessionError> {
        let id = session.id();
        if id != self.session_id {
            return Err(SessionError::IdMismatch {
                log_id: self.session_id,
                given_id: id,
            });
        }
        Ok(())
    }

    /// Ok only while every cursor still describes the file, which is what makes
    /// `saved_len` the file length and the rest of the cursors its content, and
    /// while appending is still cheaper than starting the file over.
    fn ensure_appendable(&self, session: &impl SessionDocument) -> Result<(), SessionError> {
        let reason = if session.run() != self.saved_run {
            EPOCH_CHANGED
        } else if self.file.metadata().map_err(StorageError::from)?.len() != self.saved_len {
            FILE_CHANGED_UNDERNEATH
        } else if self.appends >= MAX_APPENDS {
            LOG_BLOATED
        } else {
            return Ok(());
        };
        Err(SessionError::LogDiverged { reason })
    }
}

fn write_full_session(file: &mut File, session: &impl SessionDocument) -> Result<(), SessionError> {
    let header = session.header();
    let mut buf = Vec::new();
    append_record(
        &mut buf,
        &RecordLine::Header {
            v: LOG_FORMAT_VERSION,
            id: header.id,
            model: header.model,
            cwd: header.cwd,
            created_at: header.created_at,
        },
    )?;
    for record in session.records()? {
        append_record(&mut buf, &RecordLine::from(record))?;
    }
    buf.extend_from_slice(&meta_line(&session.meta_record())?);
    file.write_all(&buf).map_err(StorageError::from)?;
    Ok(())
}

// -- reading the file back --

/// A session file's header record, as read back. Separate from [`SessionHeader`]
/// because a reader also needs the format version the writer stamped, and the
/// writer must not be able to claim a version other than its own.
#[derive(Debug, Clone, Deserialize)]
pub struct StoredHeader {
    pub v: u32,
    pub id: MakiId,
    pub model: String,
    pub cwd: String,
    pub created_at: u64,
}

/// One session as the picker sees it: enough to draw a row, and nothing that
/// requires parsing a transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: MakiId,
    pub title: String,
    pub cwd: String,
    pub updated_at: u64,
    /// The pi session this one mirrors, when its record names one. A session with
    /// a file in both stores is one row in the picker, and this is how the row
    /// that carries the transcript hides the twin pi wrote.
    pub host_session: Option<String>,
}

/// A session file taken apart into the pieces the log writes. The messages are
/// still JSON: turning one into a transcript message is the owning crate's job,
/// so the file format stays this crate's and the message type stays its.
#[derive(Debug)]
pub struct LoadedSession {
    pub header: StoredHeader,
    pub meta: SessionMetaRecord,
    pub messages: Vec<Value>,
    pub tool_outputs: BTreeMap<String, Value>,
    pub subagent_messages: BTreeMap<String, Vec<Value>>,
    pub frame: Option<Value>,
    /// Lines at the end that would not parse and were dropped. A partial flush
    /// can corrupt more than one trailing record, which is exactly why the log
    /// appends whole records and syncs before it advances a cursor.
    pub discarded_tail: usize,
}

// Same shape as [`RecordLine`], so the same reason: one line at a time, built
// and dropped inside `load_session`.
#[allow(clippy::large_enum_variant)]
#[derive(Deserialize)]
#[serde(tag = "t")]
enum ReadLine {
    #[serde(rename = "header")]
    Header {
        v: u32,
        id: MakiId,
        model: String,
        cwd: String,
        created_at: u64,
    },
    #[serde(rename = "msg")]
    Msg { d: Value },
    #[serde(rename = "out")]
    Out { id: String, d: Value },
    #[serde(rename = "sub_msg")]
    SubMsg { sub: String, d: Value },
    #[serde(rename = "frame")]
    Frame { d: Value },
    #[serde(rename = "meta")]
    Meta {
        title: String,
        token_usage: StoredTokenUsage,
        updated_at: u64,
        #[serde(default)]
        subagents: Vec<StoredSubagent>,
        #[serde(default)]
        usage_by_model: HashMap<String, StoredTokenUsage>,
        #[serde(flatten)]
        meta: SessionMeta,
    },
}

/// Reads one session file. A file written by a newer build is refused by
/// version rather than half-read, and an unreadable tail is discarded: the log
/// is append-only, so everything before the first bad line is still whole.
pub fn load_session(path: &Path) -> Result<LoadedSession, SessionError> {
    let data = fs::read(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => {
            SessionError::Storage(StorageError::NotFound(path.display().to_string()))
        }
        _ => SessionError::Storage(StorageError::Io(error)),
    })?;
    let display = path.display().to_string();
    let mut header: Option<StoredHeader> = None;
    let mut meta: Option<SessionMetaRecord> = None;
    let mut messages = Vec::new();
    let mut tool_outputs = BTreeMap::new();
    let mut subagent_messages: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut frame = None;
    let mut discarded_tail = 0;

    for line in data.split(|byte| *byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        let Ok(record) = serde_json::from_slice::<ReadLine>(line) else {
            discarded_tail += 1;
            continue;
        };
        if !matches!(record, ReadLine::Header { .. }) && header.is_none() {
            return Err(SessionError::MissingHeader { path: display });
        }
        discarded_tail = 0;
        match record {
            ReadLine::Header {
                v,
                id,
                model,
                cwd,
                created_at,
            } => {
                check_log_format(v)?;
                if let Some(seen) = &header
                    && (seen.v != v || seen.id != id)
                {
                    return Err(SessionError::IdMismatch {
                        log_id: seen.id,
                        given_id: id,
                    });
                }
                header.get_or_insert(StoredHeader {
                    v,
                    id,
                    model,
                    cwd,
                    created_at,
                });
            }
            ReadLine::Msg { d } => messages.push(d),
            ReadLine::Out { id, d } => {
                tool_outputs.insert(id, d);
            }
            ReadLine::SubMsg { sub, d } => subagent_messages.entry(sub).or_default().push(d),
            // Only the last frame matters: it is the prefix the messages were
            // sent under, and a later one replaced it.
            ReadLine::Frame { d } => frame = Some(d),
            ReadLine::Meta {
                title,
                token_usage,
                updated_at,
                subagents,
                usage_by_model,
                meta: session_meta,
            } => {
                meta = Some(SessionMetaRecord {
                    title,
                    token_usage,
                    updated_at,
                    subagents,
                    usage_by_model,
                    meta: session_meta,
                });
            }
        }
    }

    let header = header.ok_or(SessionError::MissingHeader {
        path: path.display().to_string(),
    })?;
    Ok(LoadedSession {
        header,
        meta: meta.unwrap_or_default(),
        messages,
        tool_outputs,
        subagent_messages,
        frame,
        discarded_tail,
    })
}

fn check_log_format(v: u32) -> Result<(), SessionError> {
    if v > LOG_FORMAT_VERSION {
        return Err(SessionError::NewerLogFormat { found: v });
    }
    if v < 2 {
        return Err(SessionError::VersionMismatch {
            found: v,
            expected: LOG_FORMAT_VERSION,
        });
    }
    Ok(())
}

/// Every session file in `dir`, newest first: the picker's list, and the reason
/// the client keeps its own sessions at all (pi's RPC has no session list).
///
/// Headers only — one read per file and no transcript parsing — because a
/// picker that has to parse ten thousand transcripts before it can draw is a
/// picker nobody opens. A file that will not read is skipped rather than
/// reported: one corrupt session must not empty the list.
pub fn scan_sessions(dir: &Path) -> Result<Vec<SessionSummary>, StorageError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(StorageError::Io(error)),
    };
    let mut sessions: Vec<SessionSummary> = entries
        .flatten()
        .filter(|entry| is_jsonl(&entry.path()))
        .filter_map(|entry| summary_of(&entry.path()))
        .collect();
    sessions.sort_unstable_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    Ok(sessions)
}

fn summary_of(path: &Path) -> Option<SessionSummary> {
    let loaded = load_session(path).ok()?;
    Some(SessionSummary {
        id: loaded.header.id,
        title: loaded.meta.title,
        cwd: loaded.header.cwd,
        updated_at: loaded.meta.updated_at,
        host_session: loaded.meta.meta.host_session,
    })
}

/// What a whole-file read adds to a picker row: how many messages the session
/// holds, and the text a search reaches into.
///
/// `pi -r` reads every session file in full for these two facts, and streams a
/// progress line while it fills. A row is drawn from bounded windows instead,
/// and this is the expensive answer, taken off the UI thread afterwards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scanned {
    pub messages: u32,
    /// The conversation's text, lowercased and whitespace-collapsed: a search
    /// compares it with `contains`, so one normalised copy answers both an exact
    /// token and a quoted phrase. Capped at [`TEXT_CAP`].
    pub text: String,
}

/// How much of one session's text is kept for a search. Measured 2026-12-09 over
/// this machine's 527 pi sessions: 6.5 MiB of user and assistant text in all, and
/// the largest single file 13 MiB, so the cap costs nothing real and bounds a
/// store that holds one very long session.
pub const TEXT_CAP: usize = 1024 * 1024;

impl Scanned {
    /// Adds one message's text, up to the cap. Messages are separated by one
    /// space, the same way pi joins them.
    pub fn append(&mut self, text: &str) {
        for word in text.split_whitespace() {
            if !self.text.is_empty() {
                if self.text.len() >= TEXT_CAP {
                    return;
                }
                self.text.push(' ');
            }
            for ch in word.chars().flat_map(char::to_lowercase) {
                if self.text.len() >= TEXT_CAP {
                    return;
                }
                self.text.push(ch);
            }
        }
    }
}

/// Every text block of a message's `content`, joined by a space; `None` when the
/// content holds no text at all (an image-only prompt, a call with no prose).
pub(crate) fn text_of_blocks(content: &Value) -> Option<String> {
    let mut text = String::new();
    match content {
        Value::String(whole) => text.push_str(whole),
        Value::Array(blocks) => {
            for block in blocks {
                let Some(piece) = block.get("text").and_then(Value::as_str) else {
                    continue;
                };
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(piece);
            }
        }
        _ => {}
    }
    (!text.is_empty()).then_some(text)
}

/// The whole-file read of one session this client wrote: its message records
/// counted, their text collected. The envelope is this crate's own (`t`/`d`
/// lines), so the shape it reads is the one [`RecordLine`] writes.
pub fn scanned(path: &Path) -> Option<Scanned> {
    let file = fs::File::open(path).ok()?;
    let mut scanned = Scanned::default();
    for line in std::io::BufRead::lines(std::io::BufReader::new(file)) {
        let Ok(line) = line else { break };
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if record.get("t").and_then(Value::as_str) != Some("msg") {
            continue;
        }
        scanned.messages += 1;
        let Some(message) = record.get("d") else {
            continue;
        };
        let role = message.get("role").and_then(Value::as_str);
        if !matches!(role, Some("user" | "assistant")) {
            continue;
        }
        if let Some(text) = message.get("content").and_then(text_of_blocks) {
            scanned.append(&text);
        }
    }
    Some(scanned)
}

/// Removes everything one session wrote under `dir`: its transcript, and the
/// archives a rewrite parked before dropping turns.
///
/// The lock file stays: [`SessionClaim`]'s last holder removes it, and a delete
/// that unlinked a lock somebody else holds would let a second writer in under
/// the same id. Per-session plugin data is not swept because pi has no plugins;
/// when it grows one, its directory belongs here too.
///
/// A session that was never written reports
/// [`StorageError::NotFound`](crate::StorageError::NotFound), which is the one
/// answer a caller can tell apart from "it is there and I could not remove it".
pub fn remove_session(dir: &Path, id: MakiId) -> Result<(), SessionError> {
    let path = jsonl_path(dir, id);
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(SessionError::Storage(StorageError::NotFound(
                path.display().to_string(),
            )));
        }
        Err(error) => return Err(StorageError::Io(error).into()),
    }
    crate::sync_parent_dir(&path);
    let archive = dir.join(ARCHIVE_DIR).join(id.to_string());
    if let Err(error) = fs::remove_dir_all(&archive)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        warn!(error = %error, session_id = %id, "cannot remove session archives");
    }
    Ok(())
}

/// One session's archived windows, oldest first, for a caller offering the
/// turns a compaction or a rewind dropped.
pub fn archives_of(dir: &Path, id: MakiId) -> Vec<ArchiveWindow> {
    archives_oldest_first(&dir.join(ARCHIVE_DIR).join(id.to_string()))
}

/// The message half of a `msg` line, so a document's `lost_turns` can read the
/// on-disk transcript without knowing the rest of the format. Reads one line at
/// a time into a reused buffer: a growing log is walked once per rewrite, and a
/// `String` per line used to show up next to the write itself.
pub fn on_disk_messages(path: &Path) -> Vec<Value> {
    let Ok(data) = fs::read(path) else {
        return Vec::new();
    };
    data.split(|byte| *byte == b'\n')
        .filter(|line| line.starts_with(MSG_PREFIX))
        .filter_map(|line| serde_json::from_slice::<MsgLine>(line).ok())
        .map(|line| line.d)
        .collect()
}

#[derive(Deserialize)]
struct MsgLine {
    d: Value,
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn the_first_user_text_is_read_from_the_head_and_no_further() {
        let dir = temp_dir();
        let path = dir.join("head.jsonl");
        let mut lines = String::new();
        lines.push_str("{\"t\":\"header\",\"v\":3,\"id\":\"abc\",\"model\":\"m\",\"cwd\":\"/w\",\"created_at\":1}\n");
        lines.push_str("{\"t\":\"msg\",\"d\":{\"role\":\"user\",\"content\":[{\"text\":\"name me\",\"type\":\"text\"}]}}\n");
        fs::write(&path, &lines).unwrap();

        assert_eq!(first_user_text_head(&path, 64 * 1024).as_deref(), Some("name me"));

        // A head that stops inside the header finds nothing rather than guessing.
        assert_eq!(first_user_text_head(&path, 10), None);
        // A file that is not there is not an error.
        assert_eq!(first_user_text_head(&dir.join("absent.jsonl"), 1024), None);
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pi-storage-sessions-{}-{}",
            std::process::id(),
            crate::random_token()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    struct Doc {
        id: MakiId,
        run: (u64, u64),
        messages: Vec<Value>,
        cursor: WriteCursor,
        meta: SessionMetaRecord,
    }

    impl Doc {
        fn new(id: MakiId) -> Self {
            Self {
                id,
                run: (next_epoch(), 0),
                messages: Vec::new(),
                cursor: WriteCursor::default(),
                meta: SessionMetaRecord {
                    title: "test".into(),
                    updated_at: 2,
                    ..SessionMetaRecord::default()
                },
            }
        }
    }

    impl SessionDocument for Doc {
        fn id(&self) -> MakiId {
            self.id
        }

        fn run(&self) -> (u64, u64) {
            self.run
        }

        fn header(&self) -> SessionHeader {
            SessionHeader {
                id: self.id,
                model: "test/model".into(),
                cwd: "/tmp".into(),
                created_at: 1,
            }
        }

        fn meta_record(&self) -> SessionMetaRecord {
            self.meta.clone()
        }

        fn cursor(&self) -> WriteCursor {
            self.cursor.clone()
        }

        fn appended(&self, seen: &WriteCursor) -> Result<Vec<SessionRecord>, SessionError> {
            if self.messages.len() < seen.messages {
                return Err(SessionError::LogDiverged {
                    reason: CURSOR_AHEAD,
                });
            }
            Ok(self.messages[seen.messages..]
                .iter()
                .cloned()
                .map(SessionRecord::Msg)
                .collect())
        }

        fn records(&self) -> Result<Vec<SessionRecord>, SessionError> {
            Ok(self
                .messages
                .iter()
                .cloned()
                .map(SessionRecord::Msg)
                .collect())
        }
    }

    /// A document shaped like the one `pi-agent` implements the trait for: real
    /// messages, tool outputs behind an `Arc`, subagent transcripts and a prefix
    /// frame. The toy [`Doc`] above only ever produces messages; this one
    /// produces every record kind, which is what makes it the proof that
    /// [`SessionDocument`] is implementable from the fields a session already
    /// has — without either crate naming the other's data.
    struct Talking {
        id: MakiId,
        run: (u64, u64),
        messages: Vec<pi_providers::Message>,
        tool_outputs: BTreeMap<String, Arc<Value>>,
        sub_messages: BTreeMap<String, Vec<pi_providers::Message>>,
        frame: Option<Arc<Value>>,
        meta: SessionMetaRecord,
    }

    impl Talking {
        fn new(id: MakiId) -> Self {
            Self {
                id,
                run: (next_epoch(), 0),
                messages: Vec::new(),
                tool_outputs: BTreeMap::new(),
                sub_messages: BTreeMap::new(),
                frame: None,
                meta: SessionMetaRecord {
                    title: "talking".into(),
                    updated_at: 7,
                    ..SessionMetaRecord::default()
                },
            }
        }

        fn say(&mut self, text: &str) {
            self.messages
                .push(pi_providers::Message::user(text.to_string()));
        }
    }

    fn frame_token(frame: &Option<Arc<Value>>) -> Option<String> {
        frame
            .as_ref()
            .map(|value| format!("{:p}", Arc::as_ptr(value)))
    }

    impl SessionDocument for Talking {
        fn id(&self) -> MakiId {
            self.id
        }

        fn run(&self) -> (u64, u64) {
            self.run
        }

        fn header(&self) -> SessionHeader {
            SessionHeader {
                id: self.id,
                model: "test/model".into(),
                cwd: "/tmp".into(),
                created_at: 1,
            }
        }

        fn meta_record(&self) -> SessionMetaRecord {
            self.meta.clone()
        }

        fn cursor(&self) -> WriteCursor {
            WriteCursor {
                messages: self.messages.len(),
                tool_ids: self.tool_outputs.keys().cloned().collect(),
                sub_messages: self
                    .sub_messages
                    .iter()
                    .map(|(sub, messages)| (sub.clone(), messages.len()))
                    .collect(),
                frame: frame_token(&self.frame),
            }
        }

        fn appended(&self, seen: &WriteCursor) -> Result<Vec<SessionRecord>, SessionError> {
            if self.messages.len() < seen.messages {
                return Err(SessionError::LogDiverged {
                    reason: CURSOR_AHEAD,
                });
            }
            if self.frame.is_none() && seen.frame.is_some() {
                return Err(SessionError::LogDiverged {
                    reason: FRAME_DROPPED,
                });
            }
            let mut records = Vec::new();
            for message in &self.messages[seen.messages..] {
                records.push(SessionRecord::Msg(
                    serde_json::to_value(message).map_err(StorageError::from)?,
                ));
            }
            for (id, output) in &self.tool_outputs {
                if !seen.tool_ids.contains(id) {
                    records.push(SessionRecord::ToolOutput {
                        id: id.clone(),
                        d: (**output).clone(),
                    });
                }
            }
            for (sub, messages) in &self.sub_messages {
                let saved = seen.sub_messages.get(sub).copied().unwrap_or(0);
                for message in &messages[saved..] {
                    records.push(SessionRecord::SubMsg {
                        sub: sub.clone(),
                        d: serde_json::to_value(message).map_err(StorageError::from)?,
                    });
                }
            }
            if self.cursor().frame != seen.frame
                && let Some(frame) = &self.frame
            {
                records.push(SessionRecord::Frame((**frame).clone()));
            }
            Ok(records)
        }

        fn records(&self) -> Result<Vec<SessionRecord>, SessionError> {
            self.appended(&WriteCursor::default())
        }

        fn lost_turns(&self, on_disk: &Path) -> bool {
            let disk = on_disk_messages(on_disk);
            let head = self
                .messages
                .first()
                .map(|message| serde_json::to_value(message).unwrap());
            disk.len() > self.messages.len() || disk.first() != head.as_ref()
        }

        fn sealed(&self) -> (SealedBy, u64) {
            (SealedBy::Rewind, self.meta.updated_at)
        }
    }

    #[test]
    fn every_record_kind_round_trips_through_the_log() {
        let dir = temp_dir();
        let sessions = dir.join(SESSIONS_DIR);
        let claim = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let mut doc = Talking::new(claim.id());
        doc.say("first");
        claim.persist(&doc).unwrap();

        doc.say("second");
        doc.tool_outputs
            .insert("call-1".into(), Arc::new(Value::from("output")));
        doc.sub_messages.insert(
            "task-1".into(),
            vec![pi_providers::Message::user("sub".into())],
        );
        doc.frame = Some(Arc::new(Value::from("prefix")));
        claim.persist(&doc).unwrap();

        let loaded = load_session(&jsonl_path(&sessions, claim.id())).unwrap();
        assert_eq!(loaded.messages.len(), 2);
        assert_eq!(loaded.tool_outputs.len(), 1);
        assert_eq!(loaded.subagent_messages["task-1"].len(), 1);
        assert_eq!(loaded.frame, Some(Value::from("prefix")));
        assert_eq!(loaded.discarded_tail, 0);
        assert_eq!(loaded.meta.title, "talking");
    }

    #[test]
    fn a_rewrite_that_drops_turns_parks_the_log_in_the_archive() {
        let dir = temp_dir();
        let sessions = dir.join(SESSIONS_DIR);
        let claim = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let mut doc = Talking::new(claim.id());
        doc.say("kept");
        doc.say("dropped");
        claim.persist(&doc).unwrap();

        // A rewind: the second turn is gone and the run is new, which is how a
        // document tells the log that its cursor no longer describes the file.
        doc.messages.truncate(1);
        doc.run = (next_epoch(), 0);
        claim.persist(&doc).unwrap();

        let archives = archives_of(&sessions, claim.id());
        assert_eq!(archives.len(), 1, "the dropped turn must not be lost");
        assert_eq!(archives[0].sealed_by, SealedBy::Rewind);
        assert_eq!(
            load_session(&jsonl_path(&sessions, claim.id()))
                .unwrap()
                .messages
                .len(),
            1
        );
    }

    #[test]
    fn a_claim_appends_only_the_new_messages() {
        let dir = temp_dir();
        let claim = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let mut doc = Doc::new(claim.id());
        doc.messages.push(Value::from("one"));
        doc.cursor.messages = 1;
        claim.persist(&doc).unwrap();

        doc.messages.push(Value::from("two"));
        doc.cursor.messages = 2;
        claim.persist(&doc).unwrap();

        let path = jsonl_path(&dir.join(SESSIONS_DIR), claim.id());
        let data = fs::read_to_string(&path).unwrap();
        assert_eq!(data.matches("\"t\":\"msg\"").count(), 2);
        assert_eq!(on_disk_messages(&path).len(), 2);
    }

    #[test]
    fn a_new_run_rewrites_instead_of_appending() {
        let dir = temp_dir();
        let claim = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let mut doc = Doc::new(claim.id());
        doc.messages.push(Value::from("one"));
        doc.cursor.messages = 1;
        let mut log = SessionLog::rewrite(&dir, &claim, &doc).unwrap();

        doc.run = (next_epoch(), 0);
        let error = log
            .append(&claim, &doc)
            .expect_err("a voided cursor must not append");
        assert!(
            matches!(error, SessionError::LogDiverged { .. }),
            "got: {error}"
        );
    }

    #[test]
    fn deleting_a_session_takes_its_transcript_and_reports_a_second_delete() {
        let dir = temp_dir();
        let sessions = dir.join(SESSIONS_DIR);
        let claim = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let mut doc = Doc::new(claim.id());
        doc.messages.push(Value::from("one"));
        doc.cursor.messages = 1;
        claim.persist(&doc).unwrap();
        assert!(jsonl_path(&sessions, claim.id()).exists());

        remove_session(&sessions, claim.id()).unwrap();
        assert!(!jsonl_path(&sessions, claim.id()).exists());
        let error = remove_session(&sessions, claim.id())
            .expect_err("a second delete has nothing to remove");
        assert!(error.is_not_found(), "got: {error}");
    }

    #[test]
    fn a_shared_handle_writes_like_the_value() {
        let dir = temp_dir();
        let claim = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let mut doc = Doc::new(claim.id());
        doc.messages.push(Value::from("one"));
        doc.cursor.messages = 1;
        let shared = Arc::new(doc);
        claim.persist(&shared).unwrap();
        assert_eq!(
            load_session(&jsonl_path(&dir.join(SESSIONS_DIR), claim.id()))
                .unwrap()
                .messages
                .len(),
            1
        );
    }

    #[test]
    fn a_claim_on_another_session_cannot_write() {
        let dir = temp_dir();
        let claim = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let other = Doc::new(MakiId::generate());
        let error = claim
            .persist(&other)
            .expect_err("a claim writes only its own id");
        assert!(
            matches!(error, SessionError::ClaimMismatch { .. }),
            "got: {error}"
        );
    }

    #[test]
    fn a_second_claim_reports_the_session_busy() {
        let dir = temp_dir();
        let first = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let error = SessionClaim::acquire_in(first.id(), &dir.join(SESSIONS_DIR))
            .expect_err("a held session must not be claimed twice");
        assert!(error.is_busy(), "got: {error}");
        assert!(SessionClaim::is_held(
            first.id(),
            &StateDir::from_path(dir.clone())
        ));
    }

    #[test]
    fn what_the_log_wrote_loads_back_whole() {
        let dir = temp_dir();
        let claim = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let mut doc = Doc::new(claim.id());
        doc.messages.push(Value::from("one"));
        doc.messages.push(Value::from("two"));
        doc.cursor.messages = 2;
        claim.persist(&doc).unwrap();

        let path = jsonl_path(&dir.join(SESSIONS_DIR), claim.id());
        let loaded = load_session(&path).unwrap();
        assert_eq!(loaded.header.id, claim.id());
        assert_eq!(loaded.header.model, "test/model");
        assert_eq!(loaded.header.cwd, "/tmp");
        assert_eq!(loaded.meta.title, "test");
        assert_eq!(loaded.messages, doc.messages);
        assert_eq!(loaded.discarded_tail, 0);
    }

    #[test]
    fn a_partial_trailing_record_is_discarded_not_fatal() {
        let dir = temp_dir();
        let claim = SessionClaim::fresh(&StateDir::from_path(dir.clone()));
        let mut doc = Doc::new(claim.id());
        doc.messages.push(Value::from("one"));
        doc.cursor.messages = 1;
        claim.persist(&doc).unwrap();

        let path = jsonl_path(&dir.join(SESSIONS_DIR), claim.id());
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{\"t\":\"msg\",\"d\":\"twi").unwrap();

        let loaded = load_session(&path).unwrap();
        assert_eq!(loaded.messages.len(), 1);
        assert_eq!(loaded.discarded_tail, 1);
    }

    #[test]
    fn a_newer_log_format_is_refused_by_version() {
        let dir = temp_dir();
        let id = MakiId::generate();
        let path = jsonl_path(&dir, id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            &path,
            format!(
                "{{\"t\":\"header\",\"v\":{},\"id\":\"{id}\",\"model\":\"m\",\"cwd\":\"/\",\"created_at\":1}}\n",
                LOG_FORMAT_VERSION + 1
            ),
        )
        .unwrap();
        let error = load_session(&path).expect_err("a newer format must not be read");
        assert!(
            matches!(error, SessionError::NewerLogFormat { .. }),
            "got: {error}"
        );
    }

    #[test]
    fn the_picker_lists_what_the_logs_wrote() {
        let dir = temp_dir();
        let state = StateDir::from_path(dir.clone());
        let first = SessionClaim::fresh(&state);
        let mut doc = Doc::new(first.id());
        doc.messages.push(Value::from("one"));
        doc.cursor.messages = 1;
        first.persist(&doc).unwrap();

        let second = SessionClaim::fresh(&state);
        let mut later = Doc::new(second.id());
        let mut meta = later.meta_record();
        meta.title = "later".into();
        later.meta = meta;
        second.persist(&later).unwrap();

        let sessions = scan_sessions(&dir.join(SESSIONS_DIR)).unwrap();
        assert_eq!(sessions.len(), 2);
        assert!(
            sessions
                .iter()
                .any(|s| s.id == first.id() && s.title == "test")
        );
        assert!(
            sessions
                .iter()
                .any(|s| s.id == second.id() && s.title == "later")
        );
        assert!(scan_sessions(&dir.join("nowhere")).unwrap().is_empty());
    }

    #[test]
    fn thinking_round_trips_through_its_setting_string() {
        for thinking in [
            StoredThinking::Off,
            StoredThinking::Adaptive,
            StoredThinking::Effort {
                level: Effort::High,
            },
            StoredThinking::Budget { tokens: 8192 },
        ] {
            assert_eq!(
                StoredThinking::parse_setting(&thinking.to_string()).unwrap(),
                thinking
            );
        }
        assert!(StoredThinking::parse_setting("turbo").is_err());
        assert!(StoredThinking::parse_setting("0").is_err());
    }

    #[test]
    fn a_title_is_one_line_and_short() {
        assert_eq!(normalize_title("a\nb\x1b]52;;x"), "a b ]52;;x");
        let long = title_from(Some(&"word ".repeat(40)));
        assert!(long.ends_with('…'), "{long}");
        assert!(long.len() <= MAX_TITLE_LEN + '…'.len_utf8());
    }
}
