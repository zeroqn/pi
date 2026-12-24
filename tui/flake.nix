{
  description = "The Rust pi client (rpi) and the ahead-of-time pi host it drives";

  # pi's own flake pins this revision, so both trees share a nixpkgs and a toolchain.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/3ed67ec0a4d3c7ab4ae1f04f8ee8df07bfa506a2";

  # The pi tree `packages.pi` compiles: `flake = false`, so it arrives as source alone (no second nixpkgs
  # and no overlay). A working checkout is a one-line override, and no machine-specific path is baked in:
  #   nix build .#pi --override-input pi-src path:/workspace/pi/pi
  inputs.pi-src = {
    url = "github:earendil-works/pi/968e93846beaa5c881d32ed95dd8b7be072e323f";
    flake = false;
  };

  outputs =
    { self, nixpkgs, pi-src }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      forAll = nixpkgs.lib.genAttrs systems;
      pkgsFor = system: import nixpkgs { inherit system; };

      # This tree without build output. `nix build` from a plain directory copies everything it is pointed
      # at, and `target/` and `results/` are gigabytes.
      src = nixpkgs.lib.cleanSourceWith {
        src = self;
        filter =
          path: type:
          !(builtins.elem (builtins.baseNameOf path) [
            "target"
            "results"
            ".git"
          ]);
      };

      # `commit` is what `rpi --version` prints after the version. `src` above is filtered without `.git`,
      # so the build cannot ask git and the flake answers for it: the short revision, with `-dirty` when the
      # tree this flake was read from is modified. A flake that is not a git checkout has neither, and the
      # stamp is left out rather than guessed.
      # The client is linked statically on Linux (the pkgsStatic musl stdenv), so an installed `rpi`
      # carries no interpreter or libc path from this machine. Darwin has no static libc, so it stays
      # dynamic.
      clientFor =
        system:
        let
          pkgs = pkgsFor system;
        in
        (if pkgs.stdenv.hostPlatform.isLinux then pkgs.pkgsStatic else pkgs).callPackage ./nix/package.nix {
          inherit src;
          commit = self.dirtyShortRev or self.shortRev or null;
        };

      # The extensions repository this flake's `tui/` sits in — the parent of the flake's own source, which a
      # flake cannot reach through `self` (self is `tui/`). Everything a build does not read back is filtered
      # out, `tui/` included: the host needs `builtins/` and the root `package.json`/`bun.lock`.
      extensionsSource = nixpkgs.lib.cleanSourceWith {
        src = ../.;
        filter =
          path: type:
          !(builtins.elem (builtins.baseNameOf path) [
            "node_modules"
            "vendor"
            "target"
            "results"
            ".git"
            ".scratch"
            "tui"
          ]);
      };

      # The hash `nix/pi-local.nix` needs for the extensions' Bun dependency tree: `bun.lock` has no importer
      # in nixpkgs, so it is one fixed output. `nix build .#pi` reports the hash while this is a fake one.
      # Re-derive it whenever `bun.lock` moves **or `nix/bun-pin.nix` moves**: the installed tree is a function
      # of the Bun version too (measured 2026-12-15: canary-20261215 produced a different tree from
      # canary-20261208, with the same `bun.lock`). A fixed output is identified by the hash it declares, so a
      # stale one quietly keeps handing the build the previous tree.
      bunDepsHash = "sha256-VEgC/yS29N+GMEhqTuOyI1pLUREohqqB22duBNJtkrk=";

      # The AOT host this flake compiles: pi from the `pi-src` input, this tree's extensions compiled in by
      # `nix/aot-host.sh --plugins`. A working pi checkout is a one-line override:
      #   nix build .#pi --override-input pi-src path:/workspace/pi/pi
      hostFor =
        system:
        (pkgsFor system).callPackage ./nix/pi-local.nix {
          runtime = runtimeFor system;
          piSource = pi-src;
          onnxruntime = (pkgsFor system).onnxruntime;
          onnxruntimeShim = if hasShim system then shimFor system else null;
          inherit extensionsSource bunDepsHash;
        };

      # AOT needs a Bun with `--aot`; see nix/runtime.nix for why that is a canary build.
      runtimeFor = system: (pkgsFor system).callPackage ./nix/runtime.nix { };

      # The monty worker `builtin:code-mode`'s `python` tool spawns, so a shell entered here can run cells
      # without inheriting a worker from outside. `nix/monty.nix` carries the pin and the protocol pairing
      # (worker 1.7.0 serves clients 1.5.0 and up; the extensions' client is 1.6.0).
      #
      # The upstream package is `monty-linux-x64-gnu` alone, so the list is written out as for the shim
      # above — evaluating it on another platform is the failure this avoids, and a worker that cannot run
      # there would only be a wrong `MONTY_BIN`.
      hasMonty = system: builtins.elem system [ "x86_64-linux" ];
      montyFor = system: (pkgsFor system).callPackage ./nix/monty.nix { };

      # The ONNX Runtime ABI shim the vendored `onnxruntime-node` binding in
      # `../packages/onnxruntime-node` is loaded against; see nix/onnxruntime-shim/default.nix. The host
      # embeds the canary Bun above (>= 1.4), so Magic Context's local embeddings take the native path.
      shimFor = system: (pkgsFor system).callPackage ./nix/onnxruntime-shim { };

      # That binding is vendored for `linux/x64` alone (`../packages/onnxruntime-node/bin/napi-v6/linux/x64`)
      # and `nix/onnxruntime-shim/default.nix` declares the same one platform, so the shim exists nowhere
      # else. The list is written here rather than read from the declared `meta.platforms`, because
      # *evaluating* the package on another platform is the failure this avoids: nixpkgs refuses it while the
      # derivation is built — `Refusing to evaluate package 'onnxruntime-shim-1.24.3' … because it is not
      # available on the requested hostPlatform` — before any attribute of it can be inspected, which is how
      # an `aarch64-linux` dev shell broke once the shim entered it. That platform's release leg is gone, but
      # this dev shell is still evaluated on arm64, so the list stays. Keep the two in step.
      hasShim = system: builtins.elem system [ "x86_64-linux" ];

      # A release script under its own name, so `nix develop --command <name>` finds it.
      scriptFor =
        system:
        name: extension:
        let
          pkgs = pkgsFor system;
        in
        pkgs.stdenvNoCC.mkDerivation {
          name = nixpkgs.lib.removeSuffix extension name;
          src = ./. + "/nix/${name}";
          dontUnpack = true;
          installPhase = "install -Dm755 $src $out/bin/${nixpkgs.lib.removeSuffix extension name}";
        };

      # The client lane's shell: Rust, cargo and the client's release script, and nothing that builds the
      # AOT host or fetches the Bun pin (`nix/bun-pin.nix`). `tui-release.yml` tests and stages the client
      # here, so a client release never depends on the host's Bun pin. `nix develop` keeps the full shell.
      clientShellFor =
        system:
        let
          pkgs = pkgsFor system;
        in
        pkgs.mkShell {
          name = "pi-tui-client";
          packages = [
            pkgs.cargo
            pkgs.rustc
            pkgs.rustfmt
            pkgs.clippy
            pkgs.git
            (scriptFor system "tui-release.sh" ".sh")
          ];
        };

      devShellFor =
        system:
        let
          lib = nixpkgs.lib;
          pkgs = pkgsFor system;
          runtime = runtimeFor system;
          shim = shimFor system;
          monty = montyFor system;
          # What Magic Context's native embeddings need in the environment of whatever launches pi: the
          # shim's directory on `LD_LIBRARY_PATH` (the one place the binding's `NEEDED libonnxrtabi24.so.1`
          # is satisfied, plus libstdc++/libgcc_s for its other needs) and the *real* library's directory in
          # `ONNXRUNTIME_LIB_PATH`, which the shim forwards to. Both are read by a *process* at start, so they
          # belong in the environment and not in an extension. Empty where there is no shim: the vendored
          # binding is `linux/x64`, so another platform has nothing to satisfy.
          embeddingExports = lib.optionalString (hasShim system) ''
            export ONNXRUNTIME_LIB_PATH="${pkgs.onnxruntime}/lib"
            export LD_LIBRARY_PATH="${shim}/lib:${pkgs.stdenv.cc.cc.lib}/lib''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
          '';
          script = scriptFor system;

          # The host this shell points at: `.#pi`, the pinned pi (1.11.0) with `nix/pi-channel.patch` and
          # this tree's builtins compiled in. It is a package below, so `pi` on PATH is that host, `pi-dev`
          # is the same binary, and `PI_TUI_HOST` names it — one host, one version, whatever `pi` the caller
          # happens to have. Entering the shell realises it: an AOT compile of the extensions, no Rust and
          # no npm, only when its derivation has no store path yet (this tree's `builtins/`, the plugin list
          # or its nix files). The client is still the tree's own `cargo build`, which is the loop that
          # wants the fast path.
          #
          # The tree lane — `just pi-dev` -> `results/pi` — is the pi *checkout* lane: that host is the
          # checkout's version and is launched by path, not by these names.
          host = hostFor system;

          # Each command reads `PI_TUI_TREE`, the absolute tree path the hook below resolves once, and falls
          # back to `tui-tree` where that hook did not run (`nix develop --command` on older Nix). Each
          # fails with the recipe that would build what it cannot find, never with a stale copy.
          tuiTree = script "tui-tree.sh" ".sh";
          rpiDev = pkgs.writeShellScriptBin "rpi-dev" ''
            tree="''${PI_TUI_TREE:-}"
            [ -n "$tree" ] || tree="$(${tuiTree}/bin/tui-tree)" || exit 127
            if [ ! -x "$tree/target/release/rpi" ]; then
              echo "rpi-dev: no client at $tree/target/release/rpi — run 'just rpi-dev'" >&2
              exit 127
            fi
            # The host this client drives is the shell's `.#pi`, never the caller's `pi`: the wrapper at
            # `${host}/bin/pi` names its own package.json, so its version and assets are the pinned
            # release's whatever `PI_PACKAGE_DIR` the launching environment carries.
            export PI_TUI_HOST="${host}/bin/pi --mode rpc"
            exec "$tree/target/release/rpi" "$@"
          '';
          # The same host under the name this tree's docs and Justfile use.
          piDev = pkgs.writeShellScriptBin "pi-dev" "exec ${host}/bin/pi \"\$@\"";

        in
        pkgs.mkShell {
          name = "pi-tui";

          # An attribute, not only a `shellHook` export: the derivation's environment is the reliable one, and
          # a script in a shell must find the runtime too. (Measured 2026-12-03 on nix 2.34.9, `--command` does
          # run the hook as well — older Nix did not — so this is the belt to the hook's braces.)
          PI_TUI_RUNTIME = "${runtime}/bin/bun";

          packages = [
            pkgs.cargo
            pkgs.rustc
            pkgs.rustfmt
            pkgs.clippy
            # The Justfile beside this flake: `just rpi`/`just pi` (nix) and `just rpi-dev`/`just pi-dev` (this tree).
            pkgs.just
            pkgs.nodejs_22
            pkgs.git
            pkgs.python3
            # What the hook below hands the interactive shell over to, and what `nix develop -c fish` runs.
            pkgs.fish
            pkgs.unzip
            pkgs.jq
            pkgs.patchelf
            pkgs.pkg-config
            pkgs.cacert
            pkgs.curl
            pkgs.openssl
            runtime
            (script "aot-host.sh" ".sh")
            (script "aot-release.sh" ".sh")
            (script "tui-release.sh" ".sh")
            (script "aot-smoke.sh" ".sh")
            (script "onnxruntime-check.sh" ".sh")
            (script "bun-pin-update.sh" ".sh")
            (script "bun-pin-tools.py" ".py")
            # The tree resolver the hook and the `-dev` commands read: one directory, not a search of
            # whatever `target` happens to be near the caller.
            (script "tui-tree.sh" ".sh")
            # The host, and the tree lane's two commands.
            host
            rpiDev
            piDev
          ]
          # Appended rather than placed in the list above: `lib.optional` answers a *list*, so as a list
          # element it became a nested list, which nixpkgs 26.05 warns about and will refuse. What Magic
          # Context's native embeddings load: the shim's directory the loader is fed, and the real ONNX
          # Runtime it forwards to (both exported below), on the one platform that has a shim. The monty
          # worker follows for its one platform: `monty` on PATH too, beside `MONTY_BIN`.
          ++ lib.optional (hasShim system) shim
          ++ lib.optional (hasMonty system) monty;

          shellHook = ''
            # Magic Context's local embeddings are native on this host — it embeds the canary Bun above,
            # which is >= 1.4 — and what they load is the binding `../packages/onnxruntime-node` ships.
            # Two exports are the whole contract, and both are needed by the *launching* environment:
            # glibc reads LD_LIBRARY_PATH at program start, and the shim reads its target in the same
            # process. `LD_LIBRARY_PATH` names the shim's directory (the one place the binding's
            # `NEEDED libonnxrtabi24.so.1` can be satisfied) and libstdc++/libgcc_s for the binding's
            # other needs; `ONNXRUNTIME_LIB_PATH` names the *real* library's directory — the flake's own
            # `onnxruntime`, never the shim itself, which the shim refuses rather than absorbs.
            #
            # Set, not defaulted, unlike PI_REPO below: an inherited `ONNXRUNTIME_LIB_PATH` may name a
            # library built against a glibc this shell's host cannot load, and the shim answers that with
            # `_exit(1)` — which takes the whole pi process with it the first time an embedding runs.
            ${embeddingExports}

            # A per-shell TMPDIR is a cold cache every time. `nix develop` makes
            # `$XDG_CACHE_HOME/tmp/nix-shell.XXXXXX`, and the host's extension loader compiles TypeScript
            # through caches under TMPDIR — so a fresh shell re-compiles them: measured 56.3 s to answer
            # `get_state` on a cold shell against 11.6 s with the cache the previous shell left. One stable
            # directory keeps the caches across shells; it is ours, not the build's, so nothing else
            # depends on it.
            export TMPDIR="''${PI_TUI_TMPDIR:-''${XDG_CACHE_HOME:-$HOME/.cache}/rpi}"
            mkdir -p "$TMPDIR"

            # The tree this shell belongs to, resolved once and then absolute: `nix/tui-tree.sh` looks up for
            # `extensions/tui/flake.nix` — this flake — from the caller's `$PWD` and its parents, and prints
            # the directory it found. Nothing else reads `$PWD` again: `PI_TUI_TREE` is what the exports
            # below and `rpi-dev`/`pi-dev` derive from, so both `-dev` commands work from any directory once
            # this shell is entered. A nix evaluation cannot name this directory itself — a flake's `self`
            # is its store copy — which is why the hook is where it becomes known.
            PI_TUI_TREE="$(tui-tree 2>/dev/null || true)"
            export PI_TUI_TREE
            if [ -n "$PI_TUI_TREE" ]; then
              # The pi tree the host is built from: this checkout's sibling, or set PI_REPO first.
              export PI_REPO="''${PI_REPO:-$(cd "$PI_TUI_TREE/../../pi" 2>/dev/null && pwd || true)}"
              # The extensions repository this flake's `tui/` sits in — what `onnxruntime-check` reads the
              # vendored member and the Magic Context chunk from.
              export PI_TUI_EXTENSIONS="''${PI_TUI_EXTENSIONS:-$(cd "$PI_TUI_TREE/.." 2>/dev/null && pwd || true)}"
              export PI_TUI_OUT="''${PI_TUI_OUT:-$PI_TUI_TREE/results/pi}"
            fi

            # The store wrappers set PI_PACKAGE_DIR themselves. The unwrapped checkout host instead
            # inherits the shell's value, so point it at its own assets or clear the caller's override.
            if [ -n "''${PI_TUI_OUT:-}" ] && [ -f "$PI_TUI_OUT/package.json" ]; then
              if [ -n "''${PI_PACKAGE_DIR-}" ] && [ "$PI_PACKAGE_DIR" != "$PI_TUI_OUT" ]; then
                echo "pi-tui: ignoring inherited PI_PACKAGE_DIR=$PI_PACKAGE_DIR; the checkout host is $PI_TUI_OUT"
              fi
              export PI_PACKAGE_DIR="$PI_TUI_OUT"
            elif [ -n "''${PI_PACKAGE_DIR-}" ]; then
              echo "pi-tui: ignoring inherited PI_PACKAGE_DIR=$PI_PACKAGE_DIR; no host is built at ''${PI_TUI_OUT:-<none>}"
              unset PI_PACKAGE_DIR 2>/dev/null || true
            fi

            # The worker `builtin:code-mode` spawns for a cell, and set rather than defaulted, like the
            # ONNX exports above: a worker and its client reject each other over a protocol version, so
            # the pair this shell names is the pair it runs. `nix develop` keeps the caller's environment
            # and a session manager exports `MONTY_BIN` into every pane it starts, which is how an older
            # worker outlived a newer pin — the inherited value is reported when it differs, and then
            # replaced. A run that wants another worker sets it on the command:
            # `nix develop -c MONTY_BIN=… rpi-dev`.
            ${lib.optionalString (hasMonty system) ''
              if [ -n "''${MONTY_BIN-}" ] && [ "$MONTY_BIN" != "${monty}/bin/monty" ]; then
                echo "pi-tui: ignoring inherited MONTY_BIN=$MONTY_BIN; this shell pins ${monty}/bin/monty"
              fi
              export MONTY_BIN="${monty}/bin/monty"
            ''}

            # The host a client run by path drives (`./target/release/rpi`): this shell's `.#pi`, which is
            # `pi` on PATH as well, so a client started either way drives the same host. The line is one
            # argv: the client adds no mode of its own. `PI_TUI_OUT` stays the tree lane's output, for a
            # host built from the pi checkout by `just pi-dev`.
            export PI_TUI_HOST="''${PI_TUI_HOST:-${host}/bin/pi --mode rpc}"

            echo "pi-tui: bun $("$PI_TUI_RUNTIME" --version), node $(node --version)"
            echo "pi-tui: PI_TUI_TREE=''${PI_TUI_TREE:-<none>} PI_TUI_OUT=''${PI_TUI_OUT:-<unset>} PI_REPO=''${PI_REPO:-<unset>}"
            echo "pi-tui: pi & pi-dev -> ${host}/bin/pi ($(${host}/bin/pi --version 2>/dev/null || echo '?'))"
            if [ -n "$PI_TUI_TREE" ]; then
              echo "pi-tui: rpi-dev -> $PI_TUI_TREE/target/release/rpi; tree lane (pi checkout) -> $PI_TUI_TREE/results/pi/pi (just rpi-dev | just pi-dev)"
            else
              echo "pi-tui: no tui tree found — set PI_TUI_TREE; rpi-dev resolves it when it runs"
            fi
            echo "pi-tui: MONTY_BIN=''${MONTY_BIN:-<unset>} PI_PACKAGE_DIR=''${PI_PACKAGE_DIR:-<none>}"
            echo "pi-tui: PI_TUI_HOST=''${PI_TUI_HOST:-<none — run 'just pi-dev'>}"
            echo "pi-tui: just | aot-host | aot-release | tui-release | aot-smoke | onnxruntime-check | bun-pin-update | cargo build"

            # The interactive shell is fish. `nix develop` has no knob for this: it runs nixpkgs'
            # bashInteractive and overrides `SHELL` in the environment it builds (nix's src/nix/develop.cc),
            # and stdenv's setup exports `SHELL` again, so a `SHELL` attribute here is ignored. This hook is
            # therefore the only place left, and it runs *inside* that bash. `$-` carries `i` only when the
            # bash nix started is interactive (it is started without `-c` and reads a terminal); `nix develop
            # -c` instead runs this same script non-interactively and then execs its command, so a command
            # keeps bash. Note the trade a fish shell makes: stdenv's exported bash functions (`genericBuild`,
            # `buildPhase`) exist only in bash — use `nix develop -c bash` or `--phase build` for those.
            case $- in
              *i*)
                # `SHELL` names the shell you are in, not the bash nix started.
                export SHELL=${pkgs.fish}/bin/fish
                exec ${pkgs.fish}/bin/fish
                ;;
            esac
          '';
        };
    in
    {
      # The release artifacts of nix/manifest.nix, installed without compiling anything, and the source
      # build of the client. `pi` and `rpi` compile here; their `-prebuilt` names appear only for a released
      # platform.
      packages = forAll (
        system:
        let
          pkgs = pkgsFor system;
          # A shim only where one exists: `nix/prebuilt.nix` leaves the embeddings' exports out of the
          # wrapper when it is `null` (see `hasShim`), so a host on another platform names no package that
          # would not evaluate.
          prebuilt = pkgs.callPackage ./nix/prebuilt.nix {
            onnxruntimeShim = if hasShim system then shimFor system else null;
          };
          manifest = import ./nix/manifest.nix;
          manifestTui = import ./nix/manifest-tui.nix;
          released = manifest.${system} or { };
          releasedTui = manifestTui.${system} or { };
        in
        {
          # The host compiled here and the client built here; the two `-prebuilt` names are the release
          # artifacts, downloaded and installable without a compile.
          pi = hostFor system;
          rpi = clientFor system;
          # `.#` is the host, the same thing `apps.default` runs; the client is `.#rpi`.
          default = hostFor system;
          bun-aot = runtimeFor system;
        }
        // nixpkgs.lib.optionalAttrs (hasShim system) {
          # The ABI shim `.#pi-prebuilt`'s wrapper exports, and what `onnxruntime-check` runs against.
          onnxruntime-shim = shimFor system;
        }
        // nixpkgs.lib.optionalAttrs (released ? piAot) {
          pi-prebuilt = prebuilt.mkPiAot released.piAot;
        }
        // nixpkgs.lib.optionalAttrs (releasedTui ? piTui) {
          # The client's own stream: released independently of pi, see nix/manifest-tui.nix.
          rpi-prebuilt = prebuilt.mkPiTui releasedTui.piTui;
        }
      );

      devShells = forAll (system: {
        default = devShellFor system;
        client = clientShellFor system;
      });

      apps = forAll (system: {
        default = {
          type = "app";
          program = "${(hostFor system)}/bin/pi";
          meta.description = "pi, compiled ahead of time with this repository's extensions built in";
        };
        rpi = {
          type = "app";
          program = "${(clientFor system)}/bin/rpi";
          meta.description = "The Rust pi client, without the wrapper";
        };
        pi = {
          type = "app";
          program = "${(hostFor system)}/bin/pi";
          meta.description = "pi, compiled ahead of time with this repository's extensions built in";
        };
      });

      formatter = forAll (system: (pkgsFor system).nixfmt-rfc-style);
    };
}
