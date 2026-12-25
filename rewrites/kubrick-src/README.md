# Kubrick src/tools ports

Ports of selected Kubrick Python files from `src/kubrick/` and `tools/`. The Python originals stay in place. These binaries are not wired into `scripts/` or CI.

Build one Blood port:

```bash
export BLOOD_RUST_RUNTIME=/path/to/libblood_runtime_blood.a
bash rewrites/kubrick-src/build_blood.sh \
  rewrites/kubrick-src/blood/src/kubrick/gates/audit_anti_slop \
  /tmp/audit_anti_slop
```

See `REPORT.md` for counts, verification, and files left in Python.
