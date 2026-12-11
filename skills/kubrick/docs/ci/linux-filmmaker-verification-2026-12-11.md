# Linux filmmaker workflow verification: 2026-12-11

## Scope and outcome

Verified commit `df12c0f208ba9ca876a86623dfe676cc01964e79` and Git tree
`90e6f38317a5c4cba9cc2c3a7965cf367f18de23` on Linux. This report describes
one local run, not a general certification or a successful new GPU render.

| Check | Result |
| --- | --- |
| Pinned commit and Git tree | PASS |
| Isolated Hermes installation and installed-copy smoke | PASS |
| Bundled review after directory relocation | PASS |
| OTIO media references, duration, frame rate, and repair marker | PASS |
| Contact sheet opened and original crossing board inspected | PASS |
| Fresh ComfyUI crossing render, seed 2715 | BLOCKED: missing model files |
| Fresh crossing image visual verdict | UNVERIFIED: no PNG produced |

## Step 1: portable fixture demo

Used Python 3.12.16 with a dedicated venv, the pinned repository requirements,
and `opentimelineio==0.18.1`. `HERMES_HOME` pointed at a fresh directory under
`$RUN`. Python 3.12 was provisioned privately because the system did not expose
`python3.12`; the system Python was not replaced.

Ran these commands from `$HERMES_HOME/skills/kubrick`, not the source checkout:

```bash
python scripts/kubrick.py do check --action smoke
python scripts/kubrick.py do compile \
  --mode storyboard --provider grok-imagine \
  --brief examples/authority-transfer-storyboard/brief.yaml \
  --storyboard-plan examples/authority-transfer-storyboard/storyboard-plan.yaml \
  --ledger examples/authority-transfer-storyboard/symbolic-ledger.yaml \
  --out "$RUN/authority"
python scripts/kubrick.py do bundle --action review \
  --receipt "$RUN/authority/compile-receipt.json" \
  --input examples/local-review/observations.json \
  --out "$RUN/review" --otio
mv "$RUN/review" "$RUN/portable-review"
```

`check smoke: PASS`. Hermes skill validation passed with zero warnings. The
fixture demo made no provider calls. The compiler reported `DURATION_MISSING`
for the three source frames and used its 8.0-second fallback. The final review
used the take fixtures' timing and passed the following assertions:

- Shot order: `frame-001`, `frame-002`, `frame-003`.
- Decisions: `proceed`, `review`, `repair`.
- All three board image references resolve after moving the bundle.
- Frame 002 retains the missing-identity flag.
- All three OTIO clips have 95 frames at `24000/1001` fps.
- The first two clips use `MissingReference`. The third clip's relative media
  reference resolves after moving the bundle.
- Frame 003 has one `light_emitter` marker from 2.00 to 3.75 seconds.

Opened the moved contact sheet in headless Chromium. All three board images
loaded. Visual inspection and the displayed editorial notes agreed:

1. Frame 001 proceeds: the supervisor holds the cracked badge and both people
   remain outside the closed door.
2. Frame 002 needs a new board: the subordinate holds the cracked credential
   and wears a second badge on her lanyard. Remove the lanyard badge while
   preserving the doorway staging. Identity remains unverified.
3. Frame 003 needs local repair: the supplied take fixture calls for masking
   the door indicator from 2.00 to 3.75 seconds and keeping it dark.

The original crossing board was preserved unchanged for comparison. Its SHA-256
is `9194dc7b5eaac6464bfb0ef54243e7f72e9aedf08f2339805e8594533a27e515`.

## Step 2: local GPU render attempt

Completed Step 1, including contact-sheet inspection, before starting GPU work.
Both supplied Bash blocks executed in the same persistent shell, preserving
`$RUN` and the activated venv.

Started the existing ComfyUI 0.47.0 installation on `127.0.0.1:8188` in offline
mode, with isolated user and output directories. Its `/system_stats` endpoint
reported an NVIDIA GeForce RTX 5060 Ti with approximately 16 GiB VRAM, using
PyTorch `2.15.0+cu132`. No runtime code or model files were changed.

The live loader inventories and the supplied helper's validation response
confirmed these exact missing prerequisites:

| Loader input | Required file | Available choices |
| --- | --- | --- |
| `UNETLoader.unet_name` | `z_image_turbo_bf16.safetensors` | `[]` |
| `CLIPLoader.clip_name` | `qwen_3_4b.safetensors` | `[]` |
| `VAELoader.vae_name` | `ae.safetensors` | `["pixel_space"]` |

Ran the supplied `render-crossing.py` helper without changing its prompt,
model selections, graph, or sampling parameters:

```bash
python render-crossing.py --out "$RUN/crossing-review" --seed 2715
```

It exited with code 1. ComfyUI returned HTTP 400 for `/prompt`, with error type
`prompt_outputs_failed_validation`, message `Prompt outputs failed validation`,
and these exact validation details:

```text
vae_name: 'ae.safetensors' not in ['pixel_space']
clip_name: 'qwen_3_4b.safetensors' not in []
unet_name: 'z_image_turbo_bf16.safetensors' not in []
```

No prompt ID was assigned, no job entered the queue, and no `crossing.png` was
produced. The fresh-image verdict is **UNVERIFIED**, with badge count
**uncertain**. Hands, necks, clothing, doorway, glass, diagonal crack, and the
positions of both people cannot be assessed without rendered pixels. The
original fixture's two visible badges do not establish a verdict for a new
render.

Saved `review.md`, the exact requested graph, and the complete rejection in the
local attempt directory. No model was substituted or downloaded. Seed 2716 was
not attempted because changing the seed cannot resolve missing model files.
Stopped the temporary ComfyUI server after confirming its queue was empty.

## Follow-up

Install or expose the three exact model files to their respective ComfyUI
loaders, rerun the supplied helper with seed 2715, and inspect the exact PNG it
prints. Open the full frame, inventory all badge-shaped candidates, then zoom
in on the handheld card's diagonal crack and verify the threshold staging.
Record the GPU, seed, prompt ID, candidate locations, and verdict beside that
PNG. A successful render alone is not a visual pass. Preserve each result if
an independent seed-2716 attempt is subsequently warranted.

Generated media, machine-specific paths, and raw local logs are intentionally
not committed. This documentation does not change the installed skill,
fixtures, tests, provider adapters, or runtime behavior.
