#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

mkdir -p local-data

if [[ -f .env ]]; then
  set -a
  # shellcheck disable=SC1091
  source .env
  set +a
fi

HOST="${HOST:-127.0.0.1}"
PORT="${PORT:-8787}"
BIN="$ROOT/target/release/qwen-kolibri-rust-gateway"
LOG="$ROOT/local-data/gateway.log"
PID_FILE="$ROOT/local-data/gateway.pid"

health_ok() {
  local body
  body="$(curl -fsS "http://${HOST}:${PORT}/health" 2>/dev/null || true)"
  [[ "$body" == *'"name":"qwen-kolibri-rust-gateway"'* || "$body" == *'"name": "qwen-kolibri-rust-gateway"'* ]]
}

if health_ok; then
  echo "Rust gateway already running: http://${HOST}:${PORT}/v1"
  exit 0
fi

if lsof -nP -iTCP:"${PORT}" -sTCP:LISTEN >/dev/null 2>&1; then
  echo "Port ${PORT} is occupied, but it is NOT qwen-kolibri-rust-gateway."
  echo "Current listener:"
  lsof -nP -iTCP:"${PORT}" -sTCP:LISTEN || true
  echo
  echo "Stop it first:"
  echo "  kill -9 \$(lsof -tiTCP:${PORT} -sTCP:LISTEN)"
  exit 1
fi

if [[ ! -x "$BIN" ]]; then
  echo "Release binary not found. Building..."
  cargo build --release
fi

echo "Starting qwen-kolibri-rust-gateway on ${HOST}:${PORT}..."
nohup "$BIN" > "$LOG" 2>&1 &
echo $! > "$PID_FILE"

for _ in {1..80}; do
  if health_ok; then
    echo "OK: Rust gateway started"
    echo "Base URL: http://${HOST}:${PORT}/v1"
    echo "Log: $LOG"
    exit 0
  fi
  sleep 0.25
done

echo "Failed to start Rust gateway. Last log:"
tail -n 120 "$LOG" || true
exit 1
