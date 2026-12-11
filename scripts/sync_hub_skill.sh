#!/usr/bin/env bash
# Generate the Hermes payload with the same copier on every supported platform.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PYTHONPATH="$root/src" "${PYTHON:-python3}" -m kubrick.runtime.sync_hub
