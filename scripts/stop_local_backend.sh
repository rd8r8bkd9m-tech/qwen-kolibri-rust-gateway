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

BACKEND_PORT="${KOLIBRI_LOCAL_BACKEND_PORT:-8788}"
PID_FILE="$ROOT/local-data/local-backend.pid"

if [[ -f "$PID_FILE" ]]; then
  PID="$(cat "$PID_FILE" || true)"
  if [[ -n "$PID" ]]; then
    kill "$PID" 2>/dev/null || true
  fi
  rm -f "$PID_FILE"
fi

kill -9 $(lsof -tiTCP:"${BACKEND_PORT}" -sTCP:LISTEN) 2>/dev/null || true

echo "OK: stopped local backend on port ${BACKEND_PORT}"
