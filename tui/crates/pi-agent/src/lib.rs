//! The agent seam: the transcript/event model the client renders.
//!
//! A pi client does not run an agent. It speaks `pi --mode rpc` to a child process and translates that
//! child's event stream into the vocabulary the carried widget layer already speaks, which is what this
//! crate holds: the events ([`AgentEvent`]), the payloads they carry ([`ToolOutput`], [`ToolStartEvent`],
//! [`ToolDoneEvent`], [`TurnCompleteEvent`]), the transcript-ordering helpers over the client's own
//! `Message` (`display_order`), and the client-side machinery the widgets call directly — cancellation
//! tokens, a kill-on-drop child guard, the command vocabulary, the file index the picker walks, the diff body
//! and the session store.
//!
//! What is deliberately absent, and must not be added back: pi's agent loop (`Agent`, its params, its run
//! context, its ledger), the model-slot/provider registry, MCP handles, the session mailbox and live-session
//! control, tool registries, plugin reach, background parts and live tool buffers, agent-rendered snapshots
//! and subagent histories. Every one of those is maki's own agent; pi's wire feeds none of them, and a client
//! stub for them would be a lie the render side has to keep matching (ticket 03, `the-driver-boundary.md`).

pub mod cancel;
pub mod child_guard;
pub mod command;
pub mod diff;
pub mod file_index;
pub mod permissions;
pub mod session;
pub mod tools;
pub mod types;

pub use diff::{DiffHunk, DiffLine, DiffSpan, parse_display_diff, parse_unified_patch};
pub use file_index::{
    FILE_MATCH_CONFIG, FileIndex, FileMatch, FileQuery, FileReader, Ranked, WalkEnd, byte_highlights,
    cancel_walks, file_haystack_owned, file_index, file_pattern,
};
pub use permissions::{PermissionAnswer, TaggedAnswer};
pub use child_guard::ChildGuard;
pub use cancel::{CancelMap, CancelToken, CancelTrigger};
pub use session::{Resumed, SessionHeader, StoreError, StoredSession, save_new};
pub use tools::{MAIN_TASK_ID, is_timeout_annotation};
pub use types::{
    AgentEvent, DisplayItem, DoneReason, Envelope, EventSender, RunTotals, TextOutput, ToolDoneEvent,
    ToolInput, ToolOutput, ToolStartEvent, TurnCompleteEvent, UiWaker, USER_CANCEL_MARKER,
    display_order, observation_detail, observation_line,
};

// The wire types the render side names through this crate as well as through `pi-providers`: the transcript
// model is one vocabulary, and a call site should not have to know which crate a given alias came from.
pub use pi_providers::{
    AgentError, ContentBlock, ImageMediaType, ImageSource, Message, Role, TaskEnd, TokenUsage,
    format_tokens,
};
