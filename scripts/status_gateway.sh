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

HOST="${HOST:-127.0.0.1}"
PORT="${PORT:-8787}"

echo "Port listener:"
lsof -nP -iTCP:"${PORT}" -sTCP:LISTEN || true

echo
echo "Health:"
curl -s "http://${HOST}:${PORT}/health" | python3 -m json.tool || true

echo
echo "Last log lines:"
tail -n 80 local-data/gateway.log 2>/dev/null || true
