# Local filmmaker workflow

## Run the installed demo

Install with `powershell -File install.ps1` on Windows or `bash install.sh` on macOS or Linux. For an isolated install, point `HERMES_HOME` at an empty directory first. From the installed `skills/kubrick` directory, run the following commands with the Python environment that has the base requirements. Each review needs a fresh output directory.

```sh
python scripts/kubrick.py do compile --mode storyboard --provider grok-imagine --brief examples/authority-transfer-storyboard/brief.yaml --storyboard-plan examples/authority-transfer-storyboard/storyboard-plan.yaml --ledger examples/authority-transfer-storyboard/symbolic-ledger.yaml --out out/authority
python scripts/kubrick.py do bundle --action review --receipt out/authority/compile-receipt.json --input examples/local-review/observations.json --out out/review
```

Open `out/review/index.html`. Keep its `media` directory alongside it when moving the bundle. The three boards were generated locally. The take checks are controlled fixtures. The last clip is a four-second color test. The reviewed facts and proposed corrections apply to this demonstration.

| Shot | What to look for | Review decision |
|---|---|---|
| Opening | Supervisor holds the cracked card. Both people are outside. | Proceed on the supplied observations. |
| Crossing | The subordinate carries the cracked card through the door. A second badge on her lanyard makes ownership ambiguous. | Re-board the crossing with a single badge. Identity similarity is missing. |
| Aftermath | Subordinate is inside and the former supervisor remains outside. | Mask the door indicator for the fixture failure at 2.00 to 3.75 seconds. |

Before approving staging, ask who controls access, whether the crossing happens on the specified beat, and whether the last image makes the earlier transfer legible. Record the observable detail for each answer. Treat an obscured prop as unverified. The JSON includes per-shot evidence keys, missing checks, mode, crop, source, times, and editorial decisions. Creative decisions remain proposals until the owner approves them.

## Revision, measurement and editorial export

Pass `--previous-review out/authority/shot-review.json` to a new compile and inspect `recheck`. Supply a new board or take for affected shots and re-run the checks. Compile receipts from before this feature can still be read by their original consumers. Recompile to produce the bound shot review required by the review action.

For measured frames install FFmpeg and FFprobe on PATH. The shot-clock defaults are included. Add cut times and hold boundaries in seconds as needed.

```sh
python scripts/kubrick.py do bundle --action sample --root examples/local-review --input examples/local-review/colors.mp4 --cut 2 --hold 1.6 --out out/frames
```

To regenerate the clip in a new directory, run the following command. Encoder versions can produce different bytes. Recompute the source digest and review the replacement before using it in a signed-off observation.

```sh
ffmpeg -f lavfi -i color=red:s=96x64:r=4:d=2 -f lavfi -i color=blue:s=96x64:r=4:d=2 -filter_complex "[0:v][1:v]concat=n=2:v=1:a=0" -c:v libx264 -pix_fmt yuv420p colors.mp4
```

For editorial interchange, install `opentimelineio==0.18.1` and repeat the review command with `--otio --out out/editorial`. Open `picture.otio` beside its media directory. Clip markers use source coordinates including trims. Unknown issue times remain in clip metadata. Missing takes use missing references. `index.html` and `review.json` work with the base installation.

## Board checks

Run `python scripts/board_image_gate.py --help` for the judge, reference and opt-out options. When caching, pass both `--cache out/board-cache` and `--check-version` with an immutable identifier for the exact backend, weights and settings. Successful receipts bind the board, frame, applicable locks, reference content, recorded answers and configuration. In a review observation, set `board.plan` and `board.gate` to project-relative files and list the applicable `board.lock_ids`. A matching receipt can confer a verified carrier. A visual observation alone retains unverified carrier status.

The default crop remains available. For an opt-in frontal face detector install `opencv-python-headless>=4.8,<5` and use `board_image_gate.head_detector: opencv-frontal`. A supplied per-character `head_boxes` box takes precedence. Automatic detection requires a single on-screen character and one detected face. Missing evidence blocks critical identity checks. Hand, prop and material questions use the full frame. No detector quality claim follows from this demo.

## Freeze and score a benchmark

```sh
python scripts/kubrick.py do bundle --action benchmark freeze --input examples/local-review/benchmark.json --out out/frozen.json
python scripts/kubrick.py do bundle --action benchmark score --input out/frozen.json --predictions examples/local-review/predictions.json --out out/bench.json
```

Use a fresh freeze path. Predictions carry its digest. The fixture includes six synthetic cases. For a pilot, supply rights-cleared projects, independently human-labelled cases, named reviewers, a disagreement disposition, an immutable judge configuration, and per-case `rights_cleared` and `independent_human_label` attestations. Keep project and source take together in one split. The accepted criteria require at least 50 clean and 30 critical examples across at least two holdout projects covering visible, occluded, wide, POV, cut and chain conditions. At most 10% of clean cases may block and at least 90% of critical cases must be correctly detected. Missing predictions block as abstentions. Review the by-project and by-lock counts and project-cluster intervals before making a claim.

## Compatibility and verification

The product stays at 0.27.15. Legacy entry points, the base installation, recorded scorers and reasoned opt-outs remain available. A ComfyUI packet is a proposal: `adapt --provider comfyui` writes an API-format workflow, and a job stays off the queue until endpoint, route, model, LoRA, and node checks pass. The spec is [specs/2026-12-12-comfyui-provider.md](specs/2026-12-12-comfyui-provider.md). These checks do not start a ComfyUI server. Board-carrier verification now requires a matching successful receipt. The replay and take scorers reject incomplete inputs that earlier versions accepted. Local measurement, face detection and OTIO are opt-in. Native installer, media and reader coverage lives in `.github/workflows/local-workflow.yml`. The full CI invocation is in [CONTRIBUTING.md](../CONTRIBUTING.md).
