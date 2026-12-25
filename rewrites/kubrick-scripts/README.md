# Kubrick script rewrites

Ports of the Python files listed for this rewrite live here. The Python
originals under `scripts/` are unchanged. Callers, workflows, and entry
points still run the Python files.

## Layout

- `blood/lib/`: shared Blood helpers
- `blood/ports/`: one Blood source file per rewritten script
- `rust/utf8ops.rs`: byte-accurate UTF-8 helper used by the Blood ports
- `REPORT.md`: counts, verification, and reasons for files left unported
- Build output goes to `/tmp/kubrick-rewrite-bin/` so hub sync does not copy binaries

## Build

Blood needs `llc-18` and the uploaded compiler:

```
tar -xzf blood-toolchain.tar.gz -C /tmp/blood-toolchain
chmod +x /tmp/blood-toolchain/seed
export BLOOD_RUST_RUNTIME=/tmp/blood-toolchain/libblood_runtime_blood.a
export BLOOD_SEED=/tmp/blood-toolchain/seed
bash rewrites/kubrick-scripts/build_utf8ops.sh
export KUBRICK_UTF8OPS=/tmp/kubrick-rewrite-bin/utf8ops
bash rewrites/kubrick-scripts/build_blood.sh check_workflows
/tmp/kubrick-rewrite-bin/check_workflows
```

Set `KUBRICK_SKILL_ROOT` to the skill tree under test. The Python originals
resolve that root from `__file__`.
