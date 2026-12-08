# The Bun canary this flake pins. GENERATED; do not edit by hand.
#
# Written by `bun-pin-tools.py from-entries` from the manifest of a release: the hashes are the archives
# that release carries, so the pin names bytes that stay downloadable. `nix/runtime.nix` builds from this
# file alone, so each archive records where it lives: this release's asset after a release, or `upstream`
# (written by nix/bun-pin-update.sh) before one exists.
{
  version = "canary-20261208";
  upstream = "https://github.com/oven-sh/bun/releases/download/canary";

  archives = {
    x86_64-linux = {
      asset = "bun-linux-x64.zip";
      url = "https://github.com/zeroqn/pi/releases/download/bun-pin/bun-aot-20261208-x86_64-linux-46955560-bun-linux-x64.zip";
      hash = "sha256-RpVVYFgZzGnCTw+oRHGwGWJGzUlnc/zNDH4xA1qNWK4=";
      etag = "Mon, 07 Dec 2026 23:38:58 GMT";
      lastModified = "Tue, 08 Dec 2026 06:07:16 GMT";
    };
  };

  # Filled by the release workflow: the run that compiled pi with this pin and passed the gate.
  verified = { run = "gh-pi-v1.8.0"; pi = "1.8.0"; };
}
