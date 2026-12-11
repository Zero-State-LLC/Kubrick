"""Build a portable, proposal-only review from a compile receipt and shot observations."""

from __future__ import annotations

import argparse
import hashlib
import html
import json
import os
import shutil
from fractions import Fraction
from pathlib import Path
from tempfile import TemporaryDirectory

from kubrick.plan.shot_intent import fingerprint
from kubrick.qc.edit_route import route
from kubrick.qc.take_qc import ffmpeg_opted_in, score_full
from kubrick.runtime.io_safety import load_structured, resolve_bounded_path

MODES = {"fixture", "local measurement", "model observation", "human review"}


def _asset(root, relative):
    if not isinstance(relative, str) or not relative:
        raise ValueError("empty asset path")
    path = (root / relative).resolve()
    if not path.is_relative_to(root.resolve()) or not path.is_file():
        raise ValueError(f"asset unavailable under project: {relative}")
    return path


def _copy(root, relative, dest):
    path = _asset(root, relative)
    with path.open("rb") as stream:
        sha = hashlib.sha256()
        for block in iter(lambda: stream.read(1 << 20), b""):
            sha.update(block)
    name = sha.hexdigest() + path.suffix.lower()
    media = dest / "media"
    media.mkdir(exist_ok=True)
    shutil.copyfile(path, media / name)
    return "media/" + name


def _time_fields(issue):
    return {k: issue.get(k) for k in ("hold_id", "t_start", "t_end", "failed_samples")}


def _row(shot, obs, root, dest):
    mode = obs.get("mode")
    current = obs.get("evidence_key") == shot["evidence_key"]
    missing, issues = [], []
    if not current:
        missing.append("shot evidence missing or stale")
    if mode not in MODES or not obs.get("source") or not obs.get("check_version"):
        missing.append("observation provenance incomplete")
    observations = obs.get("observed", {})
    if not shot["visible_locks"]:
        missing.append("no locked visual facts declared for this shot")
    for expected in shot["visible_locks"]:
        fact = observations.get(expected)
        confirmed = (
            isinstance(fact, dict) and fact.get("status") == "observed" and fact.get("detail")
        )
        if fact is not True and not confirmed:
            missing.append(f"lock unverified: {expected}")
    board = obs.get("board", {})
    board = {**board, "carrier": "unverified"}
    if board.get("plan") and board.get("gate"):
        from kubrick.gates.board_receipt import matches

        plan_path = _asset(root, board["plan"])
        plan = load_structured(plan_path)
        gate = load_structured(_asset(root, board["gate"]))
        selected = [
            f for f in plan["frames"] if shot["shot_id"] in {f.get("shot_id"), f.get("frame_id")}
        ]
        if gate.get("opt_out"):
            board.update(status="review", carrier="opt_out", reason=gate.get("message"))
        elif len(selected) == 1:
            frame = dict(selected[0])
            label = frame.get("shot_id") or frame.get("frame_id")
            receipt = dict(gate.get("receipts", {}).get(label, {}), base_dir=str(plan_path.parent))
            frame["board_receipt"] = receipt
            locks = board.get("lock_ids", [])
            if (
                locks
                and obs.get("image_sha256") == (receipt.get("inputs") or {}).get("board_sha256")
                and all(matches(plan, frame, lock) for lock in locks)
            ):
                board.update(status="pass", carrier="verified")
            else:
                board.update(status="review", reason="No matching successful pixel check.")
        else:
            board.update(status="review", reason="Board receipt has no matching shot.")
    if board.get("status") != "pass":
        missing.append(board.get("reason") or "board requires review")
    take = obs.get("take")
    if take is not None and current:
        runner = None
        if ffmpeg_opted_in(take) and obs.get("media"):
            from kubrick.qc.local_media import LocalRunner

            runner = LocalRunner(
                root, _asset(root, obs["media"]), dest / "frames", take.get("hold_boundaries", [])
            )
        report = score_full(take, runner=runner)
        if runner and runner.observation:
            board = dict(board, take_measurement=runner.observation)
        if not report.get("checks") and not report.get("defects"):
            missing.append("take has no computed checks")
        if report["status"] == "NOT_COMPUTABLE":
            missing.append(str(report.get("message") or "take measurements incomplete"))
        defects = report["defects"]
        assert isinstance(defects, list)
        for defect in defects:
            decision = route({"defects": [dict(defect, shot=shot["shot_id"])]})
            choices = decision["routes"]
            assert isinstance(choices, list)
            issues.append(
                {
                    **defect,
                    "repair": choices[0]["instruction"]
                    if choices
                    else "Review the failed hold and classify its cause.",
                }
            )
    elif take is None:
        missing.append("no take observation")
    row = {
        "shot_id": shot["shot_id"],
        "expected": shot,
        "observed": observations,
        "mode": mode or "unverified",
        "source": obs.get("source"),
        "crop": obs.get("crop"),
        "check_version": obs.get("check_version"),
        "observed_at": obs.get("observed_at"),
        "board": board,
        "take_mode": obs.get("take_mode"),
        "issues": issues,
        "missing": missing,
        "decision": "review" if missing else "repair" if issues else "proceed",
        "reason": missing or [i["repair"] for i in issues] or ["All supplied shot checks passed."],
        "rate": str(Fraction(str(obs.get("rate", 24)))),
        "trim": obs.get("trim", 0),
        "duration_frames": obs.get("duration_frames"),
        "authority": "PROPOSED",
    }
    for field in ("image", "media"):
        if obs.get(field):
            row[field] = _copy(root, obs[field], dest)
            if Path(row[field]).stem != obs.get(field + "_sha256"):
                row["missing"].append(f"{field} digest missing or stale")
                row["decision"] = "review"
                row["reason"] = row["missing"]
    return row


