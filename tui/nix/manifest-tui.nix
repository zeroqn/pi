# The client release stream: `tui-v<client version>`, published when `Cargo.toml`'s version changes.
#
# Separate from `nix/manifest.nix` on purpose: the client is under active development, and a pi release must
# not have to wait for it, nor drag a half-finished client into a pi version's release.
#
# Shape:
#
#   {
#     x86_64-linux = {
#       piTui = { version = "0.1.0"; url = "https://github.com/<owner>/<repo>/releases/download/<tag>/pi-tui-0.1.0-x86_64-linux.tar.gz"; hash = "sha256-..."; };
#     };
#   }
#
# Written from the `records` artefact of the run that published `tui-v0.1.0` (run 48035548037) and the page
# it read: the tarball it names is the one the release carries.
{
  x86_64-linux = {
    piTui = {
      version = "0.1.0";
      url = "https://github.com/zeroqn/pi/releases/download/tui-v0.1.0/pi-tui-0.1.0-x86_64-linux.tar.gz";
      hash = "sha256-rV8cB7Yz8psXMOKwa1hurdS5l3KD6/lEDaOX2idCI4s=";
    };
  };
}
