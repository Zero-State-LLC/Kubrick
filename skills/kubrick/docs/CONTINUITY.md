# Continuity carriers

A shot's picture is carried in this order:

1. **Start image.** The first frame the model must match.
2. **References.** Character, prop, and location images that stay in force.
3. **End image.** The frame the shot has to land on, when one is anchored.
4. **Prompt.** Motion and the one camera move. It does not restate the still.

A plan lock with a `positive` line counts as a prompt carrier only when the
compiled shot prompt actually says that line. When the prompt omits it, the
`lock_carriers` row is `unverified` with code `LOCK_POSITIVE_NOT_IN_PROMPT`.
A lock with a `character` only applies to shots where that character is cast.
The prompt compiler writes each applicable lock `positive` line and then each
`negative` line into the shot prompt, inline, for every provider (0.27.6 and
0.27.14). A provider negative-prompt field keeps only the general negatives.

Local plans stay **PROPOSED**. A weak or contradictory carrier is
`NOT_COMPUTABLE`. This note is the carrier model. It does not add a provider
call.

Take QC reads the first frame, the middle, the last frame, each cut, and the
end of the 1.6 second hold. Those measurements are fixtures in CI. See
[`TAKE-QC.md`](TAKE-QC.md).

A hard cut does not start on the previous shot's last frame. Restart it from a locked scene keyframe. A tail frame is allowed only for one continuous move, or when a wipe or a foreground mask hides the join. A clip extension needs a settled last frame. A prop identity stays put until the shot names a visible state-changing action. The checks are in [`specs/2026-12-12-video-craft-gates.md`](specs/2026-12-12-video-craft-gates.md).

When a start frame is used, the video line is one action and one camera move.
The still, including head ratio, stays on the image prompt. Keyframe
`create_movie` has `startImage` and no end-image field. An end framing that
anchors a size, crop, or head-ratio change is recorded as
`END_IMAGE_UNSUPPORTED` on the prep warnings. See [`FRAMING.md`](FRAMING.md).
