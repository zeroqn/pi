# The AOT pi host, compiled by this derivation rather than downloaded: pi's own source tree, its npm
# dependencies from `package-lock.json` (via `importNpmLock`, no hand-written hash), the model catalogue the
# revision pins, and this repository's extensions compiled in by `nix/aot-host.sh --compile-only --plugins`.
#
# `aot-host.sh` is called, not reimplemented: the dev lane (`just pi-dev`) and this package then stage the
# plugins, compile, copy the assets and patch the interpreter through one file, so the two cannot drift.
#
# The one hash to write is `bunDepsHash`: the extensions workspace installs with Bun (`bun.lock`), and nixpkgs
# has no lock importer for it. Set it from the first build's error (`nix build .#pi`). It moves when `bun.lock`
# moves and when the pinned Bun changes: the install tree is a function of both.
{
  lib,
  stdenv,
  stdenvNoCC,
  fetchurl,
  importNpmLock,
  nodejs_22,
  patchelf,
  bunDepsHash ? lib.fakeHash,
  # The canary Bun from `nix/runtime.nix`: the only Bun with `--compile --aot`.
  runtime,
  # The pi tree (`pi-src`, `flake = false`) and this repository, without build output.
  piSource,
  extensionsSource,
  # Magic Context's embeddings: the same two exports the downloaded host's wrapper carries, on the one
  # platform whose shim exists (`nix/embedding-exports.nix` is the authority for both).
  onnxruntime ? null,
  onnxruntimeShim ? null,
}:

let
  nodejs = nodejs_22;
  packageJson = lib.importJSON (piSource + "/packages/coding-agent/package.json");
  # The typed catalogue whose bytes the revision hashes; `build:offline` refuses to build without it.
  catalogPin = lib.importJSON (piSource + "/nix/model-catalog.json");
  modelCatalog = fetchurl {
    name = "pi-model-catalog.json";
    url = "https://pi.dev/api/models/revisions/${catalogPin.revision}?types=chat,image,classifier";
    # The pin is `sha256-<hex>`, and Nix's SRI form wants base64: hand the hex to the legacy attribute.
    sha256 = lib.removePrefix "sha256-" catalogPin.revision;
  };

  # pi's dist and its node_modules: the same build `npm run build:offline` performs, with the lockfile's deps.
  piBuilt = stdenv.mkDerivation {
    pname = "pi-built";
    inherit (packageJson) version;
    src = piSource;
    # pi's rpc mode carries no generic extension-UI request without this patch: our client's questionnaire
    # and `ask-user-question` both ride it (ADR 0012). One tracked file, applied here for `.#pi` and by
    # `aot-release.sh` for a released tarball, so the two hosts cannot disagree.
    #
    # The tool-bridge patch hooks `pi.registerTool` so every extension's tools are published automatically;
    # the tool-bridge reader prefers explicit publications, so existing manual publishers keep winning.
    #
    # The third is a build fix, not a delta in behaviour: Bun 1.5.0's `--aot` implies a type check that reads
    # pi's root `tsconfig.json`, where a wildcard `*.json` declaration turns every generated model catalog
    # into `unknown`. Excluding that one declaration lets the check see the JSON's inferred type, which is
    # the program pi's own build already uses (`tsconfig.build.json` excludes `src/**/*.d.ts`).
    patches = [
      ./pi-channel.patch
      ./pi-tool-bridge.patch
      ./pi-aot-tsconfig.patch
    ];
    npmDeps = importNpmLock { npmRoot = piSource; };
    npmRebuildFlags = [ "--ignore-scripts" ];
    nativeBuildInputs = [
      nodejs
      importNpmLock.npmConfigHook
    ];
    buildPhase = ''
      runHook preBuild
      node packages/ai/scripts/hydrate-model-catalog.ts ${modelCatalog}
      npm run build:offline
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      mkdir -p $out
      cp -R . $out
      runHook postInstall
    '';
    # An input to the compile below, never a runnable artifact: no strip, no patch, no fixup.
    dontFixup = true;
  };

  embeddingExports =
    if onnxruntimeShim == null then
      ""
    else
      import ./embedding-exports.nix {
        inherit lib stdenv onnxruntime;
        inherit onnxruntimeShim;
      };

  # The extensions' Bun dependencies, one fixed output: `bun install` needs the registry, which only a fixed
  # output may reach. Only the `node_modules` trees are installed, so an edit to a plugin's source leaves the
  # hash alone; a change to `bun.lock` does not, and neither does a change to the pinned Bun.
  extensionDeps = stdenvNoCC.mkDerivation {
    pname = "pi-tui-extension-deps";
    inherit (packageJson) version;
    src = extensionsSource;
    nativeBuildInputs = [ runtime ];
    dontFixup = true;
    outputHashMode = "recursive";
    outputHash = bunDepsHash;
    buildPhase = ''
      runHook preBuild
      export HOME=$TMPDIR
      ${runtime}/bin/bun install --frozen-lockfile --ignore-scripts
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      mkdir -p $out
      for modules in node_modules builtins/*/node_modules packages/*/node_modules; do
        [ -d "$modules" ] || continue
        mkdir -p "$out/$(dirname "$modules")"
        cp -R "$modules" "$out/$modules"
      done
      runHook postInstall
    '';
  };
