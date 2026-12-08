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
- **The hash is the decision, the URL is staging.** A dev bumps the hash (`bun-pin-update.sh`); no workflow
  changes it. The build job's first step (`bun-pin-durable.sh`) reads the pin: if its URL already names an
  asset of this repository's releases it does nothing; otherwise it downloads the archive, requires its hash
  to equal the pin's — a canary that moved since the bump fails here, naming both hashes — uploads it as an
  asset of the `bun-pin` release, and rewrites the pin's URL in the runner. The asset's name carries the first
  eight hex digits of its sha256, so an upload can never replace an archive an older pin still names. CI
  commits the rewrite never; `records` carries the pin the dev commits.
- **The records belong to the dev.** The publish job emits `nix/manifest.nix` / `nix/manifest-tui.nix` and a
  `from-entries` pin into its run summary and a `records` artefact; a human hashes the published assets,
  commits them and marks the pin verified. `#pi-prebuilt` and `#rpi-prebuilt` then resolve the page.
- **A published tag is not rebuilt.** If the tag already carries assets, the run builds and gates and says
  it did not publish, so a second push to the branch cannot replace bytes a downstream lock names.

`workflow_dispatch` stays, as the report path: build, gate, attest, upload nothing.

**What it costs.** Two human steps replace the bot's: the pin bump (one `gh release upload` of 78 MB, per
release that adopts a new Bun) and the manifest commit after reading the page. A release is slower, and a
forgotten manifest commit leaves `.#pi-prebuilt` behind the page until it lands.

**Alternatives.** *Scheduled release on pi's own releases* — a pi release would release itself, which is
exactly the outside-the-commit behaviour that failed. *Keep the re-pin, with `--stage`* — the store copy
removes the race inside one run, but CI still decides the Bun, and a run still needs upstream's canary alive
at that moment. *Pin the previous release's asset instead of a `bun-pin` release* — no upload step, but a new
Bun can then only ship a release later than the one it was adopted for.

Cross-references: `../../docs/adr/0012-we-carry-a-patch-on-upstream-pi-for-the-extension-ui-channel.md` (what
the notes say the host carries), `../../tui/docs/packaging.md` § What publishes, and what decides it,
`../../.scratch/host-alignment/` tickets 11–13 (the measurements).
