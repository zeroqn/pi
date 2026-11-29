//! The client's own session store: the document this client writes, the header
//! it publishes for one, and the transcript a resumed tab starts from.
//!
//! Carried from `maki-agent/src/session.rs` at maki `cdef2f59` (MIT,
//! (c) Tony Solomonik), and from `maki-storage::sessions::Session<M, U, T>`,
//! which is the type and the mutators. What changed is who owns the file: the
//! claim, the record envelopes, the cursors, the divergence rules and the
//! archive are `pi-storage`'s, so [`StoredSession`] is a document and implements
//! [`SessionDocument`] instead of being serialized whole. The on-disk format,
//! the picker's view of it and the refusal to store a session with no
//! transcript are maki's, and the trait impl is what keeps the file this client
//! writes the file the picker reads.
//!
//! What stayed is the vocabulary a tab needs: [`StoredSession`], [`StoreError`],
//! [`save_new`], [`SessionHeader`] and [`Resumed`].
//!
//! What went with maki's agent loop:
//!
//! - `SessionTrack` and `SessionTurn`, the guard that wrote a transcript back
//!   when a turn dropped, along with the `SessionStore` header publisher and
//!   `store_new`. In the fork the tab owns the session and persists it through
//!   its own storage writer, so a turn that writes on drop would be a second
//!   writer of the same file.
//! - [`Resumed`]'s prompt-cache `frame` (`Arc<StoredFrame>`, the prefix the last
//!   request was sent under so the next one extends the cache) and the stored
//!   session it carried. pi's host holds the provider conversation, so a client
//!   resuming a transcript hands over the id, the messages and the measured
//!   size, and nothing else.
//! - `HistorySnapshot`, `set_history` and `checkpoint`. In maki a producer ran
//!   beside the session and each frame handed its snapshot over; in the fork the
//!   tab *is* the producer, so it appends to the session it owns. `checkpoint`
//!   is the one piece a fork still wants and cannot have here: it took
//!   `Option<&HistorySnapshot<M>>`, and `HistorySnapshot` is not this crate's yet.
//!   [`StoredSession::set_meta`] and [`StoredSession::set_token_usage`] are the
//!   two seams it would have used, published so the crate that grows the
//!   snapshot does not also have to reach back into this file.
//! - `Session`'s `Serialize`/`Deserialize`, `version` and the JSONL reader and
//!   writer. The file belongs to `pi-storage`, down to the record tags, so a
//!   serde document here would be a second, silently diverging spelling of it.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use pi_providers::{Message, TokenUsage};
use pi_storage::StateDir;
use pi_storage::StorageError;
use pi_storage::id::{MakiId, SessionRef};
use pi_storage::now_epoch;
use pi_storage::plans::new_plan_path;
use pi_storage::sessions::{
    CURSOR_AHEAD, FRAME_DROPPED, LoadedSession, SESSIONS_DIR, SealedBy, SessionClaim,
    SessionDocument, SessionError, SessionHeader as StoredSessionHeader, SessionMeta,
    SessionMetaRecord, SessionRecord, StoredMode, StoredSubagent, StoredThinking, StoredTokenUsage,
    WriteCursor, jsonl_path, load_session, next_epoch, normalize_title, on_disk_messages,
    remove_session, title_from,
};
use serde_json::Value;

use crate::ToolOutput;

pub const NOTHING_TO_STORE: &str = "session has no messages, nothing to store";

/// One prefix the messages were sent under, as pi's wire spelled it.
///
/// Opaque to this crate: nothing here reads inside a frame, it only has to hand
/// the same prefix back so the next request extends the provider's cache. maki
/// had a struct here because its own agent built the request; pi's host builds
/// it, so what the client holds is the JSON it was given.
pub type StoredFrame = Value;

/// Tags one prefix frame for the log's cursor, which needs a token that answers
/// "the same frame as last time?" in one comparison.
///
/// A pointer would do, and a freed one can be handed straight back to the next
/// allocation, which would let a *different* frame claim the tag the log already
/// holds and cost it the record that replaces the prefix. A counter cannot.
static FRAME_TAGS: AtomicU64 = AtomicU64::new(1);

fn next_frame_tag() -> String {
    format!("frame-{}", FRAME_TAGS.fetch_add(1, Ordering::Relaxed))
}

#[derive(Debug)]
pub enum StoreError {
    Empty,
    Session(SessionError),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str(NOTHING_TO_STORE),
            Self::Session(err) => fmt::Display::fmt(err, f),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Empty => None,
            Self::Session(err) => Some(err),
        }
    }
}

impl From<SessionError> for StoreError {
    fn from(err: SessionError) -> Self {
        Self::Session(err)
    }
}

