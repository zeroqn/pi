# Hardened OpenViking container package

Single-machine, rootless-Podman deployment package for pinned upstream OpenViking
`v0.6.0` (`b8340cc3dbd13414f71f79cd7104233f03887222`, source tar SHA-256
`df8b3bd8cef52bf016f3bf5ca56c066b3b63c6e65dff68eede9f6934e76e1a8b`), with
VikingBot and shells removed, Landlock enforced by the launcher, a custom
default-deny seccomp profile supplied by Podman, and the approved single-machine
application hardening profile.

## Contents

| File | Purpose |
|---|---|
| `Containerfile` | Rootless-Podman build: verified upstream tar, patch series, Studio, Python venv, native artifacts, static musl launcher, shell-free runtime |
| `patches/` | Build-time patch series against `v0.6.0` (bot packaging/routes/startup/CLI/Studio removal, dropped extras, optional LiteLLM/Feishu tolerance, Studio session-delete, bot-tab, chat-composer, Classic UI switch and session announcement removal) |
| `launcher.c` | Static musl PID 1 supervisor, Landlock allowlist, raw-HTTP `--healthcheck`, `--sandbox-exec`, `--self-test` |
| `ov.conf` | Approved hardening profile template with `${ENV}` placeholders (no baked secrets, no local-embed) |
| `seccomp.json` | Podman default seccomp profile with the hardened deny block prepended (`SCMP_ACT_ERRNO`, `errnoRet: 13` / `EACCES`) |
| `run.sh` | Host-side helper for build, key generation, run, stop, logs, healthcheck |

## Build

```sh
podman build --format docker -t localhost/openviking-hardened:latest \
  -f containers/openviking/Containerfile containers/openviking
```

Build-time network is required for the pinned base images, GitHub source
archive, Debian packages, npm/cargo/PyPI build inputs and the tree-sitter
grammar preload. The build verifies the source tarball SHA-256, applies every
patch in `patches/`, runs `uv sync --locked --no-editable --reinstall-package
openviking --extra expiry` (no `uv lock`, no bot/local-embed/gemini/opengauss/
mysql/reporting extras), compiles `openviking-launcher` with `musl-gcc -static`,
and removes all shell binaries and curl from the final image.

## Prepare host state

The container runs as UID/GID `65532:65532` with a read-only root filesystem.
With rootless Podman, use `--userns=keep-id:uid=65532,gid=65532` (or prepare
ownership accordingly).

```sh
export OV_CONF_DIR="$HOME/.config/openviking-hardened"
export OV_DATA_DIR="$HOME/.local/share/openviking-hardened/data"
export OV_KEY_FILE="$OV_CONF_DIR/ov-master.key"
mkdir -p "$OV_CONF_DIR" "$OV_DATA_DIR"
umask 077
python3 -c 'import secrets; print(secrets.token_hex(32))' > "$OV_KEY_FILE"
chmod 0600 "$OV_KEY_FILE"
cp containers/openviking/ov.conf "$OV_CONF_DIR/ov.conf"
```

The key file must contain exactly 64 hex characters (32 bytes), be owned by the
invoking user, and be mode `0600`. Mount it read-only at
`/run/secrets/ov-master.key`. Back it up separately; encryption is
new-writes-only (vector DB/logs/OVPack are not covered), and losing the key
loses access to encrypted data.

Export operator-provided values (or put them in an env file
`$OV_CONF_DIR/openviking.env`; create that file with mode `0600` because it holds the root key and model API keys):

```sh
export OV_ROOT_API_KEY="ovrk_$(python3 -c 'import secrets; print(secrets.token_hex(32))')"
export OV_EMBEDDING_PROVIDER=openai
export OV_EMBEDDING_MODEL=your-embedding-model
export OV_EMBEDDING_API_BASE=https://provider.example/v1
export OV_EMBEDDING_API_KEY=...
export OV_VLM_PROVIDER=openai
export OV_VLM_MODEL=your-vlm-model
export OV_VLM_API_BASE=https://provider.example/v1
export OV_VLM_API_KEY=...
```

`ov.conf` sets `embedding.dense.dimension: 4` because the frozen offline
acceptance stub returns 4-dimensional vectors and the template must keep an
explicit integer dimension. For a real remote embedding model, change
`embedding.dense.dimension` in the mounted `ov.conf` to that model's output
dimension before first use (and keep it stable for an existing data volume).

