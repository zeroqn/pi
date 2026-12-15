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
- **The pin always names a durable copy, and the workflow may make it one.** The pin's hash is the
  repository's decision; the URL is staging. `bun-pin-durable.sh` runs before the build:
  - `upstream` (the default, and what a push runs) downloads the pin's own URL, requires the hash to match,
    uploads those verified bytes to the `bun-pin` release under a name derived from their own sha256, and
    rewrites the runner's pin. If upstream is unreachable or no longer serves the pin's bytes, it falls back
    to a released archive whose full sha256 equals the pin.
  - `auto` reuses a released archive whose bytes match the pin first, then falls through to `upstream`.
  - `release` uses a matching released archive only; it never downloads upstream and never uploads.
  - `adopt` is the legacy behavior: the newest released `bun-aot-*.zip` for this platform, whatever its hash.

  A build never ships bytes other than the pin's: the upstream path and the fallback both check the full
  sha256. A report run (`publish` unchecked, or a tag that already carries assets) passes `--no-upload`: it
  adopts a matching released copy, or verifies the pin's own URL and leaves the pin alone.
  `bun-pin-update.sh --publish` remains a local pre-publish. CI commits the rewrite never; `records` carries
  the pin the dev commits.
- **The records belong to the dev.** The publish job emits `nix/manifest.nix` / `nix/manifest-tui.nix` and a
  `from-entries` pin into its run summary and a `records` artefact; a human hashes the published assets,
  commits them and marks the pin verified. `#pi-prebuilt` and `#rpi-prebuilt` then resolve the page.
- **A published tag is not rebuilt.** If the tag already carries assets, the run builds and gates and says
  it did not publish, so a second push to the branch cannot replace bytes a downstream lock names.

`workflow_dispatch` stays, as the report path: build, gate, attest, upload nothing.

**What it costs.** One human step remains: the manifest commit after reading the page. A release still
ships the Bun the pin names, but the pin's bytes can become durable during the run, so a new canary no longer
lags a release behind its adoption. A bump whose upstream archive moved before the run falls back to a
released copy with the pin's hash; when none exists, the bump must be re-pinned. A forgotten manifest commit
leaves `.#pi-prebuilt` behind the page until it lands.

**Alternatives.** *Scheduled release on pi's own releases* — a pi release would release itself, which is
exactly the outside-the-commit behaviour that failed. *Keep the re-pin, with `--stage`* — the store copy
removes the race inside one run, but CI still decides the Bun, and a run still needs upstream's canary alive
at that moment. *Adopt whatever the pin's URL serves when the hash
disagrees* — the release always proceeds, but the bytes a release ships would be decided at run time by
upstream, which is the authority this decision keeps in the repository. *Pin only the previous release's
asset* — what `--mode adopt` still does; it can build bytes the pin does not name.

Cross-references: `../../docs/adr/0012-we-carry-a-patch-on-upstream-pi-for-the-extension-ui-channel.md` (what
the notes say the host carries), `../../tui/docs/packaging.md` § What publishes, and what decides it,
`../../.scratch/host-alignment/` tickets 11–13 (the measurements).