/// The one spelling of a persisted session. It cannot live in pi-storage:
/// [`ToolOutput`] is ours, and pi-storage must not depend on us.
///
/// The collections are private so every change goes through a mutator that
/// classifies itself: `touch` says "this needs writing", `rewrite` says "append
/// cursors into the log are void". The rest stays public because the trailing
/// meta record is rewritten in full on every append and holds no cursor to
/// spoil — except `cwd` and `model`, which live in the *header* record, which
/// only a rewrite writes, so they change through their setters.
///
/// maki's session was also its own file format; this one is not. Everything a
/// reader needs comes back through [`pi_storage::sessions::load_session`], and
/// everything a writer needs goes back out through [`SessionDocument`], which is
/// why no field here is serialized.
#[derive(Debug, Clone)]
pub struct StoredSession {
    pub id: MakiId,
    pub title: String,
    pub cwd: String,
    pub model: String,
    messages: Arc<Vec<Message>>,
    pub token_usage: TokenUsage,
    tool_outputs: HashMap<String, Arc<ToolOutput>>,
    subagent_messages: HashMap<String, Arc<Vec<Message>>>,
    subagents: Vec<StoredSubagent>,
    usage_by_model: HashMap<String, StoredTokenUsage>,
    /// The part the tab mirrors from its own live state: mode, plan, draft,
    /// queue, thinking. Handed over whole through [`Self::set_meta`], never
    /// written field by field, so a checkpoint cannot save a half-swept meta.
    pub meta: SessionMeta,
    /// The prefix the messages were sent under. They are only valid together,
    /// so the frame travels with them.
    frame: Option<Arc<StoredFrame>>,
    /// The tag [`Self::cursor`] reports for `frame`, minted whenever the frame
    /// changes. Not derived from the pointer, see [`FRAME_TAGS`].
    frame_tag: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    /// Bumped by every mutation, so a checkpoint knows if there is anything to
    /// write.
    revision: u64,
    /// Bumped by every mutation except the meta, so a checkpoint can tell a tool
    /// result, which has to reach disk now, from a keystroke in the draft, which
    /// can wait for the keystrokes behind it.
    content_revision: u64,
    /// The append-only run `messages` belongs to, minted fresh by every rewrite
    /// of them or of another collection. Once it changes, every append cursor
    /// into the log is void.
    epoch: u64,
    /// Bumped when this session rewrites a collection in place. Kept apart from
    /// `epoch` so a mutator can mint one without the other, and so the pair
    /// (not one counter) is what decides cursor validity.
    rewrites: u64,
    /// Why the next rewrite that drops turns would park the log. Set by the
    /// mutator that dropped them and read when the archive is written.
    sealed_by: SealedBy,
}

impl StoredSession {
    pub fn new(model: &str, cwd: &str) -> Self {
        let now = now_epoch();
        Self {
            id: MakiId::generate(),
            title: title_from(None),
            cwd: cwd.into(),
            model: model.into(),
            messages: Arc::default(),
            token_usage: TokenUsage::default(),
            tool_outputs: HashMap::new(),
            subagent_messages: HashMap::new(),
            subagents: Vec::new(),
            usage_by_model: HashMap::new(),
            meta: SessionMeta {
                mode: Some(StoredMode::Build),
                ..SessionMeta::default()
            },
            frame: None,
            frame_tag: None,
            created_at: now,
            updated_at: now,
            revision: 0,
            content_revision: 0,
            epoch: next_epoch(),
            rewrites: 0,
            sealed_by: SealedBy::Unknown,
        }
    }

    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    /// The transcript itself rather than a copy, for a reader that keeps it past
    /// the borrow.
    pub fn shared_messages(&self) -> &Arc<Vec<Message>> {
        &self.messages
    }

    pub fn take_messages(self) -> Vec<Message> {
        Arc::unwrap_or_clone(self.messages)
    }

    /// Takes the transcript and leaves the session empty. For a caller that runs
    /// on the messages and later writes back into the session, which would
    /// otherwise have to copy every message to hold both.
    pub fn drain_messages(&mut self) -> Vec<Message> {
        Arc::unwrap_or_clone(std::mem::take(&mut self.messages))
    }

    pub fn tool_outputs(&self) -> &HashMap<String, Arc<ToolOutput>> {
        &self.tool_outputs
    }

    pub fn subagent_messages(&self) -> &HashMap<String, Arc<Vec<Message>>> {
        &self.subagent_messages
    }

    pub fn subagents(&self) -> &[StoredSubagent] {
        &self.subagents
    }

