#!/usr/bin/env bash
# Build one Blood port. Usage: build_blood.sh <port-dir> <out-bin>
set -euo pipefail
PORT_DIR="$1"
OUT="$2"
ROOT="$(cd "$(dirname "$0")" && pwd)"
SEED="${BLOOD_SEED:-/tmp/blood-toolchain/seed}"
export BLOOD_RUST_RUNTIME="${BLOOD_RUST_RUNTIME:-/tmp/blood-toolchain/libblood_runtime_blood.a}"
WORKDIR="$(mktemp -d)"
cp "$ROOT/lib/"*.blood "$WORKDIR/"
cp "$PORT_DIR/"*.blood "$WORKDIR/"
MAIN="$WORKDIR/main.blood"
if [[ ! -f "$MAIN" ]]; then
  echo "missing main.blood in $PORT_DIR" >&2
  exit 1
fi
(
  cd "$WORKDIR"
  "$SEED" build main.blood -o "$OUT" --stdlib-path "${BLOOD_STDLIB_PATH:-$HOME/.blood/lib/stdlib}"
)
rm -rf "$WORKDIR"
