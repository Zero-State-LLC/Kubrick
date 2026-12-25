#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
NAME="${1:?port name}"
OUT="${2:-/tmp/kubrick-rewrite-bin/$NAME}"
mkdir -p "$(dirname "$OUT")"
rustc --edition 2021 -O -o "$OUT" "$ROOT/rust/ports/${NAME}.rs"
echo "built $OUT"