def export_otio(rows, path):
    import opentimelineio as otio

    timeline = otio.schema.Timeline(name="Kubrick review")
    track = otio.schema.Track(name="Picture", kind=otio.schema.TrackKind.Video)
    timeline.tracks.append(track)
    for row in rows:
        rate = Fraction(row["rate"])

        def time(frames):
            return otio.opentime.RationalTime(float(frames), float(rate))

        duration, trim = row["duration_frames"], row["trim"]
        if (
            rate <= 0
            or type(duration) is not int
            or duration < 1
            or type(trim) is not int
            or trim < 0
        ):
            raise ValueError(f"{row['shot_id']}: editorial timing is missing or invalid")
        ref = (
            otio.schema.ExternalReference(target_url=row["media"])
            if row.get("media")
            else otio.schema.MissingReference()
        )
        clip = otio.schema.Clip(
            name=row["shot_id"],
            media_reference=ref,
            source_range=otio.opentime.TimeRange(time(trim), time(duration)),
        )
        clip.metadata["kubrick"] = {
            "shot_id": row["shot_id"],
            "rational_rate": str(rate),
            "decision": row["decision"],
            "untimed": [],
        }
        for issue in row["issues"]:
            start, end = issue["t_start"], issue["t_end"]
            if start is None or end is None:
                clip.metadata["kubrick"]["untimed"].append(issue["defect_code"])
                continue
            first, last = Fraction(str(start)) * rate, Fraction(str(end)) * rate
            if first > trim + duration or last < trim:
                continue
            first, last = max(first, Fraction(trim)), min(last, Fraction(trim + duration))
            clip.markers.append(
                otio.schema.Marker(
                    name=issue["defect_code"],
                    marked_range=otio.opentime.TimeRange(time(first), time(last - first)),
                    metadata={"kubrick": _time_fields(issue)},
                )
            )
        track.append(clip)
    otio.adapters.write_to_file(timeline, str(path))


