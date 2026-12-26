# We carry a patch on upstream pi for the extension-UI channel

pi's `--mode rpc` exposes four dialog primitives — `select`, `confirm`, `input`, `editor` — plus the
fire-and-forget setters, and nothing else: an extension cannot ask a client for a surface those cannot
express. `ctx.ui.custom()` is the TUI's own escape hatch and returns `undefined` in rpc mode, so the only
way an extension's richer UI could reach a client was one dialog per question. `ask-user-question` asks a
whole set at once, with tabs, a shared note and a review before sending; walked as `select`/`input` it
loses the review, and a user who answers five questions gets five modals.

The gap is pi's, and no pi release closes it: `custom_request` has zero hits in the tagged sources of
`v1.6.0`, `v1.7.0`, `v1.8.0`, `v1.10.0`, `v1.11.0` and `v1.12.0`. The commit that adds it, `a6edcfadf` (2026-12-04), is ours and lives only
in a local checkout one commit ahead of `25190b72c`; GitHub answers 422 for it, so nothing fetches it for
us. It is four files and 138 lines: an optional `ExtensionUIContext.request(kind, params)` on the context
type, a `custom_request` member on `RpcExtensionUIRequest`, the `createDialogPromise` call that emits it,
and the rpc-extension-ui doc that says how a client answers.

**The decision.** Carry it as our one delta on pi. `nix/pi-channel.patch` is that commit verbatim
(`git format-patch -1 a6edcfadf`), so its own header records the provenance and a re-cut is visibly a
different patch. Two pipelines apply it, and both apply it once: `nix/pi-local.nix` for `nix build .#pi`,
and `aot-release.sh` for any release build, which refuses a tree that still lacks the channel and
`--no-patch` to build the unpatched control a gate compares against. A tree that already carries the
commit (the local checkout it was cut from) is left alone. The release is gated on
`tools/harness/smoke_questionnaire.py`, which drives a cell's questions through the window; a patch that
did not apply fails the run instead of shipping a host whose questionnaire silently walks its dialogs.

**What it costs.** Two consequences are load-bearing. A stock pi host cannot draw the window: every
extension must keep its dialogs as the fallback, and `ask-user-question` checks `ui.request` before
relying on it. And a pi bump that moves those hunks fails our release until the patch is rebased, so a
`pi-src` bump owns the rebase in the same change — the flake's pin and the patch move together, or
neither does.

**Alternatives.** *Upstream the commit and wait* — the schedule is not ours, and the window is what we
ship. *Ship the walked fallback* — still the answer for every other rpc client, and not the destination:
the review, the note and the tabs are the point. *Fork pi and point `pi-src` at our own tag* — this is
what the patch avoids: a fork moves the pin off pi's release lineage, so every bump becomes a rebase of
the whole tree instead of 138 lines, and no pi release could be followed without re-cutting the fork.

Cross-references: `.scratch/host-alignment/map.md` (tickets 02, 03 and 05 settled the route and proved
both pipelines), `../../tui/docs/packaging.md` § Releases and § Nothing publishes unless every gate
passes, `../../tui/nix/pi-channel.patch` (the delta itself).
