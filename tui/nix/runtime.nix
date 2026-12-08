# The Bun the AOT host is compiled with: the archive `nix/bun-pin.nix` names.
#
# One source, because a release must compile the bytes it ships. The pin records each chain's URL as well as
# its hash: before a release it is upstream's canary (re-pinned by `nix/bun-pin-update.sh`, which is what CI
# runs first), and after one it is this repository's own copy, uploaded beside the host — the bytes that
# release was compiled with. Upstream's canary assets are replaced daily and their old URLs stop working,
# which is why a release copies the archive instead of pointing at oven-sh's tag, and why the pin a release
# writes names our asset.
#
# The pin file is generated (`nix/bun-pin-update.sh`, `bun-pin-tools.py from-entries`); this file is
# hand-written and does not change.
{ lib, stdenv, fetchurl, unzip, autoPatchelfHook }:
let
  pin = import ./bun-pin.nix;
  target = stdenv.hostPlatform.system;
  archive =
    if builtins.hasAttr target pin.archives then
      pin.archives.${target}
    else
      throw "no pinned Bun canary for ${target}; add its archive to nix/bun-pin.nix";
  source = {
    inherit (archive) url hash;
    name = archive.asset;
    version = pin.version;
  };
in
# One attrset, passed once: `stdenv.mkDerivation { … } // extra` yields a derivation whose path was already
# computed from the braces, so the extras (the phases below) would be silently dropped.
stdenv.mkDerivation (
  {
    pname = "bun-aot";
    inherit (source) version;

    # Linux archives are built for glibc and carry /lib64/ld-linux-x86-64.so.2; autoPatchelfHook rewrites
    # that and the rpath to this system's glibc, which is what lets it run here and inside a build.
    src = fetchurl {
      inherit (source) url hash name;
    };

    nativeBuildInputs = [ unzip ] ++ lib.optionals stdenv.hostPlatform.isLinux [ autoPatchelfHook ];

    # A Bun executable is its own runtime: stripping would remove the sections `--compile` appends to.
    dontStrip = true;

    unpackPhase = ''
      runHook preUnpack
      unzip -q "$src"
      runHook postUnpack
    '';

    installPhase = ''
      runHook preInstall
      mkdir -p $out/bin
      install -m755 */bun $out/bin/bun
      runHook postInstall
    '';

    meta = {
      description = "Bun with the ahead-of-time compiler (`bun build --compile --aot`)";
      homepage = "https://github.com/oven-sh/bun";
      mainProgram = "bun";
      platforms = builtins.attrNames pin.archives;
      sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    };
  }
  // lib.optionalAttrs stdenv.hostPlatform.isLinux {
    dontPatchELF = true;
    appendRunpaths = [ ];
  }
)
