# The Rust client, rpi, and the `pi` wrapper that pairs it with a host. See docs/packaging.md.
#
# The host is not built here: it is `nix/aot-host.sh` in the dev shell (or any `pi` on PATH). A machine that has
# only this package still works if a `pi` or `pi-host` is on PATH, because the client speaks `--mode rpc` to
# whatever answers.
{ lib, rustPlatform, src, commit ? null }:

rustPlatform.buildRustPackage {
  pname = "rpi";
  # Mirrors [workspace.package] version in ../Cargo.toml, which is what `tui-release` names a release after.
  version = "0.1.0";

  inherit src;

  cargoLock = {
    lockFile = src + "/Cargo.lock";
    # The two [patch.crates-io] pins are git sources, so each needs the hash of its checkout rather than a
    # registry hash (see ../Cargo.toml's note on why both are patched: crossterm's VT input on Windows,
    # syntect's infinite loop on `x /*`). Read them from `nix build`'s own "got:" line, not by hand.
    outputHashes = {
      "crossterm-0.29.0" = "sha256-r2Xsxw8+eqESsJKaax5pb/rIWshkoqi5E81Dkh8snZ8=";
      "syntect-5.3.0" = "sha256-ZszhXL+Bd0zZGOfOodvP4z6dLD3jJr3pO07riwFUC70=";
    };
  };
  # The crate tests read a recorded corpus that is not in the repository.
  doCheck = false;

  # What `rpi --version` prints after the version. `src` is filtered without `.git`, so
  # `crates/pi-client/build.rs` cannot ask git here and the flake passes its own revision instead. A
  # `nix build` from a plain directory passes nothing, and the stamp is left out.
  preBuild = lib.optionalString (commit != null) ''
    export RPI_COMMIT=${commit}
  '';

  # `pi` is the wrapper: it takes the name, and the client lives beside it as `rpi`.
  postInstall = ''
    install -Dm755 ${src}/bin/pi $out/bin/pi
    # The client's own binary is `rpi`; keep the old name working for a build already installed under it.
    ln -s rpi $out/bin/pi-tui
  '';

  meta = {
    description = "rpi — the Rust terminal client for pi, and the `pi` wrapper that starts it";
    homepage = "https://github.com/earendil-works/pi";
    license = lib.licenses.mit;
    mainProgram = "pi";
  };
}