    pub fn frame(&self) -> Option<&Arc<StoredFrame>> {
        self.frame.as_ref()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn content_revision(&self) -> u64 {
        self.content_revision
    }

    fn touch(&mut self) {
        self.content_revision += 1;
        self.touch_soft();
    }

    /// Only UI state moved, so the write can wait for company. Everything a
    /// crash would lose for good goes through `touch`, which is the default a
    /// new mutator gets by not thinking about it.
    fn touch_soft(&mut self) {
        self.updated_at = now_epoch();
        self.revision += 1;
    }

    /// Every append cursor into the log is void from here on.
    fn rewrite(&mut self) {
        self.rewrites += 1;
        self.touch();
    }

    /// [`Self::rewrite`] for local changes to `messages`: they also leave the
    /// run the log last saw, so the epoch is minted fresh.
    fn rewrite_messages(&mut self) {
        self.epoch = next_epoch();
        self.rewrite();
    }

    /// This transcript as a session of its own, under a new id and in the
    /// directory the forking tab works in, so the picker offers the fork and the
    /// original keeps its own place.
    ///
    /// Everything the transcript needs to render travels along, tool outputs and
    /// subagent histories included. Spending does not: the fork is billed for the
    /// turns it runs, and counting the original's again would bill them twice.
    /// Queued prompts stay behind, or both tabs would run them, and the plan is
    /// copied into a file of its own, or planning in one would overwrite the
    /// other's.
    pub fn fork(mut self, id: MakiId, cwd: &str, dir: &StateDir) -> Result<Self, StorageError> {
        self.meta.queued_messages.clear();
        if let Some(plan_path) = &mut self.meta.plan_path {
            let own_path = new_plan_path(dir)?;
            // A plan-mode session that has not written its plan yet has no file.
            if let Err(e) = fs::copy(&*plan_path, &own_path)
                && e.kind() != ErrorKind::NotFound
            {
                return Err(e.into());
            }
            *plan_path = own_path.to_string_lossy().into_owned();
        }
        self.id = id;
        self.cwd = cwd.into();
        self.token_usage = TokenUsage::default();
        self.usage_by_model.clear();
        self.created_at = now_epoch();
        self.rewrite_messages();
        Ok(self)
    }

    pub fn push_message(&mut self, msg: Message) {
        Arc::make_mut(&mut self.messages).push(msg);
        self.touch();
    }

    /// A change under an existing id is not expressible as an append, so it
    /// voids the cursors; a new id is a pure append.
    pub fn insert_tool_output(&mut self, id: String, output: Arc<ToolOutput>) {
        if self.tool_outputs.insert(id, output).is_some() {
            self.rewrite();
        } else {
            self.touch();
        }
    }

    pub fn replace_messages(&mut self, messages: Vec<Message>) {
        if drops_messages(&self.messages, &messages) {
            self.sealed_by = SealedBy::Compaction;
        }
        self.messages = Arc::new(messages);
        self.rewrite_messages();
    }

    pub fn truncate_messages(&mut self, len: usize) {
        if len >= self.messages.len() {
            return;
        }
        Arc::make_mut(&mut self.messages).truncate(len);
        self.sealed_by = SealedBy::Rewind;
        self.rewrite_messages();
    }

    /// A transcript that only grew is appended like the main log: a task hands
    /// its whole history over after every prompt, so without this each prompt
    /// would rewrite the session file. Anything else (a subagent that compacted,
    /// a rewritten turn) starts the file over, and a replacement drops the
    /// outputs only the replaced copy used, the way a compaction of the main log
    /// drops the state of its dropped turns.
    pub fn set_subagent_messages(
        &mut self,
        id: String,
        msgs: Vec<Message>,
        tool_ids: impl Fn(&Message) -> Vec<String>,
    ) {
        let grew = match self.subagent_messages.get(&id) {
            Some(old) if msgs.starts_with(old) => {
                if msgs.len() == old.len() {
                    return;
                }
                true
            }
            Some(old) => {
                // A subagent that compacted leaves its internal tool ids behind,
                // and nothing else ever reads a replaced transcript, so their
                // outputs go now and not into every later archive.
                let stale = Self::lost_ids(old, &msgs, &tool_ids);
                self.tool_outputs.retain(|id, _| !stale.contains(id));
                false
            }
            None => true,
        };
        self.subagent_messages.insert(id, Arc::new(msgs));
        if grew { self.touch() } else { self.rewrite() }
    }

    /// An append cannot take a transcript back out of the log, so this is a
    /// rewrite. The subagent's tool outputs live in the shared map and are most
    /// of its weight, so they go too.
    pub fn remove_subagent(&mut self, id: &str, tool_ids: impl Fn(&Message) -> Vec<String>) {
        let removed = self.subagent_messages.remove(id);
        if let Some(msgs) = &removed {
            let stale: HashSet<String> = msgs.iter().flat_map(&tool_ids).collect();
            self.tool_outputs
                .retain(|tool_id, _| !stale.contains(tool_id));
        }
        let len = self.subagents.len();
        self.subagents.retain(|sa| sa.tool_use_id != id);
        if removed.is_some() || self.subagents.len() != len {
            self.rewrite();
        }
    }

    pub fn set_subagents(&mut self, subagents: Vec<StoredSubagent>) {
        if self.subagents == subagents {
            return;
        }
        self.subagents = subagents;
        self.touch();
    }

    /// After `messages` loses turns (rewind), state keyed by tool_use_id can
    /// point at calls that no longer exist. On restore that shows up as ghost
    /// subagent tabs and leaked tool outputs, and every later rewrite and
    /// archive would carry them again, so this drops everything not reachable
    /// from `messages`.
    ///
    /// A plugin task is never reachable from them: its plugin runs it beside the
    /// chat, so a rewind leaves it alone. If another field keyed by tool_use_id
    /// is added, prune it here too.
    pub fn prune_orphans(&mut self, tool_ids: impl Fn(&Message) -> Vec<String>) {
        let mut kept: HashSet<String> = self.messages.iter().flat_map(&tool_ids).collect();
        kept.extend(
            self.subagents
                .iter()
                .filter(|sa| sa.plugin.is_some())
                .map(|sa| sa.tool_use_id.clone()),
        );
        self.subagent_messages.retain(|id, _| kept.contains(id));
        self.subagents.retain(|sa| kept.contains(&sa.tool_use_id));

        let live: HashSet<String> = self
            .subagent_messages
            .values()
            .flat_map(|msgs| msgs.iter())
            .flat_map(&tool_ids)
            .chain(kept)
            .collect();
        self.tool_outputs.retain(|id, _| live.contains(id));
        self.rewrite();
    }

    pub fn usage_by_model(&self) -> &HashMap<String, StoredTokenUsage> {
        &self.usage_by_model
    }

    /// For settling costs on load; every other write goes through
    /// [`Self::add_model_usage`].
    pub fn usage_by_model_mut(&mut self) -> &mut HashMap<String, StoredTokenUsage> {
        self.touch();
        &mut self.usage_by_model
    }

    pub fn add_model_usage(&mut self, model: &str, usage: StoredTokenUsage) {
        *self.usage_by_model.entry(model.to_owned()).or_default() += usage;
        self.touch();
    }

    /// For owners that write whole frames instead of mirroring a stream: a new
    /// prefix replaces the old one, so this is an append, not a rewrite.
    pub fn set_frame(&mut self, frame: Option<Arc<StoredFrame>>) {
        if self.frame == frame {
            return;
        }
        self.frame_tag = frame.as_ref().map(|_| next_frame_tag());
        self.frame = frame;
        self.touch();
    }

    pub fn set_title(&mut self, title: String) {
        if self.title == title {
            return;
        }
        self.title = title;
        self.touch();
    }

    /// Header field: appends never rewrite the header, so the change voids the
    /// cursors to force a full rewrite.
    pub fn set_cwd(&mut self, cwd: String) {
        if self.cwd == cwd {
            return;
        }
        self.cwd = cwd;
        self.rewrite();
    }

    /// Header field, see [`Self::set_cwd`].
    pub fn set_model(&mut self, model: String) {
        if self.model == model {
            return;
        }
        self.model = model;
        self.rewrite();
    }

    /// The tab's mirrored state, handed over whole on every checkpoint. Soft:
    /// a draft or a queue costs a meta record, not a transcript, so a caller may
    /// let the keystrokes behind it arrive first.
    pub fn set_meta(&mut self, meta: SessionMeta) {
        if self.meta == meta {
            return;
        }
        self.meta = meta;
        self.touch_soft();
    }

    pub fn set_token_usage(&mut self, usage: TokenUsage) {
        if self.token_usage == usage {
            return;
        }
        self.token_usage = usage;
        self.touch();
    }

    /// `typed` stands in for the first message's text, which may hold a layer's
    /// rewrite of what the user typed. The default title is spelled by storage
    /// (it is what [`title_from`] answers with no text), so a fork and a loaded
    /// session agree on which titles are still up for grabs.
    pub fn update_title_if_default(&mut self, typed: Option<&str>) {
        if self.title != title_from(None) {
            return;
        }
        let title = title_from(typed.or_else(|| self.messages.iter().find_map(Message::user_text)));
        self.set_title(title);
    }

    /// Writes the session under `claim`, the cheapest sound way: an append while
    /// the claim's cursor still describes the file, a full rewrite otherwise.
    ///
    /// `dir` is maki's second argument and stays for its call shape; the write
    /// goes where the claim was taken, because storage keeps that path on the
    /// claim so a save and an append cannot disagree about which file they mean.
    pub fn save(&mut self, claim: &SessionClaim, _dir: &StateDir) -> Result<(), SessionError> {
        self.updated_at = now_epoch();
        claim.persist(self)
    }

    pub fn load(id: MakiId, dir: &StateDir) -> Result<Self, SessionError> {
        let sessions = dir.ensure_subdir(SESSIONS_DIR)?;
        let loaded = load_session(&jsonl_path(&sessions, id))?;
        Self::of_loaded(id, loaded)
    }

    /// Reads a session under a claim this process already holds. Storage's
    /// `SessionClaim` is what makes the read safe, and taking one again would
    /// conflict with ourselves, so the claim is only asked for its id.
    pub fn load_claimed(claim: &SessionClaim, dir: &StateDir) -> Result<Self, SessionError> {
        Self::load(claim.id(), dir)
    }

    /// Reads a session this process means to write, lock first. Reading first
    /// leaves a window for someone to replace the transcript before the claim, and
    /// it also means a conflict shows up before the user has typed anything.
    pub fn claim_and_load(
        id: MakiId,
        dir: &StateDir,
    ) -> Result<(Self, SessionClaim), SessionError> {
        let claim = SessionClaim::acquire(id, dir)?;
        let session = Self::load_claimed(&claim, dir)?;
        Ok((session, claim))
    }

    /// Removes the transcript and the archives a rewrite parked beside it.
    ///
    /// Held the way [`Self::save`] holds its `dir`: what is removed is what the
    /// claim points at, so a delete cannot miss a file a save wrote.
    pub fn delete(claim: &SessionClaim, _dir: &StateDir) -> Result<(), SessionError> {
        remove_session(claim.dir(), claim.id())
    }

    /// A session read back through the log's pieces. The id is the caller's
    /// question, so a log that answers with another one is a mismatch and not a
    /// rename.
    fn of_loaded(id: MakiId, loaded: LoadedSession) -> Result<Self, SessionError> {
        if loaded.header.id != id {
            return Err(SessionError::IdMismatch {
                log_id: loaded.header.id,
                given_id: id,
            });
        }
        let messages = deserialize_all(loaded.messages)?;
        let tool_outputs = loaded
            .tool_outputs
            .into_iter()
            .map(|(id, value)| Ok((id, Arc::new(from_json(value)?))))
            .collect::<Result<HashMap<_, _>, SessionError>>()?;
        let subagent_messages = loaded
            .subagent_messages
            .into_iter()
            .map(|(sub, values)| Ok((sub, Arc::new(deserialize_all(values)?))))
            .collect::<Result<HashMap<_, _>, SessionError>>()?;
        let frame = loaded.frame.map(Arc::new);
        let meta = loaded.meta;
        Ok(Self {
            id,
            title: normalize_title(&meta.title),
            cwd: loaded.header.cwd,
            model: loaded.header.model,
            messages: Arc::new(messages),
            token_usage: TokenUsage::from(meta.token_usage),
            tool_outputs,
            subagent_messages,
            subagents: meta.subagents,
            usage_by_model: meta.usage_by_model,
            meta: meta.meta,
            frame_tag: frame.as_ref().map(|_| next_frame_tag()),
            frame,
            created_at: loaded.header.created_at,
            updated_at: meta.updated_at,
            revision: 0,
            content_revision: 0,
            epoch: next_epoch(),
            rewrites: 0,
            sealed_by: SealedBy::Unknown,
        })
    }

    /// The tool ids `new` loses against `old`.
    fn lost_ids(
        old: &[Message],
        new: &[Message],
        tool_ids: &impl Fn(&Message) -> Vec<String>,
    ) -> HashSet<String> {
        let kept: HashSet<String> = new.iter().flat_map(tool_ids).collect();
        old.iter()
            .flat_map(tool_ids)
            .filter(|id| !kept.contains(id))
            .collect()
    }
}

/// The one seam between the transcript and the file: what the log may append,
/// what it may start over with, and which of the two.
///
/// Appending is sound only while the cursor the log holds still describes this
/// session, so every mutator classifies itself: one that appends to a collection
/// leaves the cursor valid, one that replaces a collection in place voids it by
/// bumping the run's rewrite count. The log then rewrites the file instead of
/// appending, which is the only sound answer to "the turns you have are not the
/// turns I have".
impl SessionDocument for StoredSession {
    fn id(&self) -> MakiId {
        self.id
    }

