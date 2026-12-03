# tui — rules for an agent working in this tree

The client is `crates/pi-client`. Its two session stores are the part most likely to be broken by a
well-meant change, so the rule for them lives here. `../GLOSSARY.md` is the repo's vocabulary.

## One authority per fact

A session is two files, and each fact has exactly one **authority**: the one place allowed to decide it.
Every other copy repeats the answer, and is corrected from that copy's authority. Two deciders of one
fact is the bug this tree keeps producing — the screen ends where a stale copy ends.

| fact | authority | copy |
|---|---|---|
| which turns exist, in order, and what the model continues from | pi's session file | the tab's `StoredSession` |
| the input draft, the queue, thinking intent, per-model cost rows, subagent tabs | the client's log (`SessionMeta`) | none |
| the session's name | the client, pushed with `set_session_name` | pi's `session_info` entry |

**The decider writes.** A copy may read, may be wrong, and loses every disagreement. A change that makes
the client decide a fact of pi's — a cut, an insertion, an edit of the conversation — therefore needs the
same command path pi already has, or it is the wrong authority, not a missing sync.

The test: when the two disagree, is there exactly one place to ask? Yes is an authority. No is two
sources of truth.

## The conversation mirror

`EventLoop::checkpoint_all` (`crates/pi-client/src/event_loop.rs`) compares `HostSession::transcript`
(`crates/pi-client/src/driver/state.rs`, bumped by `apply_messages` and by every `message_end`) with
`SessionRuntime::transcript_seen`, and calls `App::mirror_host_transcript` (`crates/pi-client/src/app/session.rs`):
append when the tab's copy is a prefix of the host's, replace when they diverge. The chat is repainted
only when that changed something and the tab is idle — a streaming tab's rows are already drawn by the
events, and a rebuild would take the bubble in progress with it.

Keep both properties in any change here: **append** for the live case, so the log stays a log, and
**replace** for everything else, so a stale copy cannot survive a frame. Both are covered by the test
`a_host_transcript_extends_the_mirror_and_replaces_a_diverged_one`.

## Known violations of the rule

- **Rewind** (`App::rewind_to`, the picker's Enter) cuts the tab's list and tells pi nothing, so pi's next
  projection puts the turns back: the next `message_end` appends them, and a resume reads them from pi's
  file. pi's wire has no command that moves the leaf (`/tree` is a built-in TUI command), so a fix needs a
  pi-side seam, or the row goes.
- **`/fork`** copies the client's view into a new session that has no pi conversation, so its first turns
  are the client's alone. That holds only until the first prompt; do not grow state that assumes it. The
  picker's fork (Ctrl-F) is not this one: it sends pi's own `fork` (`driver::fork_at`), and the tab adopts
  the branch pi cut, which leaves the original on disk for `/resume`.

## Where to look before you edit

- `crates/pi-client/src/main.rs` module doc: the two stores, and which resume shape follows from which.
- `crates/pi-client/src/app/session.rs`: the mirror, the checkpoint, the rewind and fork gestures.
- `crates/pi-client/src/driver/state.rs`: what the wire's answers mean, and the transcript counter.
