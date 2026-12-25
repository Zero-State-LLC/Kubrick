#!/usr/bin/env bash
# Build all Rust ports. Usage: build_rust.sh [out-dir]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/bin}"
mkdir -p "$OUT"
(
  cd "$ROOT/rust"
  cargo build --release --offline 2>/dev/null || cargo build --release
)
for name in validate_artifact validate_hermes_skill audit_corpus_coverage \
  propose_pattern_evolution retrieve_symbolic_patterns \
  retrieve_symbolic_patterns_registry symbolic_ledger adapt_provider \
  build_model_adapter_packet kubrick_compile; do
  cp "$ROOT/rust/target/release/$name" "$OUT/$name"
done
echo "built rust ports into $OUT"