    fn run(&self) -> (u64, u64) {
        (self.epoch, self.rewrites)
    }

    fn header(&self) -> StoredSessionHeader {
        StoredSessionHeader {
            id: self.id,
            model: self.model.clone(),
            cwd: self.cwd.clone(),
            created_at: self.created_at,
        }
    }

    fn meta_record(&self) -> SessionMetaRecord {
        SessionMetaRecord {
            title: self.title.clone(),
            token_usage: StoredTokenUsage::from(self.token_usage),
            updated_at: self.updated_at,
            subagents: self.subagents.clone(),
            usage_by_model: self.usage_by_model.clone(),
            meta: self.meta.clone(),
        }
    }

    fn cursor(&self) -> WriteCursor {
        WriteCursor {
            messages: self.messages.len(),
            tool_ids: self.tool_outputs.keys().cloned().collect(),
            sub_messages: self
                .subagent_messages
                .iter()
                .map(|(sub, messages)| (sub.clone(), messages.len()))
                .collect(),
            frame: self.frame_tag.clone(),
        }
    }

    fn appended(&self, seen: &WriteCursor) -> Result<Vec<SessionRecord>, SessionError> {
        self.require_describable(seen)?;
        let mut records = Vec::new();
        for message in &self.messages[seen.messages..] {
            records.push(SessionRecord::Msg(to_json(message)?));
        }
        for (id, output) in &self.tool_outputs {
            if !seen.tool_ids.contains(id) {
                records.push(SessionRecord::ToolOutput {
                    id: id.clone(),
                    d: to_json(output.as_ref())?,
                });
            }
        }
        for (sub, messages) in &self.subagent_messages {
            let saved = seen.sub_messages.get(sub).copied().unwrap_or(0);
            for message in &messages[saved..] {
                records.push(SessionRecord::SubMsg {
                    sub: sub.clone(),
                    d: to_json(message)?,
                });
            }
        }
        if let Some(tag) = &self.frame_tag
            && seen.frame.as_ref() != Some(tag)
            && let Some(frame) = &self.frame
        {
            records.push(SessionRecord::Frame(to_json(frame.as_ref())?));
        }
        Ok(records)
    }