## Run

The custom seccomp profile is a **runtime** flag and must be passed on every
run; it is not baked into the image. Copy `seccomp.json` to a host path and
pass `--security-opt seccomp=/abs/path/seccomp.json`. If Podman/crun is
upgraded, regenerate `seccomp.json` from the new Podman default profile with
the same prepended deny block.

```sh
podman run -d --name openviking-hardened \
  --read-only --tmpfs /tmp:rw,mode=1777 \
  --cap-drop=ALL \
  --security-opt no-new-privileges \
  --security-opt seccomp="$PWD/containers/openviking/seccomp.json" \
  --userns=keep-id:uid=65532,gid=65532 --user 65532:65532 \
  --publish 127.0.0.1:1933:1933 \
  --mount type=bind,src="$OV_CONF_DIR/ov.conf",dst=/app/.openviking/ov.conf,ro \
  --mount type=bind,src="$OV_KEY_FILE",dst=/run/secrets/ov-master.key,ro \
  --mount type=bind,src="$OV_DATA_DIR",dst=/data/openviking,rw \
  --env-file "$OV_CONF_DIR/openviking.env" \
  localhost/openviking-hardened:latest
```

If you export the variables in your shell instead of using an env file, add
`-e OV_ROOT_API_KEY -e OV_EMBEDDING_PROVIDER -e OV_EMBEDDING_MODEL -e
OV_EMBEDDING_API_BASE -e OV_EMBEDDING_API_KEY -e OV_VLM_PROVIDER -e
OV_VLM_MODEL -e OV_VLM_API_BASE -e OV_VLM_API_KEY` (or use `run.sh`). Only
`127.0.0.1:1933` is published; the server binds `0.0.0.0:1933` inside the
container so rootless Podman port forwarding reaches it.

`run.sh` wraps the same operations:

```sh
containers/openviking/run.sh build
containers/openviking/run.sh key
containers/openviking/run.sh run
containers/openviking/run.sh status
containers/openviking/run.sh stop
```

Rootless Podman 6.2.x does not run the image `HEALTHCHECK` automatically for
detached containers started with `podman run -d` or `./run.sh run`; `podman ps`
and `podman inspect` can stay `starting` with an empty health log. Run
`./run.sh healthcheck` (or `./run.sh status`) to execute the launcher healthcheck
on demand, or attach a systemd timer / foreground `podman run` if automatic
health checks are required. `./run.sh healthcheck` exits nonzero when unhealthy.

## Launcher

- Default mode: applies `PR_SET_NO_NEW_PRIVS` and the Landlock filesystem
  allowlist, forks/execs `/app/.venv/bin/openviking-server --host <host> --port
  <port>` (no `--with-bot`), forwards `SIGTERM`/`SIGINT`/`SIGQUIT`, and reaps
  children. The supervisor passes `OPENVIKING_SERVER_HOST` (default `0.0.0.0`)
  and the resolved port to the server, so `OPENVIKING_SERVER_PORT` moves both
  the listener and the healthcheck together.
- `--healthcheck`: raw HTTP/1.0 `GET /health` to `127.0.0.1:<port>`; exits 0 on
  HTTP 2xx. Port comes from `OPENVIKING_SERVER_PORT` or `server.port` in
  `OPENVIKING_CONFIG_FILE` (default 1933). No curl, no shell.
- `--sandbox-exec <argv...>`: applies the same Landlock domain and execs the
  command; used by the acceptance probe.
- `--self-test`: applies the domain and prints a small JSON observation.

Landlock allowlist: read+execute `/usr`, `/lib`, `/lib64`, `/app/.venv`;
read-only `/etc`, `/proc`, `/sys`, `/app`, `/run/ov-accept`, `/run/secrets`;
read-write `/data`, `/tmp`, `/app/.openviking`; read/write `/dev`. Filesystem
rights 0..14 are handled. Network port rules are intentionally unhandled
(Landlock network rules are port-only, not destination-bound); host publish
`127.0.0.1:1933` plus the container network namespace provide ingress
isolation while operator remote model endpoints and the offline loopback stub
remain reachable. `/opt/ov-accept-denied` is outside the allowlist.

## Hardening profile (`ov.conf`)