def _html(rows):
    def esc(v):
        return html.escape(str(v), quote=True)

    cards = []
    for row in rows:
        expected = row["expected"]
        img = (
            f'<img src="{esc(row["image"])}" alt="Board for {esc(row["shot_id"])}">'
            if row.get("image")
            else "<p>No board image supplied.</p>"
        )
        details = "".join(
            f"<li>{esc(k)}: {esc(v.get('detail') if isinstance(v, dict) else v)}</li>"
            for k, v in row["observed"].items()
        )
        repairs = []
        for issue in row["issues"]:
            timing = (
                "untimed"
                if issue["t_start"] is None
                else f"{issue['t_start']:g} to {issue['t_end']:g} s"
            )
            repairs.append(
                f"<li>{esc(issue['hold_id'])} ({esc(timing)}). {esc(issue['repair'])}</li>"
            )
        cards.append(
            f"<article>{img}<h2>{esc(row['shot_id'])} · {esc(row['decision'])}</h2>"
            f"<p>{esc(expected['cause'])}</p><p>{esc(expected['state_change'])}</p>"
            f"<h3>Visible locks</h3><p>{esc(' / '.join(expected['visible_locks']))}</p>"
            f"<h3>Observed · {esc(row['mode'])}</h3><ul>{details}</ul>"
            f"<p>{esc(row['source'] or 'Source unknown')}</p>"
            f"<p>Take evidence: {esc(row['take_mode'] or 'unverified')}</p>"
            f"<h3>Decision</h3><p>{esc(' '.join(row['reason']))}</p>"
            f"<ul>{''.join(repairs)}</ul></article>"
        )
    return (
        '<!doctype html><meta charset="utf-8"><title>Kubrick shot review</title>'
        "<style>body{background:#f5f1e7;color:#1e2526;font:16px system-ui;margin:4vw}"
        "main{display:grid;grid-template-columns:repeat(auto-fit,minmax(275px,1fr));gap:1rem}"
        "article{background:white;padding:1rem;border-top:4px solid #34545a}img{width:100%}"
        "h3{font-size:1em}</style><h1>Shot review</h1><p>Proposed editorial handoff</p><main>"
        + "".join(cards)
        + "</main>"
    )


def build(receipt_path, observation_path, out, otio=False):
    receipt = load_structured(receipt_path)
    if receipt.get("status") != "COMPILED":
        raise ValueError("a successful compile receipt is required")
    shot_review = load_structured(_asset(receipt_path.parent, receipt["artifacts"]["shot_review"]))
    if fingerprint(shot_review) != receipt.get("shot_review_digest"):
        raise ValueError("shot review digest does not match compile receipt; recompile the scene")
    if shot_review.get("errors"):
        raise ValueError("shot intent checks failed")
    evidence = load_structured(observation_path)
    shots = shot_review["shots"]
    ids = {s["shot_id"] for s in shots}
    if set(evidence["shots"]) - ids:
        raise ValueError("observation references an unknown shot")
    out = resolve_bounded_path(out, for_write=True)
    out.parent.mkdir(parents=True, exist_ok=True)
    if out.exists():
        raise ValueError("choose a new bundle directory")
    with TemporaryDirectory(dir=out.parent) as temp:
        bundle = Path(temp) / "bundle"
        bundle.mkdir()
        rows = [
            _row(s, evidence["shots"].get(s["shot_id"], {}), observation_path.parent, bundle)
            for s in shots
        ]
        report = {
            "authority": "PROPOSED",
            "source_graph_id": shot_review["graph_id"],
            "compile_digest": receipt["normalized_input_digest"],
            "shots": rows,
            "observation_digest": fingerprint(evidence),
        }
        (bundle / "review.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        (bundle / "index.html").write_text(_html(rows), encoding="utf-8")
        if otio:
            export_otio(rows, bundle / "picture.otio")
        os.rename(bundle, out)
    return report


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--receipt", required=True, type=Path)
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--otio", action="store_true")
    args = parser.parse_args(argv)
    try:
        build(args.receipt, args.input, args.out, args.otio)
    except (ImportError, KeyError, ValueError, OSError) as exc:
        parser.exit(1, f"review: {exc}\n")
    print(args.out / "index.html")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
