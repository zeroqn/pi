# Attribution — `pi-client` is a permanent fork of maki's `maki-ui`

## Upstream

| | |
|---|---|
| project | **maki** — <https://github.com/tontinton/maki> |
| package | `maki-ui` (the terminal UI crate) |
| version | **0.7.3** (the tag `v0.7.3`; the workspace manifest at this commit reads `0.7.4`) |
| commit | `cdef2f59ef064b30c42e5587d421b64ba595b52b` |
| `git describe` | `v0.7.3-110-gcdef2f59` (110 commits past the tag), 2026-11-24 |
| licence | MIT © Tony Solomonik |
| copied from | upstream's `maki-ui/src` at the pin — the whole tree |

`crates/pi-markdown` is carried from maki's `maki-markdown` (`src/lib.rs`, `src/render.rs`) and
`crates/pi-highlight` from maki's `maki-highlight` (`src/lib.rs`, `src/pool.rs`) at the same commit and
licence. Their only landing edit is the rename below; their behaviour is intact.

## This is a fork, not a vendor drop

**`pi-client` is a PERMANENT FORK.** It is not a vendored copy kept in sync with upstream, not a
submodule, and not re-ingested mechanically. There is no `tools/vendor-maki.sh`, no `patches/` series and
no sha256 equality check against the pin — those serve re-ingestion, and we do not re-ingest. The tree is
our code now: a needed edit is made at the call site, and a feature pi's wire cannot feed is deleted where
it is called, so that a reader sees the cut rather than a faithful-looking no-op.

That decision is the tui-map's ticket 10 (facade-or-edit); its ticket 11 (land-the-fork) landed it. The
same reasoning is why the app layer (`agent/`, `app/`, `event_loop.rs`, `lib.rs`, `chat.rs`,
`storage_writer.rs`, `update.rs`) is present but destined for replacement by the driver: upstream's
top-level application is not a widget library, so nothing there is worth preserving byte-for-byte.

## What the landing changed

1. **Renamed, once.** Every Rust path and identifier `maki_agent`, `maki_config`, `maki_providers`,
   `maki_storage`, `maki_lua`, `maki_otel`, `maki_markdown`, `maki_highlight` became `pi_agent`,
   `pi_config`, `pi_providers`, `pi_storage`, `pi_lua`, `pi_otel`, `pi_markdown`, `pi_highlight`; the
   package `maki-ui` became `pi-client`, `maki-markdown` became `pi-markdown`, `maki-highlight` became
   `pi-highlight`. That rename is the only mechanical patch, and it will not be kept in sync with
   anything.
2. **Cut six files**, whose `mod`/`pub mod` lines and the `use`s that named them went with them (below).
3. **Kept prose that names upstream.** Where a doc comment or a string says `maki`, `maki-ui` or
   `maki-lua`, it is *provenance* or a note about the upstream crate it came from — never a dependency.
   No `maki_*` Rust path survives anywhere in the tree.
4. **No other edits.** The compile baseline this fork landed with is 284 name-resolution errors, 244 of
   them missing `pi-*` symbols (ticket 04, one-vertical-slice, is the work list) and the rest consequences
   of the six deletions.

## Deleted files (6)

Deleted, not stubbed: each one is welded to a maki subsystem pi has no counterpart for.

| file | lines | why it is gone |
|---|---|---|
| `components/login_picker.rs` | 1200 | pi owns credentials, and RPC has no auth command |
| `components/lua_float.rs` | 3449 | Luau plugin float windows — the plugin language is not carried |
| `components/mcp_picker.rs` | 241 | pi's RPC exposes no MCP surface (MCP servers are tools) |
| `components/pack_review.rs` | 111 | maki-pack ('pack' bundles) is not carried at all |
| `components/plan_form.rs` | 759 | Luau plan mode — a plan form has no pi dialect behind it |
| `text_buffer/syntax.rs` | 322 | tree-sitter via maki-lua — the plugin language is not carried |

The rest of the crate's declared cuts — maki's `fast`/`workflow` toggles and `AgentInput.prompt`
(an MCP prompt reference) — land with ticket 06 (furniture-scope), because they are fields of the app layer
rather than files. Plan mode itself was cut at the same time: the `[PLAN]`/`[BUILD]` badge and its session
fields are gone, and `Tab` now sends `pi-readonly-mode`'s `/readonly` command instead.