    fn records(&self) -> Result<Vec<SessionRecord>, SessionError> {
        self.appended(&WriteCursor::default())
    }

    /// A compaction or a rewind drops turns, and writing that out would lose
    /// them, so the log parks the old file in the archive first. Worth an archive
    /// exactly when the log holds turns this session no longer does: more of them,
    /// or a different first one, which is what a rewritten turn looks like from
    /// the file's side.
    fn lost_turns(&self, on_disk: &Path) -> bool {
        let disk = on_disk_messages(on_disk);
        let head = self
            .messages
            .first()
            .and_then(|message| serde_json::to_value(message).ok());
        disk.len() > self.messages.len() || disk.first() != head.as_ref()
    }

    fn sealed(&self) -> (SealedBy, u64) {
        (self.sealed_by, self.updated_at)
    }
}

impl StoredSession {
    /// Whether `seen` can still describe this session, which is the question
    /// behind every [`SessionError::LogDiverged`]: an append may only add, so a
    /// collection the log has more of than this session does — messages, a
    /// subagent's transcript, a tool output that was dropped — has no record that
    /// could put the file back in step, and the log rewrites it instead.
    fn require_describable(&self, seen: &WriteCursor) -> Result<(), SessionError> {
        let ahead = || SessionError::LogDiverged {
            reason: CURSOR_AHEAD,
        };
        if self.messages.len() < seen.messages {
            return Err(ahead());
        }
        if seen
            .tool_ids
            .iter()
            .any(|id| !self.tool_outputs.contains_key(id))
        {
            return Err(ahead());
        }
        let behind = seen.sub_messages.iter().any(|(sub, saved)| {
            self.subagent_messages
                .get(sub)
                .is_none_or(|messages| messages.len() < *saved)
        });
        if behind {
            return Err(ahead());
        }
        if self.frame.is_none() && seen.frame.is_some() {
            return Err(SessionError::LogDiverged {
                reason: FRAME_DROPPED,
            });
        }
        Ok(())
    }
}

/// A transcript that only shrank at the end, or whose beginning changed, lost
/// turns: the log cannot say that with an append.
fn drops_messages(prev: &[Message], next: &[Message]) -> bool {
    next.len() < prev.len() || prev.first().is_some_and(|head| next.first() != Some(head))
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<Value, SessionError> {
    Ok(serde_json::to_value(value).map_err(StorageError::from)?)
}

fn from_json<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, SessionError> {
    Ok(serde_json::from_value(value).map_err(StorageError::from)?)
}

fn deserialize_all<T: serde::de::DeserializeOwned>(
    values: Vec<Value>,
) -> Result<Vec<T>, SessionError> {
    values.into_iter().map(from_json).collect()
}

/// Every new session reaches the disk through here. One with no messages is
/// refused, since the picker and `--continue` would offer it as a dead entry.
/// The check runs on what is about to be written, so a history that repaired
/// down to nothing is caught too.
pub fn save_new(
    mut session: StoredSession,
    claim: &SessionClaim,
    dir: &StateDir,
) -> Result<MakiId, StoreError> {
    if session.messages().is_empty() {
        return Err(StoreError::Empty);
    }
    session.save(claim, dir)?;
    Ok(session.id)
}

/// What a session says about itself besides its transcript: what `export` and
/// anything else reading a tab's settings answers with.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionHeader {
    pub cwd: String,
    /// Empty until a turn picks one.
    pub model: String,
    pub title: String,
    pub mode: Option<StoredMode>,
    pub thinking: Option<StoredThinking>,
    pub fast: bool,
    pub usage: TokenUsage,
    pub context_size: u32,
    pub updated_at: u64,
    /// A turn is running. Nothing here raises it: maki's header publisher went
    /// with its agent loop, and the tab's own status is the truth in this
    /// client, so a header from [`SessionHeader::of`] carries `false`. It stays
    /// in the shape so an export of a session says so explicitly.
    pub working: bool,
}

impl SessionHeader {
    pub fn of(session: &StoredSession) -> Self {
        Self {
            cwd: session.cwd.clone(),
            model: session.model.clone(),
            title: session.title.clone(),
            mode: session.meta.mode,
            thinking: session.meta.thinking,
            fast: session.meta.fast,
            usage: session.token_usage,
            context_size: session.meta.context_size,
            updated_at: session.updated_at,
            working: false,
        }
    }
}

/// A transcript a run starts from. The id comes from the caller, because every
/// entry point resolves one and reports it before the run starts, and a second
/// answer minted here would not be the one the user was told.
pub struct Resumed {
    pub id: SessionRef,
    /// The transcript to run on.
    pub history: Vec<Message>,
    /// The provider's last prompt count for `history`, so a resumed run budgets
    /// from a measurement instead of an estimate.
    pub context_size: u32,
}

impl Resumed {
    /// A session nothing has been stored for yet. Not [`Default`], because
    /// minting an id is a decision, and reaching for it by accident writes a
    /// transcript under an id nobody reported.
    pub fn fresh() -> Self {
        Self::empty(SessionRef::generate())
    }

