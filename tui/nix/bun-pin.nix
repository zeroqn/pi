# The Bun canary this flake pins. GENERATED; do not edit by hand.
#
# Written by `bun-pin-tools.py from-entries` from the manifest of a release: the hashes are the archives
# that release carries, so the pin names bytes that stay downloadable. `nix/runtime.nix` builds from this
# file alone, so each archive records where it lives: this release's asset after a release, or `upstream`
# (written by nix/bun-pin-update.sh) before one exists.
{
  version = "canary-20261215";
  upstream = "https://github.com/oven-sh/bun/releases/download/canary";

  archives = {
    x86_64-linux = {
      asset = "bun-linux-x64.zip";
      url = "https://github.com/oven-sh/bun/releases/download/canary/bun-linux-x64.zip";
      hash = "sha256-ZPtwx9zltal99OV+PfOO6Bgm0pfOCNB/XUAPujAO9pY=";
      etag = "Mon, 07 Dec 2026 23:38:58 GMT";
      lastModified = "Tue, 15 Dec 2026 09:25:49 GMT";
    };
  };

  # Filled by the release workflow: the run that compiled pi with this pin and passed the gate.
  verified = { run = "unverified"; pi = ""; };
}