- Internal bind `0.0.0.0:1933`; publish only `127.0.0.1:1933:1933`; CORS `[]`.
- `server.auth_mode: "api_key"` with `${OV_ROOT_API_KEY}`; root key is
  control-plane only and returns 403 on tenant data APIs; user/admin keys are
  minted by account creation. `storage.meta_store` is unset, keeping the file
  account store and Argon2id API-key hashing (`encryption.api_key_hashing.enabled:
  true`).
- Local encryption provider with host key file `/run/secrets/ov-master.key`
  mounted read-only mode `0600`.
- Privacy default `auto_strict` with `restore=true`; ordinary file writes that
  exceed masking limits fail open by OpenViking design, so register sensitive
  values/rules as needed.
- MCP stays mounted at `/mcp` on loopback with API-key auth; OAuth disabled.
  Studio static UI, `/health`, `/ready`, `/docs`, `/redoc`, `/openapi.json` are
  public on the loopback publish.
- SQLite session idle auto-commit expiry enabled (`idle_backend: "sqlite"`,
  DB `/data/openviking/_system/expiry/expiry.db`, `publisher_separate_process:
  false`, in-process).
- Upload limit explicit (`server.temp_upload.shared_max_size_bytes:
  134217728`, TTL 86400 s).
- Telemetry/reporting/metrics/traces/logs/dump_body/usage_reporter/tracer off;
  gateway, parser API, connector, ingest, external compile API and private
  network fetches disabled.
- Operator-supplied remote embedding and VLM via `${ENV}` placeholders; no
  local-embed extra, no bundled model weights.

## Account creation and ACL

The root key is control-plane only and returns 403 on tenant data routes. Create
an account with ACL enabled at account creation, and keep the returned
`user_key` for tenant API and MCP calls:

```sh
curl -sS -X POST http://127.0.0.1:1933/api/v1/admin/accounts \
  -H "X-API-Key: $OV_ROOT_API_KEY" \
  -H "Content-Type: application/json" \
  -d '{"account_id":"my-account","admin_user_id":"admin","seed":"change-me","settings":{"acl":{"enabled":true}}}'
```

The response contains `user_key`. Do not use the root key for tenant data
endpoints. If an account already exists with ACL disabled, enable ACL through
the Admin API or recreate the account with `settings.acl.enabled=true`.

## Acceptance verification

```sh
cd /workspace/pi/.scratch/openviking-hardened/acceptance-checks
export OV_ACCEPT_PACKAGE_DIR=/workspace/pi/.worktrees/extensions-openviking/containers/openviking
export OV_ACCEPT_IMAGE=localhost/openviking-hardened:latest
python3 -B acceptance.py --report /tmp/ov-accept-report.json
```

The frozen acceptance suite is local to the implementation workspace at
`/workspace/pi/.scratch/openviking-hardened/acceptance-checks/`; it is not
tracked in this repository clone. If that directory is available, run the
commands above from it. Live smoke is enabled with `OV_ACCEPT_LIVE=1` after
exporting every `${VAR}` referenced by `ov.conf` with real operator credentials.
Without credentials the live checks SKIP cleanly.

## Notes

- `beautifulsoup4>=4.12.0` is promoted to core dependencies; `expiry` keeps
  `redis` installed; core API/server, Studio, git, cairo SVG support and the
  Argon2id file account store remain.
- Dropped extras: `bot`, `gemini`/`gemini-async`, `opengauss`, `mysql`,
  `reporting`, `local-embed`.
- LiteLLM and Feishu SDK (`lark-oapi`) were removed because their transitive
  dependencies (`pydantic-settings`, `websockets`) are on the frozen suite's
  bot-only dependency deny list; their imports now degrade gracefully when the
  optional packages are absent. OpenAI-compatible embedding/VLM providers remain
  supported.
- Studio now serves the next UI bundle at `/studio/`; the duplicate legacy UI
  entry (with its bot AgentPanel/chat endpoints) is retired at build time. The
  shared React client no longer exposes bot chat endpoints.
- Preset directory initialization creates the L0/L1 text summaries but does not
  seed directory embedding vectors during startup or account creation, so
  startup/readiness/account setup make zero model calls; content writes and
  vector search still work normally.
- Expiry metadata rows record each session's actual idle due time, and expiry
  identities use a percent-encoded form so the configured SQLite DB can be
  inspected directly.
