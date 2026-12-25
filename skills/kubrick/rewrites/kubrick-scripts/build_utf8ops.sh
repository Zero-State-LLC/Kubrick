#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
mkdir -p /tmp/kubrick-rewrite-bin
rustc -O -o /tmp/kubrick-rewrite-bin/utf8ops "$ROOT/rust/utf8ops.rs"
echo "built /tmp/kubrick-rewrite-bin/utf8ops"