    /// A run under `id` with nothing read from disk for it.
    pub fn empty(id: SessionRef) -> Self {
        Self {
            id,
            history: Vec::new(),
            context_size: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use pi_storage::sessions::archives_of;

    use crate::TextOutput;

    use super::*;

    const SESSION_ID: &str = "01965087-4c71-7f00-8000-000000000000";
    const CWD: &str = "/project";
    const MODEL_SPEC: &str = "anthropic/claude-test";
    const CONTEXT_SIZE: u32 = 42_000;
    const TITLE: &str = "a titled session";
    const FRAME: &str = "the prefix";
    const MSG_LINE: &str = "\"t\":\"msg\"";
    const META_LINE: &str = "\"t\":\"meta\"";
    const TOOL_OUTPUT: &str = "the result";

    fn session_id() -> MakiId {
        SESSION_ID.parse().expect("a v7 session id")
    }

    /// `tempfile` is not a dependency of this crate, so the store's tests make
    /// their own directory under the system temp dir and remove it on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock reads after the epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "pi-agent-session-{name}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("a temp dir");
            Self(path)
        }

        fn state(&self) -> StateDir {
            StateDir::from_path(self.0.clone())
        }

        fn log(&self, id: MakiId) -> PathBuf {
            jsonl_path(&self.0.join(SESSIONS_DIR), id)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The header is the only thing left of maki's `SessionTrack::open`, which
    /// published it on every turn; what it reads off a session is unchanged.
    #[test]
    fn the_header_reports_what_the_session_says_about_itself() {
        let mut session = StoredSession::new(MODEL_SPEC, CWD);
        session.id = session_id();
        session.meta = SessionMeta {
            context_size: CONTEXT_SIZE,
            ..SessionMeta::default()
        };

        let header = SessionHeader::of(&session);

        assert_eq!(header.cwd, CWD);
        assert_eq!(header.model, MODEL_SPEC);
        assert_eq!(header.context_size, CONTEXT_SIZE);
        assert_eq!(header.usage, TokenUsage::default());
        assert!(!header.working, "a session read from disk is not running");
    }

    /// A resumed run with nothing read for it is the shell a respawn or a fresh
    /// tab fills in: the id it reported, no messages, no measurement.
    #[test]
    fn an_empty_resume_names_its_id_and_holds_nothing() {
        let id = SessionRef::from(session_id());
        let resumed = Resumed::empty(id.clone());

        assert!(resumed.history.is_empty());
        assert_eq!(resumed.context_size, 0);
        assert_eq!(resumed.id, id);
    }

    #[test]
    fn storing_a_session_with_no_transcript_is_refused() {
        let dir = TempDir::new("empty");
        let storage = dir.state();
        let claim = SessionClaim::fresh(&storage);
        let mut session = StoredSession::new(MODEL_SPEC, CWD);
        session.id = claim.id();
        session.set_title(TITLE.into());

        let error = save_new(session, &claim, &storage).expect_err("nothing to store");

        assert!(matches!(error, StoreError::Empty), "got: {error}");
        assert!(
            !dir.log(claim.id()).exists(),
            "a refused save must not leave a dead session for the picker"
        );
    }

    /// Every record kind this document produces has to come back as the same
    /// transcript, because the picker and `--continue` read it through the log.
    #[test]
    fn what_the_log_wrote_loads_back_whole() {
        let dir = TempDir::new("round-trip");
        let storage = dir.state();
        let claim = SessionClaim::fresh(&storage);
        let mut session = StoredSession::new(MODEL_SPEC, CWD);
        session.id = claim.id();
        session.push_message(Message::user("first".into()));
        session.push_message(Message::user("second".into()));
        session.insert_tool_output(
            "call-1".into(),
            Arc::new(ToolOutput::Plain(TextOutput::from(TOOL_OUTPUT))),
        );
        session.set_subagent_messages(
            "task-1".into(),
            vec![Message::user("inside the task".into())],
            |_| Vec::new(),
        );
        session.set_frame(Some(Arc::new(Value::from(FRAME))));
        session.set_title(TITLE.into());
        session.meta.context_size = CONTEXT_SIZE;
        session
            .save(&claim, &storage)
            .expect("a session with a transcript saves");

        let loaded = StoredSession::load(claim.id(), &storage).expect("what was written loads");

        assert_eq!(loaded.id, claim.id());
        assert_eq!(loaded.messages(), session.messages());
        assert_eq!(loaded.title, TITLE);
        assert_eq!(loaded.cwd, CWD);
        assert_eq!(loaded.model, MODEL_SPEC);
        assert_eq!(loaded.meta.context_size, CONTEXT_SIZE);
        assert_eq!(
            loaded.frame().map(|frame| frame.as_ref()),
            Some(&Value::from(FRAME))
        );
        assert_eq!(loaded.tool_outputs().len(), 1);
        assert_eq!(
            loaded.subagent_messages()["task-1"].as_slice(),
            [Message::user("inside the task".into())]
        );
        assert_eq!(loaded.token_usage, session.token_usage);
        assert_eq!(loaded.updated_at, session.updated_at);
    }

    /// A push is the one mutation an append can follow, which is what keeps a
    /// long conversation from rewriting its whole file on every turn.
    #[test]
    fn a_push_does_not_void_the_append_cursor() {
        let mut session = StoredSession::new(MODEL_SPEC, CWD);
        session.push_message(Message::user("first".into()));
        let run = session.run();
        let cursor = session.cursor();

        session.push_message(Message::user("second".into()));

        assert_eq!(session.run(), run, "an append must leave the run alone");
        assert_eq!(
            session
                .appended(&cursor)
                .expect("a pushed message can be appended")
                .len(),
            1
        );
    }

    /// The second save of the same session appends: two meta lines in the log,
    /// one from the rewrite that started it and one from the append, and both
    /// messages present.
    #[test]
    fn the_second_save_appends_the_new_turn_only() {
        let dir = TempDir::new("append");
        let storage = dir.state();
        let claim = SessionClaim::fresh(&storage);
        let mut session = StoredSession::new(MODEL_SPEC, CWD);
        session.id = claim.id();
        session.push_message(Message::user("first".into()));
        session
            .save(&claim, &storage)
            .expect("the first save rewrites");

        session.push_message(Message::user("second".into()));
        session
            .save(&claim, &storage)
            .expect("the second save appends");

        let data = fs::read_to_string(dir.log(claim.id())).expect("the log is readable");
        assert_eq!(on_disk_messages(&dir.log(claim.id())).len(), 2);
        assert_eq!(data.matches(MSG_LINE).count(), 2, "each turn is one line");
        assert_eq!(
            data.matches(META_LINE).count(),
            2,
            "the append left a meta record"
        );
    }

    /// A rewind drops turns, which no append can say. The cursor cannot describe
    /// the session any more, so the log starts the file over — after parking the
    /// turns it is about to drop.
    #[test]
    fn a_rewind_voids_the_cursor_and_parks_the_dropped_turns() {
        let dir = TempDir::new("rewind");
        let storage = dir.state();
        let claim = SessionClaim::fresh(&storage);
        let mut session = StoredSession::new(MODEL_SPEC, CWD);
        session.id = claim.id();
        session.push_message(Message::user("kept".into()));
        session.push_message(Message::user("dropped".into()));
        session
            .save(&claim, &storage)
            .expect("the first save rewrites");
        let cursor = session.cursor();

        session.truncate_messages(1);

        let error = session
            .appended(&cursor)
            .expect_err("the log holds more turns than the session does");
        assert!(
            matches!(error, SessionError::LogDiverged { reason } if reason == CURSOR_AHEAD),
            "got: {error}"
        );
        session
            .save(&claim, &storage)
            .expect("a rewind still writes");
        let windows = archives_of(&storage.path().join(SESSIONS_DIR), claim.id());
        assert_eq!(windows.len(), 1, "the dropped turn must not be lost");
        assert_eq!(windows[0].sealed_by, SealedBy::Rewind);
        assert_eq!(on_disk_messages(&dir.log(claim.id())).len(), 1);
    }

    /// A frame the log holds and the session does not is the other thing no
    /// append can say: the messages were sent under a prefix that is gone.
    #[test]
    fn a_dropped_frame_diverges_the_log() {
        let mut session = StoredSession::new(MODEL_SPEC, CWD);
        session.push_message(Message::user("first".into()));
        session.set_frame(Some(Arc::new(Value::from(FRAME))));
        let cursor = session.cursor();

        session.set_frame(None);

        let error = session
            .appended(&cursor)
            .expect_err("the log holds a frame the session dropped");
        assert!(
            matches!(error, SessionError::LogDiverged { reason } if reason == FRAME_DROPPED),
            "got: {error}"
        );
    }

    /// A title set only when the session still carries the default one: a
    /// loaded session keeps the name the user gave it.
    #[test]
    fn the_default_title_is_taken_from_the_first_prompt_once() {
        let mut session = StoredSession::new(MODEL_SPEC, CWD);
        session.push_message(Message::user("fix the login bug".into()));

        session.update_title_if_default(None);
        assert_eq!(session.title, "fix the login bug");

        session.update_title_if_default(Some("something else"));
        assert_eq!(
            session.title, "fix the login bug",
            "a titled session keeps its name"
        );
    }

    /// A tool id the log wrote and the session dropped is a record an append
    /// would leave behind for good, so it diverges instead.
    #[test]
    fn a_dropped_tool_output_diverges_the_log() {
        let mut session = StoredSession::new(MODEL_SPEC, CWD);
        session.push_message(Message::user("first".into()));
        session.insert_tool_output(
            "call-1".into(),
            Arc::new(ToolOutput::Plain(TextOutput::from(TOOL_OUTPUT))),
        );
        let cursor = session.cursor();

        // The output belongs to a call no message refers to, so a rewind's prune
        // drops it and the log's record would be left pointing at nothing.
        session.prune_orphans(|_| Vec::new());

        let error = session
            .appended(&cursor)
            .expect_err("the log holds an output the session dropped");
        assert!(
            matches!(error, SessionError::LogDiverged { reason } if reason == CURSOR_AHEAD),
            "got: {error}"
        );
    }
}
