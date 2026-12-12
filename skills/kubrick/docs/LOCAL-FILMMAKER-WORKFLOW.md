# Local filmmaker workflow

## Before compiling a storyboard

Omitted durations still use the planning default. Supply finite positive
durations when setting a shot clock. Give each frame a unique identifier.
A chain must reference an earlier frame and its optional offset must be
finite and nonnegative. Invalid shot input returns a failed compile receipt
with the reason INVALID_SHOTS. Correct the named frame before retrying.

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

The product stays at 0.27.15. Legacy entry points, the base installation, recorded scorers and reasoned opt-outs remain available. Board-carrier verification now requires a matching successful receipt. The replay and take scorers reject incomplete inputs that earlier versions accepted. Local measurement, face detection and OTIO are opt-in. Native installer, media and reader coverage lives in `.github/workflows/local-workflow.yml`. The full CI invocation is in [CONTRIBUTING.md](../CONTRIBUTING.md).

## Resume a local production

Use a dedicated project directory containing all inputs. Place the brief,
storyboard, ledger and local references in `source/` and the observations
and their media in `observations/`. Keep outputs separate. From this directory
run the installed launcher, replacing `$KUBRICK` with the skill directory.

```sh
python "$KUBRICK/scripts/kubrick.py" do compile --mode storyboard --provider grok-imagine --brief source/brief.yaml --storyboard-plan source/storyboard-plan.yaml --ledger source/symbolic-ledger.yaml --out compiled --resume --root source
python "$KUBRICK/scripts/kubrick.py" do bundle --action review --receipt compiled/compile-receipt.json --input observations/observations.json --out ../review --resume --root .
```

Repeat these commands after an interruption. Each stage builds in a private
temporary directory. Its checkpoint records the input tree, options, runtime
and output hashes before the stage becomes visible. The directory lock
releases when the process exits. A leftover lock file is harmless. A verified
stage can move with its inputs. An interrupted stage starts again locally.

Use self-contained input directories. Avoid links and external references.
The entire input directory is read for hashing. Choose a fresh destination
when inputs change, a checkpoint is missing or an artifact fails verification.
Preserve prior work for comparison. This feature does not resume provider
jobs or authorize generation. Reconcile unknown external attempts separately.

## Compare takes and record decisions

Open the local HTML report and use Tab to reach the shot filter, media
controls, timed issue buttons and decision fields. A timed issue seeks the
current take. When building a review, pass `--previous-review` with the
earlier bundle's `review.json` to compare verified boards and takes.
Keep each bundle together with its own media directory.

The review queue lists the downstream shots that need another look if a
source changes. It prioritizes broader impact, then verified repairs and
lower known regeneration costs. Unknown prices remain unknown. A dependency
does not prove a visual defect. Check the observations before acting.

Choose an action and enter a reason for each decision. Download decisions
before closing the page. Pass the resulting JSON using `--decision-file`
on a fresh review of the same evidence. A stale or duplicate decision
rejects the import. To retain history, also pass the last review as
`--previous-review`. Prior decisions become stale when upstream evidence
changes. Nothing is promoted or sent to a provider.

See [production qualification](PRODUCTION-QUALIFICATION.md) for recovery,
compatibility, offline checks and the pending private pilot.
