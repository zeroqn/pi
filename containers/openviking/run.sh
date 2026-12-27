#!/usr/bin/env bash
# Host-side helper for the hardened OpenViking package (rootless Podman only).
set -euo pipefail

PKG_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IMAGE="${OV_IMAGE:-localhost/openviking-hardened:latest}"
NAME="${OV_NAME:-openviking-hardened}"
CONF_DIR="${OV_CONF_DIR:-$HOME/.config/openviking-hardened}"
DATA_DIR="${OV_DATA_DIR:-$HOME/.local/share/openviking-hardened/data}"
KEY_FILE="${OV_KEY_FILE:-$CONF_DIR/ov-master.key}"
OV_CONF="${OV_CONF:-$CONF_DIR/ov.conf}"
ENV_FILE="${OV_ENV_FILE:-$CONF_DIR/openviking.env}"
UID_GID="${OV_UID_GID:-65532}"

usage() {
  cat <<EOF
usage: $0 <build|key|run|stop|status|healthcheck|logs>
Environment: OV_IMAGE, OV_NAME, OV_CONF_DIR, OV_DATA_DIR, OV_KEY_FILE, OV_CONF, OV_ENV_FILE
EOF
}

cmd_build() {
  podman build --format docker -t "$IMAGE" -f "$PKG_DIR/Containerfile" "$PKG_DIR"
}

cmd_key() {
  mkdir -p "$CONF_DIR" "$DATA_DIR"
  if [[ ! -f "$KEY_FILE" ]]; then
    umask 077
    python3 -c 'import secrets; print(secrets.token_hex(32))' > "$KEY_FILE"
  fi
  chmod 0600 "$KEY_FILE"
  echo "key ready: $KEY_FILE (mode $(stat -c '%a' "$KEY_FILE" 2>/dev/null || echo unknown))"
  if [[ ! -f "$OV_CONF" ]]; then
    cp "$PKG_DIR/ov.conf" "$OV_CONF"
    echo "copied template config: $OV_CONF"
  fi
}

env_args() {
  local -a args=()
  if [[ -f "$ENV_FILE" ]]; then
    args+=(--env-file "$ENV_FILE")
  else
    local v
    for v in OV_ROOT_API_KEY OV_EMBEDDING_PROVIDER OV_EMBEDDING_MODEL \
             OV_EMBEDDING_API_BASE OV_EMBEDDING_API_KEY \
             OV_VLM_PROVIDER OV_VLM_MODEL OV_VLM_API_BASE OV_VLM_API_KEY; do
      if [[ -n "${!v:-}" ]]; then
        args+=(-e "$v")
      fi
    done
  fi
  printf '%s\n' "${args[@]}"
}

cmd_run() {
  cmd_key
  if [[ ! -f "$ENV_FILE" && -z "${OV_ROOT_API_KEY:-}" ]]; then
    echo "missing credentials: create $ENV_FILE (chmod 600) or export the OV_* variables" >&2
    exit 2
  fi
  local -a envs=()
  while IFS= read -r line; do
    [[ -n "$line" ]] && envs+=("$line")
  done < <(env_args)
  podman rm -f "$NAME" >/dev/null 2>&1 || true
  podman run -d --name "$NAME" \
    --read-only --tmpfs /tmp:rw,mode=1777 \
    --cap-drop=ALL \
    --security-opt no-new-privileges \
    --security-opt "seccomp=$PKG_DIR/seccomp.json" \
    --userns="keep-id:uid=$UID_GID,gid=$UID_GID" --user "$UID_GID:$UID_GID" \
    --publish 127.0.0.1:1933:1933 \
    --mount "type=bind,src=$OV_CONF,dst=/app/.openviking/ov.conf,ro" \
    --mount "type=bind,src=$KEY_FILE,dst=/run/secrets/ov-master.key,ro" \
    --mount "type=bind,src=$DATA_DIR,dst=/data/openviking,rw" \
    "${envs[@]}" \
    "$IMAGE"
  echo "started $NAME on 127.0.0.1:1933"
}

cmd_stop() { podman rm -f "$NAME"; }
cmd_status() {
  podman inspect --format 'status={{.State.Status}} health={{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}} user={{.Config.User}} rootfs_ro={{.HostConfig.ReadonlyRootfs}}' "$NAME"
  podman exec "$NAME" /usr/local/bin/openviking-launcher --healthcheck && echo "healthcheck: ok" || echo "healthcheck: failed"
}
cmd_healthcheck() {
  podman exec "$NAME" /usr/local/bin/openviking-launcher --healthcheck && echo "healthcheck: ok" || { echo "healthcheck: failed" >&2; return 1; }
}
cmd_logs() { podman logs -f "$NAME"; }

case "${1:-}" in
  build) cmd_build ;;
  key) cmd_key ;;
  run) cmd_run ;;
  stop) cmd_stop ;;
  status) cmd_status ;;
  healthcheck) cmd_healthcheck ;;
  logs) cmd_logs ;;
  *) usage; exit 2 ;;
esac