## Per-file origin

One row per file of upstream's `maki-ui/src`, carried from the carried-set manifest where the columns
were measured against the pin on 2026-11-25. `lines` and `agent refs` are upstream's, at the pin.

`class` is ticket 02's (the-carried-set-manifest) carry decision — **U** = carried unmodified, **E** =
carried and edited, **X** = not carried by that plan. The whole tree was copied anyway: ticket 10 replaced
"carry a subset" with "fork the tree", so an **X** row is a file that lands here now and is deleted or
replaced by a later ticket (ticket 03, the-driver-boundary, for `agent/`, `app/`, `event_loop.rs`, `lib.rs` and
the session store; ticket 06, furniture-scope, for the rest). The class is provenance, not a promise of survival.

| file | lines | agent refs | class | why upstream needed `maki_*` (or why it is ours to replace) |
|---|---|---|---|---|
| `agent/agent_loop.rs` | 415 | 16 | X | maki's agent runtime (AgentEvent/EventSender/ToolRegistry/permissions) — replaced by pi-rpc |
| `agent/mod.rs` | 864 | 19 | X | maki's agent runtime (AgentEvent/EventSender/ToolRegistry/permissions) — replaced by pi-rpc |
| `agent/model_slots.rs` | 384 | 8 | X | maki's agent runtime (AgentEvent/EventSender/ToolRegistry/permissions) — replaced by pi-rpc |
| `agent/run_cancels.rs` | 217 | 1 | X | maki's agent runtime (AgentEvent/EventSender/ToolRegistry/permissions) — replaced by pi-rpc |
| `agent/shared_queue.rs` | 509 | 2 | X | maki's agent runtime (AgentEvent/EventSender/ToolRegistry/permissions) — replaced by pi-rpc |
| `agent/tests/background_e2e.rs` | 746 | 11 | X | maki's agent runtime (AgentEvent/EventSender/ToolRegistry/permissions) — replaced by pi-rpc |
| `animation.rs` | 320 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `app/agent_events.rs` | 566 | 4 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/btw.rs` | 439 | 15 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/commands.rs` | 270 | 4 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/image_paste.rs` | 174 | 1 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/mod.rs` | 2812 | 16 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/mode.rs` | 201 | 5 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/mouse.rs` | 348 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `app/plan_form.rs` | 319 | 1 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/queue.rs` | 343 | 3 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/session.rs` | 842 | 9 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/session_state.rs` | 604 | 13 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/shell.rs` | 364 | 4 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/tasks.rs` | 1904 | 6 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/tests.rs` | 13687 | 97 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours · **deleted by ticket 12** (dev-only, bound to the removed Lua surface) |
| `app/typeahead.rs` | 367 | 1 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `app/view.rs` | 564 | 2 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `appearance.rs` | 100 | 1 | E | maki_config ThemePair |
| `bench_support.rs` | 288 | 6 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `chat.rs` | 1967 | 23 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `clipboard.rs` | 213 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `clock.rs` | 119 | 1 | E | maki_config::ClockFormat enum |
| `color_compat.rs` | 225 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/alert_modal.rs` | 112 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/btw_modal.rs` | 502 | 1 | E | maki_config ThinkingLines |
| `components/code_view.rs` | 906 | 3 | E | maki_agent GrepMatchGroup/diff |
| `components/command.rs` | 1483 | 10 | E | maki_agent command scope + lua PluginPermissions |
| `components/file_picker.rs` | 1636 | 4 | E | maki_agent byte_highlights/MAX_ENTRIES |
| `components/form.rs` | 43 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/help_modal.rs` | 415 | 3 | E | maki_agent ToolRegistry + maki_lua PluginHost |
| `components/input.rs` | 2414 | 7 | E | maki_storage InputHistory, maki_agent ImageSource/InlineStyle |
| `components/input/decor.rs` | 681 | 4 | E | maki_agent SpanStyle/InlineStyle |
| `components/input/layout.rs` | 999 | 3 | E | maki_agent SnapshotSpan |
| `components/keybindings.rs` | 437 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/list_picker.rs` | 1244 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/messages/mod.rs` | 1924 | 8 | E | maki_lua RestoreItem x4 |
| `components/messages/render.rs` | 314 | 1 | E | maki_providers ImageSource |
| `components/messages/scroll.rs` | 177 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/messages/segment.rs` | 742 | 2 | E | maki_agent ToolOutput + providers ImageSource |
| `components/messages/selection.rs` | 239 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/messages/tests.rs` | 3533 | 24 | X | dev-only, bound to the removed Lua surface · **deleted by ticket 12** |
| `components/mod.rs` | 746 | 11 | E | Model/AgentInput/IMAGE_PLACEHOLDER media constants |
| `components/modal.rs` | 81 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/model_picker.rs` | 1319 | 14 | E | maki_providers model registry (11 symbols) |
| `components/permission_prompt.rs` | 822 | 7 | E | maki_config ToolKey + permissions/TrustState |
| `components/progress_bar.rs` | 193 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/queue_panel.rs` | 148 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/rewind_picker.rs` | 484 | 3 | E | maki_agent ContentBlock/USER_CANCEL_MARKER · now `fork_picker.rs`: the rows name a prompt for pi's own `fork`, and nothing is cut |
| `components/scrollbar.rs` | 209 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/search_modal.rs` | 463 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/split_layout.rs` | 217 | 1 | E | maki_lua ref in doc/import · **deleted after the fork**: only `MIN_CHAT_ROWS` was reached, and it moved to `app/view.rs` |
| `components/status_bar.rs` | 819 | 2 | E | maki_agent format_tokens + storage home |
| `components/streaming_content.rs` | 644 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/theme_picker.rs` | 162 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `components/thinking.rs` | 243 | 1 | E | maki_config::ThinkingLines (one const) |
| `components/tool_display.rs` | 2313 | 6 | E | maki_agent ToolOutput styling hooks |
| `components/usage_modal.rs` | 773 | 5 | E | maki_storage StoredTokenUsage + config ClockFormat |
| `decor_worker.rs` | 139 | 1 | E | maki_agent waker |
| `event_loop.rs` | 3236 | 29 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `highlight.rs` | 120 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `image.rs` | 188 | 3 | E | maki_storage::paths::home x2 |
| `input.rs` | 66 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `lib.rs` | 185 | 9 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `markdown.rs` | 619 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `present.rs` | 163 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `render_worker.rs` | 110 | 1 | E | components::code_view::SectionFlags |
| `repaint.rs` | 289 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `selection.rs` | 1254 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `splash.rs` | 752 | 2 | E | maki_lua::LuaCommandInfo (tips strip) |
| `storage_writer.rs` | 604 | 12 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `terminal.rs` | 1168 | 4 | E | maki_config::NotificationMethod + storage logs_dir/open_stderr_log |
| `terminal_image.rs` | 303 | 2 | E | maki_providers::ImageSource |
| `text_buffer.rs` | 2937 | 2 | E | 2 lua refs + components::input::sent_text seam |
| `text_buffer/fuzz.rs` | 1213 | 2 | **E** | dev-only, but **kept by ticket 12** against the plan: it has zero references to the dying surface and its `Driver`/`Odds` back `components/input/layout.rs`'s non-plugin fuzz test. Edits: `use crate::plugin_types::{InputMarks, TextEdit}`; `record` folds the change span inline (the `edit_since` helper never existed in this tree). **Deleted after the fork**: the `Edits`/`ClearMarks` ops and `edits()`/`rebased()`/`caret_after()` went with the edit API, and `trim` writes through `replace_byte_range`; the typing, motion, mark and undo ops stayed. |
| `text_buffer/marks.rs` | 488 | 2 | E | maki_agent chunks |
| `text_buffer/rules.rs` | 170 | 2 | E | maki_agent SpanStyle |
| `text_buffer/test_support.rs` | 33 | 1 | **E** | **kept by ticket 12**: `text_edit`/`mark_ranges` are used by four test modules, so deleting it would mean four copies. Edits: import from `plugin_types`; `settle_syntax` dropped. **After the fork** `text_edit` went with the edit API and only `mark_ranges` remains, which is what those modules import. |
| `theme.rs` | 1729 | 5 | E | SpanColor, StateDir, config_dir, persist/read_theme_name (5 sites) |
| `trust_card.rs` | 284 | 3 | E | maki_config project/GatedFile/CanonicalFolder |
| `tty_probe.rs` | 85 | 0 | U | zero maki_agent/config/providers/storage/lua refs |
| `update.rs` | 29 | 1 | X | the maki app/driver controller (agent handles, storage WAL, lua host) — ticket 03 writes ours |
| `wrap.rs` | 340 | 0 | U | zero maki_agent/config/providers/storage/lua refs |

`src/themes/*.toml`, 34 bundled themes, come over unchanged with the tree (they are `include_str!`-ed by
`theme.rs`); they are data, not code, and carry the same MIT licence.

> **State after ticket 12.** Where this table's class column disagrees with what is on disk, the disk wins and
> this note explains it: `text_buffer/fuzz.rs` and `text_buffer/test_support.rs` are carried despite **X**
> (marked **E** in their rows, with the reason); `app/tests.rs` and `components/messages/tests.rs` are deleted;
> `agent/tests/background_e2e.rs`, `text_buffer/{marks,rules}.rs`'s plugin halves, and the six files in the cut
> list above are gone. The mark engine (`chunks.rs`, `decor.rs`, `marks.rs`) **survives** — a mark is a
> rendering concept, not a plugin one.

## The Luau plugin system is removed, not forked

`maki-lua` (66,849 lines, mlua/Luau plus 30 tree-sitter grammars) is **not** part of this fork. Ticket 12
of the tui-map deleted every use of it rather than standing in for it: the four readers a plugin fed
(commands, keymap, hints, input rules), the plugin restore path in `chat.rs` and `components/messages/`,
`EventHandle` and the whole event/autocmd surface, the plugin command source, the splash's
plugin-conditional tips, the help modal's keymap page, `agent_autocmd`, the pack/plan/float machinery, the
tree-sitter syntax rules, and the input decoration supply. It is not stubbed, mirrored or re-ingested, and
`crates/pi-lua` no longer exists: `cargo metadata` for `pi-client` reaches no `mlua`, no `luau` and no
`tree-sitter` package.

What ticket 12 kept was the composer's own machinery, re-homed as plain Rust because the buffer still
speaks it: `TextEdit`, `InputMarks` (and the `Mark`/`Decoration`/`Reveal`/`VirtTextPos` vocabulary they
carry), `SyntaxInput` (always empty), the chunked mark store, the `!shell` rule set, the input mode and the
cursor style's `CursorStyle` half — its `CursorShape` half stayed the terminal's own, in `terminal.rs`.
Their provenance is `maki-lua/src/api/util/command.rs`, `api/ui/syntax.rs`, `api/ui/marks.rs`,
`api/keymap.rs` and `maki-lua/src/chunks.rs` at the pin above.

A later cut removed most of that list again, for being unreachable rather than for being Lua: `TextEdit`,
`InputMarks`, `SyntaxInput` and `CursorStyle` are gone, with the buffer's edit API, the chunked store's
edit half and the split layout. The mark vocabulary, `mark_ranges`, the store's `remap`/`touching` and the
rule set stayed. **Deleted after the fork**, at the end of this file, is the record of that cut, with a
`file:line` at the pin for each cluster: the module doc comments that used to carry those references went
with the code they described.

## Deleted after the fork

The landing above kept the fork faithful. This cut removed what the client never reached: each item below
had no caller on the client's own paths — no `pub(crate)` user, no wire route, no key — while its own unit
tests kept it compiling. The reason column is what made it unreachable, not a judgement about upstream.

Two routes reach it again, and neither is a comment:

- **This repo**, at `ad69a27` — the parent of the commit that made this cut — which still holds every
  deleted byte: `git show ad69a27:tui/crates/pi-client/src/<path>`, or `git restore --source=ad69a27 -- <path>`
  to put a whole file back. Nothing was reformatted on the way out.
- **maki at the pin at the top of this file**, where upstream's original lives. Our copies had diverged
  (the renames above, ticket 12's edits, the tests written here), so the pin restores upstream's version of
  a mechanism and not the version this tree carried. The `file:line` column below is measured at that pin.

| gone | what it was | why nothing reached it | upstream, at the pin |
|---|---|---|---|
| `plugin_types.rs`, whole | `TextEdit`, `InputMarks`, `SyntaxInput` | the only writer was the plugin host, deleted by ticket 12 | `maki-lua/src/api/util/command.rs:620,663`, `api/ui/syntax.rs:101` |
| the buffer's edit API | `TextBuffer::{apply_edits, clear_plugin_marks, is_boundary_after, anchor}`, `check_ranges`, `map_offset`, `rebase`'s per-edit mapping, and `EDIT_CONFLICT_ERR` with the other edit-API messages | a plugin planned an edit against a version and asked for its offsets back; the buffer's own keys and paste are the only writers left | `maki-ui/src/text_buffer.rs:1436,841,1567,392` |
| the input box's plugin writes | `InputBox::{apply_edits, clear_plugin_marks}`, `Draft::clear_plugin_marks`, `Marks::clear_plugin` | same, one layer up | `maki-ui/src/components/input.rs:106,467,494` |
| the chunked store's edit half | `Chunks::{starting_in, edit, insert, update, settle}` | they moved marks through an edit; the mark store still asks only for `remap` and `touching` | `maki-lua/src/chunks.rs:117` |
| `components/split_layout.rs`, whole | `SplitReq`, `SplitLayout`, `carve`, `split_edge`, `MIN_CHAT_COLS`, and the `Split`/`Axis`/`Edge` vocabulary | only a plugin asked for a carved band; `MIN_CHAT_ROWS` was the one reached value and moved to `app/view.rs` | `maki-ui/src/components/split_layout.rs:22,39`, `maki-lua/src/api/util/command.rs:259` |
| the cursor shape | `CursorStyle`, `CursorShape`, `terminal::cursor_style`, `App::cursor_style`, `Caret::style`, `mark_cursor_styled`, `CURSOR_STYLED` | `App::cursor_style` answered `None` unconditionally, so no shape was ever queued and the reset guard had nothing to guard | `maki-lua/src/api/keymap.rs:94`, `maki-ui/src/terminal.rs` |
| the task view | `TaskState`, `TaskInfo`, `TaskWatch::diff`, `SeenTask`, `App::{tasks, task_states, stop_task_in_session, remove_task, remove_chat_at}`, `TaskParent`, `is_wrapper`, `TaskClock::{start, resume}`, `TaskOutcome::text`, `TaskStatus::is_live` | `/tasks` and its announcements were fed by the plugin host's task list, which pi's wire does not expose | `maki-ui/src/app/tasks.rs:865` |
| the tool-call lifecycle | `Chat::{running_calls, tool_message, tool_name, settle_tool, set_background_outcome, has_background_badge, has_user_message, reopen, end_as, finish_outcome, scroll_to_row}`, `RunningCall`, `MessagesPanel`'s mirrors of those, `Scroll::at_row`, `App::scroll_to_row` | the driver settles tools from the wire's own events and paints the transcript from `get_messages` | `maki-ui/src/chat.rs:61,390`, `components/messages/mod.rs:749` |
| the parse slot | `ParseSlot`, `spawn_parse`, `PARSE_THREAD`, `PARSES` | tree-sitter went with ticket 12, so no parse job exists | `maki-ui/src/decor_worker.rs:50,67` |
| the fuzz harness's edit ops | `Op::{Edits, ClearMarks}`, `edits()`, `rebased()`, `caret_after()` | they exercised the edit API; `trim` now writes through `replace_byte_range` | `maki-ui/src/text_buffer/fuzz.rs` |
| small leaves | `ParsedCommand.bang`, `Placeholder::{SubagentQueue, Background}`, `Overlay::is_prompting` and its twelve impls, `Toggle`'s payload, `ListPicker::{open_toggleable, replace_toggleable, item}`, `Segment::{source_line_at, buf_row, line}`, `ToolDisplay::{replace_header, without_timeout}`, `SPINNER_STYLE_PREFIX`, `Theme::{queue, progress_bar}`, `Sending::runs`, `PlanTrigger::InteractivePrompt`, `PlanState::mark_drafting`, `App::{set_thinking, set_mode, is_blank, input_live, mark_drafting}`, `OpenSession::store`, `clock::hm`, `Chat::tool`, `Driver::agent_tx` | each field, variant or method had no reader, no constructor or no call site of its own once the rows above went | the `maki-ui/src` module of the same name (`theme.rs:500`, `components/command.rs:221`, `lib.rs:94`, `app/{mode,session,view}.rs`); `Driver::agent_tx` is ours, and `agent/agent_loop.rs:49` is upstream's analogue |

Rows in the per-file table above describe the landing, not the tree after this cut. Where they disagree,
this section wins: `components/split_layout.rs` is gone, `text_buffer/test_support.rs` kept only
`mark_ranges`, and `text_buffer/fuzz.rs` lost its edit-path ops.
