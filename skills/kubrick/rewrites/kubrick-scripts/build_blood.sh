#!/usr/bin/env bash
# Compile one Blood port. Usage: build_blood.sh <port-name> [out-binary]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
NAME="${1:?port name}"
OUT="${2:-/tmp/kubrick-rewrite-bin/$NAME}"
SEED="${BLOOD_SEED:-/tmp/blood-toolchain/seed}"
export BLOOD_RUST_RUNTIME="${BLOOD_RUST_RUNTIME:-/tmp/blood-toolchain/libblood_runtime_blood.a}"
STAGE="$(mktemp -d /tmp/blood-build-XXXXXX)"
cp "$ROOT/blood/lib/"*.blood "$STAGE/"
cp "$ROOT/blood/ports/${NAME}.blood" "$STAGE/main.blood"
mkdir -p "$(dirname "$OUT")"
"$SEED" build "$STAGE/main.blood" -o "$OUT"
rm -rf "$STAGE"
echo "built $OUT"
