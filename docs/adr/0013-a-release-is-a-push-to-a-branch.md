# A release is a push to a branch, and the workflow writes nothing back

The two release workflows could fail for reasons outside the commit they built. `aot-release` re-pinned the
Bun canary inside the build job and then built from it, but upstream's `canary` release is one whose assets
are replaced in place — several times a day. Measured on 2026-12-08: the pin the run wrote at 00:36 named
`sha256-Sq54mcQh…`, the same URL served `sha256-zFAMp3ot…` by 02:09 and `sha256-RpVVYFgZ…` by 03:00, and two
`pi-v1.8.0` dispatches died in Gate 2 on a fixed-output hash mismatch that had nothing to do with the tree.
The publish jobs also committed `nix/manifest.nix`, `nix/manifest-tui.nix` and `nix/bun-pin.nix` from the
bot, so a record of a release existed before anyone had read the page.

**The decision.** A release is a push to a release branch (`release/aot` for the host, `release/tui` for the
client), and both workflows only build, gate, attest and upload:

- **The repository decides.** The pi version is the `pi-src` revision `tui/flake.lock` pins, the Bun is
  `nix/bun-pin.nix`, the tag follows from that version. No step of either workflow moves a pin, and none of
  them runs `git commit`.
- **The pin always names a durable copy.** Adopting a new canary is a human act (`bun-pin-update.sh
  --publish`, which uploads it as an asset of this repository's `bun-pin` release named after its own sha256,
  so an upload can never replace an archive an older pin still names). The build job's first step
  (`bun-pin-durable.sh`) reads the pin: if it names one of this repository's release assets it does nothing;
  if it names something that moves — upstream's canary, a store copy — it replaces that name with the newest
  release that carries this platform's `bun-aot-*.zip`, downloads it, and rewrites the pin in the runner. A
  run therefore never fails because upstream replaced an archive between the bump and the build, and a new
  Bun reaches a release one step later than it was adopted — the price of never depending on a moving URL.
  Only the first release has no copy of ours to adopt, and there the pin's own hash must match. CI commits the
  rewrite never; `records` carries the pin the dev commits.
- **The records belong to the dev.** The publish job emits `nix/manifest.nix` / `nix/manifest-tui.nix` and a
  `from-entries` pin into its run summary and a `records` artefact; a human hashes the published assets,
  commits them and marks the pin verified. `#pi-prebuilt` and `#rpi-prebuilt` then resolve the page.
- **A published tag is not rebuilt.** If the tag already carries assets, the run builds and gates and says
  it did not publish, so a second push to the branch cannot replace bytes a downstream lock names.

`workflow_dispatch` stays, as the report path: build, gate, attest, upload nothing.

**What it costs.** One human step replaces the bot's: the manifest commit after reading the page. A release
ships the Bun it was pinned to — which, unless a dev adopts a newer canary by hand, is the one the previous
release shipped, so a new canary lags one release behind its adoption. A forgotten manifest commit leaves
`.#pi-prebuilt` behind the page until it lands.

**Alternatives.** *Scheduled release on pi's own releases* — a pi release would release itself, which is
exactly the outside-the-commit behaviour that failed. *Keep the re-pin, with `--stage`* — the store copy
removes the race inside one run, but CI still decides the Bun, and a run still needs upstream's canary alive
at that moment. *Adopt whatever the pin's URL serves when the hash
disagrees* — the release always proceeds, but the bytes a release ships would be decided at run time by
upstream, which is the authority this decision keeps in the repository. *Pin only the previous release's
asset* — what the durable step now does by default.

Cross-references: `../../docs/adr/0012-we-carry-a-patch-on-upstream-pi-for-the-extension-ui-channel.md` (what
the notes say the host carries), `../../tui/docs/packaging.md` § What publishes, and what decides it,
`../../.scratch/host-alignment/` tickets 11–13 (the measurements).
