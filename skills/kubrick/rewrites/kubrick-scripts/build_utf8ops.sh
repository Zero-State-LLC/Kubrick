#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$ROOT/bin"
rustc -O -o "$ROOT/bin/utf8ops" "$ROOT/rust/utf8ops.rs"
echo "built $ROOT/bin/utf8ops"
