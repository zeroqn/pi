# The monty worker behind `builtin:code-mode`'s `python` tool, from the published release rather than
# compiled. Ported from `shell/flake.nix`'s `montyBin` (this flake is standalone: it cannot import that one).
#
# Pair it with the same *release* of the JS client: client and worker reject each other over a protocol
# version (`monty_proto::PROTOCOL_VERSION`), and the rule is one-directional — a worker serves any client
# whose protocol is at least its minimum. The release pinned here speaks protocol 9 and serves 7
# (`crates/monty-proto/src/lib.rs` at v1.7.0), so it drives every client from 1.5.0 up; the extensions'
# client is `@pydantic/monty` 1.6.0 (protocol 8) in `packages/{code-mode,rlm,skill-bridge}` and `bun.lock`,
# measured to run both `1 + 1` and the 1.7.0-only `statistics.mean` on this worker. A client older than
# 1.5.0 (protocol 6) is refused with `server supports protocol versions 7 to 9`. Do not substitute
# `.#monty` from the local checkout in `/workspace/pi/monty` — it speaks protocol 3.
#
# The hash is the published `@pydantic/monty-linux-x64-gnu` npm tarball of that release (the same worker
# binary ships inside the PyPI runtime wheel). `fetchurl`, not `fetchzip`: the recorded hash is the
# tarball's own, and stdenv unpacks the single `package/` root for us.
#
# Upstream builds for plain glibc, so its `PT_INTERP` names `/lib64/ld-linux-x86-64.so.2`, which exists in
# no nix store: `autoPatchelfHook` rewrites the interpreter and the RPATH onto this system's glibc and
# libgcc_s, which is the whole patch.
{ lib, stdenv, fetchurl, autoPatchelfHook, glibc }:

stdenv.mkDerivation {
  pname = "monty-bin";
  version = "1.7.0";

  src = fetchurl {
    url = "https://registry.npmjs.org/@pydantic/monty-linux-x64-gnu/-/monty-linux-x64-gnu-1.7.0.tgz";
    hash = "sha256-n+SqEkMgLA0PKhP6YgBrVNgvgxUn6wGcL+YizyulObo=";
  };

  nativeBuildInputs = [ autoPatchelfHook ];
  buildInputs = [
    glibc
    stdenv.cc.cc.lib # libgcc_s
  ];

  # The tarball also carries the napi addon (`monty.linux-x64-gnu.node`); only the interpreter is wanted.
  installPhase = ''
    runHook preInstall
    install -Dm755 monty $out/bin/monty
    runHook postInstall
  '';

  meta = {
    description = "Sandboxed Python interpreter written in Rust (upstream release, nix-patched)";
    homepage = "https://github.com/pydantic/monty";
    license = lib.licenses.mit;
    mainProgram = "monty";
    platforms = [ "x86_64-linux" ];
  };
}
