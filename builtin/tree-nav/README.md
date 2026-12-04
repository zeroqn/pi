# tree-nav — pi's in-session tree navigation, for a client that draws the tree

`navigate_tree` is not on pi's RPC command list, so a client that speaks only RPC cannot move the session
leaf in place — pi's own `/tree`. It is on pi's **extension** surface, though, and under `--mode rpc`
`commandContextActions.navigateTree` binds it to `ctx.navigateTree` (`rpc-mode.ts:348-356`). A command
handler also runs to completion before the `prompt` response is written (`agent-session.ts:2196`), so
the client learns when the move finished. This package is that command and nothing else: the leaf move
is pi's `navigateTree`, with pi's summary option, pi's `session_before_tree` veto and pi's session file.

```
/rpi-tree {"to":"<entryId>","summarize":false,"instructions":null}
```

| field | |
| --- | --- |
| `to` | the entry id to move the leaf to; for a user entry pi leaves the leaf at its parent and the client puts the text back in the composer |
| `summarize` | `true` makes pi summarise the abandoned branch into a `branch_summary` entry |
| `instructions` | custom summary instructions; refused without `"summarize": true`, because pi ignores them |

Unknown keys are refused. The caller is a program, so a key it mistyped is its bug, and silently dropping
it would move the leaf without the summary that was asked for.

The command refuses under pi's own TUI (which has the real `/tree`) and speaks every failure through
`ctx.ui.notify`, because the client that sends it does not read `extension_error` RPC events.

The tree itself is not listed here: the client asks the host for `get_tree` and draws it. See ticket 16
in `.scratch/tui-rust-v2/issues/16-tree-navigation.md`, and `tui/` for the client half.
