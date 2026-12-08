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
| the thinking level the next call reasons with | pi (`get_state`'s `thinkingLevel`, a `thinking_level_change` entry, or a `thinking_level_changed` event) | the tab's `state.thinking`, and `SessionMeta.thinking` in the client's log |
| the input draft, the queue, per-model cost rows, subagent tabs | the client's log (`SessionMeta`) | none |
| the session's name | the client, pushed with `set_session_name` | pi's `session_info` entry |

**The decider writes.** A copy may read, may be wrong, and loses every disagreement. A change that makes
the client decide a fact of pi's — a cut, an insertion, an edit of the conversation — therefore needs the
same command path pi already has, or it is the wrong authority, not a missing sync.

The test: when the two disagree, is there exactly one place to ask? Yes is an authority. No is two
sources of truth.

## The conversation mirror

`EventLoop::checkpoint_all` (`crates/pi-client/src/event_loop.rs`) compares `HostSession::transcript`
(`crates/pi-client/src/driver/state.rs`, bumped by `apply_messages`, by every `message_end`, and by an
omission that drops a row) with
`SessionRuntime::transcript_seen`, and calls `App::mirror_host_transcript` (`crates/pi-client/src/app/session.rs`):
append when the tab's copy is a prefix of the host's, replace when they diverge. The chat is repainted
only when that changed something and the tab is idle — a streaming tab's rows are already drawn by the
events, and a rebuild would take the bubble in progress with it. That repaint is **owed, not dropped**:
the debt is taken by `App::take_owed_repaint` on the frame the tab is idle again, because a run can lose
a turn while the tab still reads an error. A retry is that case: pi keeps the attempt that died in its
raw history and omits it from the projection (`_omitRecoveryAttempt`, with a `context_edit` whose
replacement is null), so the mirror drops the last assistant row and every result for its own calls
(`HostSession::omit_failed_attempt`) and the screen takes the short transcript when the retry ends.
pi omits one more attempt — the response its overflow recovery runs from — and both omissions end with the
same `context_edit`, whose `replacement` is null and whose `targetId` is its own `parentId`, which is what
`HostSession` listens to: the recovery sends no other event when there is no conversation to compact.

An edit this mirror cannot follow must not be guessed at. `HostSession::observe` reports it — an edit of an
older message, one that replaces content, once whose newest answer has a foreign row behind it — and the
pump answers by asking for `get_messages`, because the projection is the host's alone. The tab paints the
answer at idle, which is the same debt as a transcript taken while busy.

Keep both properties in any change here: **append** for the live case, so the log stays a log, and
**replace** for everything else, so a stale copy cannot survive a frame. Both are covered by the test
`a_host_transcript_extends_the_mirror_and_replaces_a_diverged_one`.

## The level mirror

The thinking level is pi's and is mirrored the same way, one row further down `checkpoint_all`:
`HostSession::thinking_rev` (bumped by `apply_state`, by a `thinking_level_change` entry, and by a
`thinking_level_changed` event, and only when the level really changed) against `SessionRuntime::thinking_seen`.
`SessionState::adopt_host_thinking` (`crates/pi-client/src/app/session_state.rs`) takes it, and a change
owes a repaint because the composer frame wears the level's colour. One deliberate silence: a model that
does not reason is always `off` on pi's answer, so the tab keeps the wish in `pending_thinking` instead —
that wish is the client's, and it is what restores the level on the next reasoning model.

Never seed the tab's copy from the client's own log alone: a session resumed onto a host that runs `high`
shows `off` for as long as its stored intent is the only source (measured 2026-12-08 — pi reported
`thinkingLevel: high` for `deepseek/deepseek-flash` while the tab and the composer frame said `off`).

## Known violations of the rule

None. The gestures that used to decide turns themselves are pi's now, and none of them is a cut:

- **`Esc Esc` and `/fork`** open the fork picker, whose rows name prompts. A pick sends pi's own `fork`
  (`driver::fork_at`), which branches the session before that prompt into a file of its own, and the tab
  adopts the branch while the original stays on disk for `/resume`.
- **In-place rewind is pi's, through an extension command.** pi's RPC has no command that moves the leaf,
  but `--mode rpc` binds `ctx.navigateTree` for extensions (`rpc-mode.ts:348`), so `builtins/tree-nav`
  carries it and the client sends one `prompt`. `Esc Esc` and `/tree` open the selector (the gesture pi's
  `doubleEscapeAction` names), a pick is that command, and the branch is read back with `get_state` and
  `get_messages`. The client still cuts nothing: it asks, and the pump's refetch is what the mirror takes.

## Where to look before you edit

- `crates/pi-client/src/main.rs` module doc: the two stores, and which resume shape follows from which.
- `crates/pi-client/src/app/session.rs`: the mirror, the checkpoint and the fork gesture.
- `crates/pi-client/src/driver/state.rs`: what the wire's answers mean, and the transcript counter.
