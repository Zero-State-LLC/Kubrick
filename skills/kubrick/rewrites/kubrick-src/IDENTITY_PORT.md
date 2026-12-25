# identity.py port notes

The original `tools/board_calibration/identity.py` scores images with DINOv2
(`Dinov2Embedder`, default `facebook/dinov2-small`) and optionally OWLv2
(`google/owlv2-base-patch16-ensemble`) through PyTorch, Pillow, and
Transformers.

## What was tried

Rust port: `rewrites/kubrick-src/rust/identity.rs`.

- `--report` reprints keep/drift/offmodel spreads, AUC, and threshold blocks
  from a saved JSON score file. This path does not load a model.
- Missing `--out` without `--report` exits 2 with the argparse error text.
- Missing `--report` file exits 1.
- `--out` scoring exits 1 and states that DINOv2/OWLv2 cannot run.

Blood: the Blood seed runtime has file I/O, JSON, and libc bridges. It has no
PyTorch, no Transformers, no Pillow, and no CUDA/CPU tensor kernels. A Blood
binary cannot load `facebook/dinov2-small` or OWLv2 weights, cannot run the
image processor, and cannot emit CLS embeddings or detection boxes.

Rust std: `rustc` 1.83 with the standard library only. There is no `tch`,
`ort`, `candle`, or `image` crate in this environment, and installing them
would still not reproduce the Python Transformers processor, weight loading,
or numeric scores without the same checkpoints and preprocessing.

This machine also lacks the `board-vision` extra (`torch`, `PIL`,
`transformers` import failed). The Python original itself cannot score here:
`--out` fails first on missing calibration images under `/workspace/myslef/...`.

## What was verified

Non-model CLI paths: `--report` on a synthetic score file, missing `--out`,
and a missing report file. Model scores were not compared.
