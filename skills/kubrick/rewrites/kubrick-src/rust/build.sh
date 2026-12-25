#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
OUT="${1:-/tmp/kubrick-cli-bins}"
mkdir -p "$OUT"
for src in cli kubrick_wizard mcp_kubrick_server run_hermes_evals telemetry_cli \
           gate_run hold_vision_eval judge_eval identity health vlm_proxy; do
  rustc --edition 2021 -O "$ROOT/${src}.rs" -o "$OUT/${src}"
done
echo "built ports in $OUT"
