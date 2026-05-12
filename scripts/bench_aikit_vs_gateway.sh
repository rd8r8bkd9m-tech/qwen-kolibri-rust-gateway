#!/usr/bin/env bash
set -euo pipefail

OUT_DIR="${OUT_DIR:-local-data/bench/$(date +%Y%m%d-%H%M%S)}"
mkdir -p "$OUT_DIR"

AIKIT_BASE_URL="${AIKIT_BASE_URL:-https://kolibriai.ru/v1}"
GATEWAY_BASE_URL="${GATEWAY_BASE_URL:-http://127.0.0.1:8787/v1}"
AIKIT_MODEL="${AIKIT_MODEL:-qwen3.6-plus}"
GATEWAY_MODEL="${GATEWAY_MODEL:-qwen3.6-plus#bench}"
AIKIT_API_KEY="${AIKIT_API_KEY:-${UPSTREAM_API_KEY:-}}"
GATEWAY_API_KEY="${LOCAL_API_KEY:-local-proxy-key-2026}"

if [[ -z "$AIKIT_API_KEY" ]]; then
  echo "Set AIKIT_API_KEY or UPSTREAM_API_KEY first"
  exit 1
fi

bench_nonstream() {
  local name="$1" base="$2" key="$3" model="$4"
  echo "== $name non-stream =="
  /usr/bin/time -p curl -s "$base/chat/completions" \
    -H "Authorization: Bearer $key" \
    -H "Content-Type: application/json" \
    -d "{\"model\":\"$model\",\"stream\":false,\"messages\":[{\"role\":\"user\",\"content\":\"Ответь одним словом: работает?\"}]}" \
    -o "$OUT_DIR/$name.nonstream.json" \
    2> "$OUT_DIR/$name.nonstream.time.txt" || true
  python3 -m json.tool "$OUT_DIR/$name.nonstream.json" > "$OUT_DIR/$name.nonstream.pretty.json" 2>/dev/null || true
}

bench_stream() {
  local name="$1" base="$2" key="$3" model="$4"
  echo "== $name stream =="
  /usr/bin/time -p curl -sN "$base/chat/completions" \
    -H "Authorization: Bearer $key" \
    -H "Content-Type: application/json" \
    -d "{\"model\":\"$model\",\"stream\":true,\"messages\":[{\"role\":\"user\",\"content\":\"Напиши три слова: тест bridge работает\"}]}" \
    -o "$OUT_DIR/$name.stream.sse" \
    2> "$OUT_DIR/$name.stream.time.txt" || true
}

bench_tool_stream() {
  local name="$1" base="$2" key="$3" model="$4"
  echo "== $name tool stream =="
  /usr/bin/time -p curl -sN "$base/chat/completions" \
    -H "Authorization: Bearer $key" \
    -H "Content-Type: application/json" \
    -d "{
      \"model\":\"$model\",
      \"stream\":true,
      \"messages\":[{\"role\":\"user\",\"content\":\"Используй инструмент read_file чтобы прочитать package.json\"}],
      \"tools\":[{\"type\":\"function\",\"function\":{\"name\":\"read_file\",\"description\":\"Read file\",\"parameters\":{\"type\":\"object\",\"properties\":{\"file_path\":{\"type\":\"string\"}},\"required\":[\"file_path\"]}}}],
      \"tool_choice\":\"auto\"
    }" \
    -o "$OUT_DIR/$name.tool-stream.sse" \
    2> "$OUT_DIR/$name.tool-stream.time.txt" || true
}

bench_exit_plan() {
  local name="$1" base="$2" key="$3" model="$4"
  echo "== $name exit_plan_mode =="
  /usr/bin/time -p curl -s "$base/chat/completions" \
    -H "Authorization: Bearer $key" \
    -H "Content-Type: application/json" \
    -d "{
      \"model\":\"$model\",
      \"stream\":false,
      \"messages\":[{\"role\":\"user\",\"content\":\"Составь короткий план и вызови exit_plan_mode.\"}],
      \"tools\":[{\"type\":\"function\",\"function\":{\"name\":\"exit_plan_mode\",\"description\":\"Exit plan mode\",\"parameters\":{\"type\":\"object\",\"properties\":{\"plan\":{\"type\":\"string\"}},\"required\":[\"plan\"]}}}],
      \"tool_choice\":{\"type\":\"function\",\"function\":{\"name\":\"exit_plan_mode\"}}
    }" \
    -o "$OUT_DIR/$name.exit-plan.json" \
    2> "$OUT_DIR/$name.exit-plan.time.txt" || true
  python3 -m json.tool "$OUT_DIR/$name.exit-plan.json" > "$OUT_DIR/$name.exit-plan.pretty.json" 2>/dev/null || true
}

bench_nonstream aikit "$AIKIT_BASE_URL" "$AIKIT_API_KEY" "$AIKIT_MODEL"
bench_stream aikit "$AIKIT_BASE_URL" "$AIKIT_API_KEY" "$AIKIT_MODEL"
bench_tool_stream aikit "$AIKIT_BASE_URL" "$AIKIT_API_KEY" "$AIKIT_MODEL"
bench_exit_plan aikit "$AIKIT_BASE_URL" "$AIKIT_API_KEY" "$AIKIT_MODEL"

bench_nonstream gateway "$GATEWAY_BASE_URL" "$GATEWAY_API_KEY" "$GATEWAY_MODEL"
bench_stream gateway "$GATEWAY_BASE_URL" "$GATEWAY_API_KEY" "$GATEWAY_MODEL"
bench_tool_stream gateway "$GATEWAY_BASE_URL" "$GATEWAY_API_KEY" "$GATEWAY_MODEL"
bench_exit_plan gateway "$GATEWAY_BASE_URL" "$GATEWAY_API_KEY" "$GATEWAY_MODEL"

cat > "$OUT_DIR/report.md" <<REPORT
# AIKit vs Kolibri Gateway Bench

Generated: $(date -u +%Y-%m-%dT%H:%M:%SZ)

## Files

\`\`\`text
$(find "$OUT_DIR" -maxdepth 1 -type f -print | sort)
\`\`\`
REPORT

echo "Output: $OUT_DIR"