in
stdenvNoCC.mkDerivation {
  pname = "pi";
  inherit (packageJson) version;

  nativeBuildInputs = [
    runtime
    nodejs
    patchelf
  ];

  # No `src`: the tree arrives as the `piBuilt` and `extensionDeps` inputs, and `aot-host.sh` writes `$out`.
  dontUnpack = true;
  # The executable is its own runtime: nothing may touch it after the compile.
  dontStrip = true;
  dontPatchELF = true;
  dontPatchShebangs = true;
  dontFixup = true;

  buildPhase = ''
    runHook preBuild

    export HOME=$TMPDIR
    export PI_TUI_RUNTIME=${runtime}/bin/bun
    export PI_REPO=$TMPDIR/pi
    export PI_TUI_EXTENSIONS=$TMPDIR/extensions

    cp -R ${piBuilt} "$PI_REPO"
    chmod -R u+w "$PI_REPO"

    # What `aot-host.sh --plugins` stages: the `builtins/` entries the list names, the root install tree (the
    # script links it as the stage's own `node_modules`, and without it looks for a `package.json` to install
    # from), each package's `node_modules` beside it, and a `packages/` directory (the script checks for one;
    # nothing in the list lives under it).
    mkdir -p "$PI_TUI_EXTENSIONS/packages" "$PI_TUI_EXTENSIONS/builtins"
    cp -R ${extensionsSource}/builtins/. "$PI_TUI_EXTENSIONS/builtins/"
    chmod -R u+w "$PI_TUI_EXTENSIONS/builtins"
    ln -s ${extensionDeps}/node_modules "$PI_TUI_EXTENSIONS/node_modules"
    for modules in ${extensionDeps}/builtins/*/node_modules; do
      package="$(basename "$(dirname "$modules")")"
      ln -s "$modules" "$PI_TUI_EXTENSIONS/builtins/$package/node_modules"
    done

    # The release layout: `pi` with the assets it reads beside itself. `aot-host.sh` checks the pair itself
    # (`PI_PACKAGE_DIR` + `--version`), so a run that compiled and staged nothing would fail here.
    bash ${./aot-host.sh} --compile-only --plugins \
      --plugins-list ${./aot-plugins.txt} \
      --out "$TMPDIR/host"

    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    # The same store layout `nix/prebuilt.nix` installs, so `.#pi` and `.#pi-prebuilt` are interchangeable:
    # the executable in `libexec`, the assets it reads in `share`, and a `bin/pi` that points
    # `PI_PACKAGE_DIR` at the second — the one-artifact rule as a store layout.
    mkdir -p $out/libexec/pi $out/share/pi $out/bin
    install -Dm755 "$TMPDIR/host/pi" $out/libexec/pi/pi
    for asset in package.json README.md CHANGELOG.md docs examples theme assets export-html photon_rs_bg.wasm native; do
      [ -e "$TMPDIR/host/$asset" ] && cp -R "$TMPDIR/host/$asset" $out/share/pi/
    done
    cat > $out/bin/pi <<WRAPPER
#!/bin/sh
export PI_PACKAGE_DIR="$out/share/pi"
${embeddingExports}exec "$out/libexec/pi/pi" "\$@"
WRAPPER
    chmod +x $out/bin/pi
    runHook postInstall
  '';

  # `nix/aot-smoke.sh`'s first two gates, run on every build: the executable reports the version staged
  # beside it, and it answers `get_state` over `--mode rpc`.
  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    # `bash`, not the script's own shebang: `dontPatchShebangs` leaves `#!/usr/bin/env bash` unreachable.
    bash ${./aot-smoke.sh} --host "$out" --expect "${packageJson.version}"
    runHook postInstallCheck
  '';

  meta = {
    description = "pi ${packageJson.version}, compiled ahead of time with this repository's extensions built in";
    homepage = "https://pi.dev";
    license = lib.licenses.mit;
    mainProgram = "pi";
  };
}
