#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ -f .env ]]; then
  set -a
  # shellcheck disable=SC1091
  source .env
  set +a
fi

BACKEND_DIR="${KOLIBRI_LOCAL_BACKEND_DIR:-/Users/kolibri/Downloads/qwen_free_cli_local_bridge_fixed_v4}"
BACKEND_HOST="${KOLIBRI_LOCAL_BACKEND_HOST:-127.0.0.1}"
BACKEND_PORT="${KOLIBRI_LOCAL_BACKEND_PORT:-8788}"
BACKEND_KEY="${UPSTREAM_API_KEY:-local-proxy-key-2026}"

mkdir -p local-data
LOG="$ROOT/local-data/local-backend.log"
PID_FILE="$ROOT/local-data/local-backend.pid"

backend_health_ok() {
  local body
  body="$(curl -fsS "http://${BACKEND_HOST}:${BACKEND_PORT}/health" 2>/dev/null || true)"
  [[ "$body" == *'"ok":true'* || "$body" == *'"ok": true'* ]]
}

backend_models_ok() {
  curl -fsS "http://${BACKEND_HOST}:${BACKEND_PORT}/v1/models" \
    -H "Authorization: Bearer ${BACKEND_KEY}" >/dev/null 2>&1
}

if backend_health_ok && backend_models_ok; then
  echo "Local backend already running: http://${BACKEND_HOST}:${BACKEND_PORT}/v1"
  exit 0
fi

if [[ ! -d "$BACKEND_DIR" ]]; then
  echo "ERROR: local backend directory not found:"
  echo "  $BACKEND_DIR"
  exit 1
fi

if [[ ! -f "$BACKEND_DIR/src/server.mjs" ]]; then
  echo "ERROR: backend server not found:"
  echo "  $BACKEND_DIR/src/server.mjs"
  exit 1
fi

if lsof -nP -iTCP:"${BACKEND_PORT}" -sTCP:LISTEN >/dev/null 2>&1; then
  echo "Port ${BACKEND_PORT} is occupied, but local backend health/models check failed."
  lsof -nP -iTCP:"${BACKEND_PORT}" -sTCP:LISTEN || true
  echo "Stop it:"
  echo "  kill -9 \$(lsof -tiTCP:${BACKEND_PORT} -sTCP:LISTEN)"
  exit 1
fi

echo "Starting local backend-adapter on ${BACKEND_HOST}:${BACKEND_PORT}..."
(
  cd "$BACKEND_DIR"

  env \
    HOST="$BACKEND_HOST" \
    PORT="$BACKEND_PORT" \
    LOCAL_API_KEY="$BACKEND_KEY" \
    QWEN_KOLIBRI_API_KEY="$BACKEND_KEY" \
    DATA_DIR="$ROOT/local-data/private-backend" \
    ALLOW_LOCALHOST_NO_AUTH=0 \
    node src/server.mjs
) > "$LOG" 2>&1 &

echo $! > "$PID_FILE"

for _ in {1..80}; do
  if backend_health_ok && backend_models_ok; then
    echo "OK: local backend started"
    echo "Backend URL: http://${BACKEND_HOST}:${BACKEND_PORT}/v1"
    echo "Log: $LOG"
    exit 0
  fi
  sleep 0.25
done

echo "ERROR: local backend did not start correctly."
echo "Last log:"
tail -n 120 "$LOG" || true
exit 1
