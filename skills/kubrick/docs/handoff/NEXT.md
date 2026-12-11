# Kubrick handoff for Codex on Mac

## Mac pickup after PR #158

At `0f73e0f`, native arm64 Python 3.12.13 on macOS 26.3.1 passed smoke,
52 fast tests and judge persistence with loopback access. FFmpeg and FFprobe
8.1.2 were available. The Codex first-film demo with OTIO 0.18.1 produced
three boards and the 2.00 to 3.75 second marker. Chrome played the embedded
clip past two seconds. Outputs remain proposed.

Main CI and Hermes passed. Security reported six findings matching the fresh
compile. The owner approved [six exact exceptions](../ci/secret-scanner-fingerprints.md)
for this revision. Verify hosted checks before merge. Release remains on hold.

## Original resume prompt

Open the Kubrick checkout in Codex on your Mac and send this prompt.

```text
Resume Kubrick as Astra on this Mac. Read AGENTS.md, this handoff,
intent/2026-12-10-local-filmmaker-workflow/intent.md and its spec.md.
Use Zero-State-LLC/Kubrick. Check the remote, branch, working tree and HEAD.
Fetch origin/main and verify that 207f8a08d2a89705e51744feb422dd16d1b64a45
is an ancestor. Preserve local edits. Fast-forward a clean main if needed.
The filmmaker candidate and macOS fixes already merged in PR #158.

Record sw_vers, uname -m, the Python version and platform.machine().
Check that Python runs natively and verify FFmpeg and FFprobe availability.
Use an isolated environment. Run the fast checks and local first-film
demo below in a fresh project. Run the board-vision setup regression. Open the printed review, verify all three
boards and the 2.00 to 3.75 second repair marker, and check local playback.
Record any unavailable dependencies or client limitations. Report the SHA,
commands, results, review path and remaining owner decisions.

Inspect the latest main CI and security results. Compare any Gitleaks
findings to the fixture evidence below. Leave scanner policy and exceptions
for owner review. Keep all film outputs proposed. Pause for owner approval
before spending, external publication, merges or creative promotion.
```

## macOS first run

Run these commands in Terminal from the repository root with native Python
3.12. Use a fresh project directory so existing film files stay separate.

```sh
sw_vers
uname -m
python3.12 -c 'import platform, sys; print(sys.version, platform.machine())'
ffmpeg -version
ffprobe -version
run_dir="$(mktemp -d "${TMPDIR:-/tmp}/kubrick-mac.XXXXXX")"
python3.12 -m venv "$run_dir/venv"
py="$run_dir/venv/bin/python"
"$py" -m pip install -r requirements-ci.txt opentimelineio==0.18.1
"$py" tools/verify.py fast
"$py" -m pytest -q scripts/test_board_vision_tools.py::test_setup_persists_the_selected_judge
"$py" tools/first_film.py --host codex --project "$run_dir/Kubrick Mac Film" --otio
```

Open the printed review path in a browser. Keep the media folder alongside
the HTML and OTIO files. This demo uses temporary storage. Copy the entire
film project to a permanent location if you want to keep it.

## Merged checkpoint

[PR #158](https://github.com/Zero-State-LLC/Kubrick/pull/158) merged at
`207f8a08d2a89705e51744feb422dd16d1b64a45`. Its tree
`7148c03724c6667385cf59cebce9a30f82799af6` matches the qualified local
candidate `7df1ebd8`. Use main for pickup. That local SHA was consolidated
into the PR and is not required for a fresh clone.

- Native Windows x64 passed 687 tests with four POSIX skips and 83.39%
  statement coverage.
- Stock arm64 macOS passed 691 tests with 83.36% coverage, including
  detached proxy startup and repeatable judge persistence. Ubuntu passed
  all 95 targeted tests. [Mac run](https://github.com/Zero-State-LLC/Kubrick/actions/runs/48876933150/job/150308019738)
- Fifteen of sixteen PR checks passed. Gitleaks flagged six generated
  evidence identifiers at lines 9, 54 and 106 of
  `examples/local-review/observations.json` and its packaged mirror.
  All six matched independently regenerated fixture values. The original
  local history had nine findings. Keep release on hold for owner review.
- Production accuracy is unvalidated. Collect 50 clean and 30 critical
  cases across at least two independent rights-cleared projects. Freeze
  the judge and roster after blind dual labeling and adjudication.

## Earlier verification

- PR #152 merged the accepted local filmmaker workflow into main at
  `df12c0f208ba9ca876a86623dfe676cc01964e79`, product 0.27.15.
- PR #154 merged with owner approval at
  `ffde0df7628a1809b42947e4def50004cb5cbf25`. Main CI, security and
  Hermes evals all passed on that commit.
- PR #155 merged with owner approval at
  `43210b541e83a96df752b529bb0324950253ec29`. All 12 pre-merge checks passed,
  including security, and scanner defect #156 closed automatically.
  Main CI and Hermes eval reruns on the earlier revision passed.
  Native Windows/macOS installer and Linux measured-media jobs passed on #155.
  See [hosted verification](../ci/macos-filmmaker-verification-2026-12-11.md#hosted-follow-up).
- Native macOS installation, reinstallation, installed smoke, rollback and
  fixture compile/review succeeded. See
  [the dated report](../ci/macos-filmmaker-verification-2026-12-11.md).

## Related evidence and remaining work

1. Portable Mac review and optional OTIO verification are now complete.
   See the [follow-up evidence](../ci/macos-portable-review-2026-12-11.md).
   The actual original Mac ZIP and supplemental editorial artifacts are
   attached to the repository release; links are in that report.
2. Preserve the bounded scanner correction for #156. Hosted runner blocker
   #153 and scanner defect #156 are closed. No runtime defect was found in
   this follow-up.
3. Resume GPU verification on the original host after its missing model
   files are supplied. PR #154 records seed 2715 failing before queueing;
   no new visual result or seed-2716 retry has been established.
4. Obtain independently labelled, rights-cleared holdout projects before
   making pilot accuracy claims. Fixture results do not replace this gate.

Read `AGENTS.md` and `intent/2026-12-10-local-filmmaker-workflow/intent.md`
before further changes. No official hub submission, spending, or canonical
creative promotion is authorized by this handoff.

## Work that remains gated

- GPU rendering: original host and the three model files documented in the
  Linux report are still required. No replacement host or render was used.
- Pilot evaluation: owner/designated reviewers must supply independently
  labelled, rights-cleared holdout projects. Do not relabel fixtures as a pilot.
- Telemetry collector #150: jurisdiction, privacy, storage and budget decisions
  remain owner gates. Its design does not authorize implementation.
