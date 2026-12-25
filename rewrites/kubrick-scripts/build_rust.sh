#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
NAME="${1:?port name}"
OUT="${2:-/tmp/kubrick-rewrite-bin/$NAME}"
mkdir -p "$(dirname "$OUT")"
if [ "$NAME" = "telemetry" ]; then
  SQLITE_LIB="$(ls /usr/lib/*/libsqlite3.so /usr/lib/*/libsqlite3.so.0 /usr/lib/libsqlite3.so /usr/lib/libsqlite3.so.0 2>/dev/null | head -n 1 || true)"
  if [ -z "$SQLITE_LIB" ]; then
    echo "libsqlite3 not found" >&2
    exit 1
  fi
  rustc --edition 2021 -O -o "$OUT" "$ROOT/rust/ports/${NAME}.rs" -C link-arg="$SQLITE_LIB"
else
  rustc --edition 2021 -O -o "$OUT" "$ROOT/rust/ports/${NAME}.rs"
fi
echo "built $OUT"
