#!/usr/bin/env bash
set -euo pipefail

TOOL_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROJECT_ROOT="${QWEN_PROJECT_ROOT:-$(pwd -P)}"

cd "$PROJECT_ROOT"

if [[ -f "$TOOL_DIR/.env" ]]; then
  set -a
  # shellcheck disable=SC1091
  source "$TOOL_DIR/.env"
  set +a
fi

QWEN_BIN="${KOLIBRI_ORIGINAL_QWEN_PATH:-qwen}"
if ! command -v "$QWEN_BIN" >/dev/null 2>&1; then
  echo "Qwen Code CLI is not installed."
  echo "Install: npm install -g @qwen-code/qwen-code@latest"
  exit 1
fi

HOST="${HOST:-127.0.0.1}"
PORT="${PORT:-8787}"
LOCAL_KEY="${LOCAL_API_KEY:-local-proxy-key-2026}"
BRIDGE_BASE_URL="${QWEN_KOLIBRI_BASE_URL:-http://${HOST}:${PORT}/v1}"
PROJECT_SLUG="$(basename "$PROJECT_ROOT" | tr '[:upper:]' '[:lower:]' | tr -cd 'a-z0-9._-')"
PROJECT_SLUG="${PROJECT_SLUG:-default}"
MODEL_NAME="${QWEN_KOLIBRI_MODEL:-${UPSTREAM_DEFAULT_MODEL:-qwen3.6-plus}#${PROJECT_SLUG}}"

export OPENAI_API_KEY="$LOCAL_KEY"
export OPENAI_BASE_URL="$BRIDGE_BASE_URL"
export OPENAI_MODEL="$MODEL_NAME"
export QWEN_CODE_LANG="${QWEN_CODE_LANG:-ru}"
export LANG="${LANG:-ru_RU.UTF-8}"
export LC_ALL="${LC_ALL:-ru_RU.UTF-8}"

health_ok() {
  local body
  body="$(curl -fsS "http://${HOST}:${PORT}/health" 2>/dev/null || true)"
  [[ "$body" == *'"name":"qwen-kolibri-rust-gateway"'* || "$body" == *'"name": "qwen-kolibri-rust-gateway"'* ]]
}

models_ok() {
  curl -fsS "http://${HOST}:${PORT}/v1/models" \
    -H "Authorization: Bearer ${LOCAL_KEY}" >/dev/null 2>&1
}

start_gateway() {
  mkdir -p "$TOOL_DIR/local-data/debug"
  echo "Starting Kolibri Rust Gateway on ${HOST}:${PORT}..."

  if [[ -x "$TOOL_DIR/target/release/qwen-kolibri-rust-gateway" ]]; then
    nohup "$TOOL_DIR/target/release/qwen-kolibri-rust-gateway" \
      > "$TOOL_DIR/local-data/debug/gateway.log" 2>&1 &
  else
    (cd "$TOOL_DIR" && nohup cargo run --quiet \
      > "$TOOL_DIR/local-data/debug/gateway.log" 2>&1 &)
  fi

  echo $! > "$TOOL_DIR/local-data/debug/gateway.pid" 2>/dev/null || true

  for _ in {1..80}; do
    if health_ok; then
      return 0
    fi
    sleep 0.25
  done

  return 1
}

if ! health_ok; then
  start_gateway || {
    echo "Gateway did not start. Log: $TOOL_DIR/local-data/debug/gateway.log"
    [[ -f "$TOOL_DIR/local-data/debug/gateway.log" ]] && tail -n 120 "$TOOL_DIR/local-data/debug/gateway.log"
    exit 1
  }
fi

if ! models_ok; then
  echo "Warning: /v1/models auth/upstream check failed. Qwen may still start, but upstream may be misconfigured."
  echo "Check: UPSTREAM_API_KEY, UPSTREAM_BASE_URL, LOCAL_API_KEY"
fi

# Create isolated Qwen config for this project. This avoids Qwen CLI crashes when flags alone are not enough.
QWEN_HOME_DIR="${QWEN_HOME:-$PROJECT_ROOT/.qwen-kolibri}"
mkdir -p "$QWEN_HOME_DIR"
cat > "$QWEN_HOME_DIR/settings.json" <<JSON
{
  "\$version": 3,
  "security": {
    "auth": {
      "selectedType": "openai"
    }
  },
  "modelProviders": {
    "openai": [
      {
        "id": "$MODEL_NAME",
        "name": "Kolibri Gateway / $PROJECT_SLUG",
        "baseUrl": "$BRIDGE_BASE_URL",
        "envKey": "OPENAI_API_KEY"
      }
    ]
  },
  "model": {
    "name": "$MODEL_NAME"
  }
}
JSON
export QWEN_HOME="$QWEN_HOME_DIR"

SYSTEM_PROMPT="Ты русскоязычный coding agent. Работай в проекте: ${PROJECT_ROOT}. Всегда отвечай на русском, если пользователь явно не попросил другой язык. Не выводи служебный JSON tool_calls как текст; используй настоящие tool_calls."

exec "$QWEN_BIN" \
  --auth-type openai \
  --model "$MODEL_NAME" \
  --openai-base-url "$BRIDGE_BASE_URL" \
  --openai-api-key "$LOCAL_KEY" \
  --append-system-prompt "$SYSTEM_PROMPT" \
  "$@"
