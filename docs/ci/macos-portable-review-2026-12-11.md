# Mac portable review and editorial verification, 2026-12-11

PASS against the existing installed product 0.27.15 at
`df12c0f208ba9ca876a86623dfe676cc01964e79`. This extends the
[original Mac report](macos-filmmaker-verification-2026-12-11.md).

## Observed results

- Repeated the installed review command with `--otio`, using
  `opentimelineio==0.18.1` in the isolated Python 3.12 environment.
- Copied the entire output to a new directory, then opened `index.html`
  through a local `file:` URL in headless Google Chrome. All three board
  images decoded; no browser page errors occurred.
- Opened the copied MP4 referenced by the relocated OTIO file directly in
  Chrome. Playback advanced to 0.7306 seconds, reported four seconds total,
  decoded width 96 pixels, and no media error. The HTML review displays
  boards; video playback was verified separately through the copied media.
- OTIO read back three clips, each 95 frames at 24000/1001 fps. Frame 003's
  light-emitter marker begins at 2 seconds and lasts 1.75 seconds.
- OTIO JSON serialization and read-back were semantically equivalent.
  The first two clips retain missing references; the third uses a relative
  `media/` reference. No editor-application import was tested.

No GPU, provider calls, new render, independent labels or creative promotion
were involved. These checks establish local portability and interchange,
not pilot accuracy or rendered quality.

## Downloadable evidence

- [Original actual Mac results ZIP](https://github.com/Zero-State-LLC/Kubrick/releases/download/v0.27.12/kubrick-mac-result.zip)
- [Supplemental portable-review results ZIP](https://github.com/Zero-State-LLC/Kubrick/releases/download/v0.27.12/kubrick-mac-followup.zip)

Both are verification attachments for product **0.27.15**. The existing
v0.27.12 release is only their attachment container, not the tested version.
The supplemental archive contains the relocated editorial bundle, JSON
receipt, screenshot, verification script and SHA-256 manifest. The original
archive is preserved unchanged.

## Repository status

PRs #154 and #155 are merged. Main at
`ffde0df7628a1809b42947e4def50004cb5cbf25` passed
[CI](https://github.com/Zero-State-LLC/Kubrick/actions/runs/48861146586),
[security](https://github.com/Zero-State-LLC/Kubrick/actions/runs/48861146668),
and [Hermes evals](https://github.com/Zero-State-LLC/Kubrick/actions/runs/48861146628).
The remaining work and owner gates are in [the handoff](../handoff/NEXT.md).
