"""Compare scheduled and clean frame measurements on the bundled two-color clip."""

import argparse
import copy
import json
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))
from kubrick.plan.shot_intent import compile_review  # noqa: E402


def evaluate(chain: bool, count: int) -> dict:
    frames = [{"frame_id": f"shot-{i:03d}", "node_states": {"badge": "visible"},
               "object_states": {}} for i in range(count)]
    state = {"frames": frames, "graph_id": "revision-benchmark"}
    rules = {}
    for index, frame in enumerate(frames):
        rules[frame["frame_id"]] = {
            "facts": [{"field": "node_states", "key": "badge", "value": "visible"}],
            "depends_on": [frames[index - 1]["frame_id"]] if chain and index else [],
        }
    brief = {"shot_contract": rules}
    packet = {"shots": [{"imagePrompt": "visible", "durationSeconds": 4} for _ in frames]}
    earlier = compile_review(brief, state, packet)
    revised = copy.deepcopy(packet)
    revised["shots"][0]["durationSeconds"] = 6
    edited = compile_review(brief, state, revised, previous=earlier)
    clean = compile_review(brief, state, revised)
    assert not (earlier["errors"] or edited["errors"] or clean["errors"])
    assert edited["shots"] == clean["shots"]
    movie = ROOT / "examples/local-review/colors.mp4"

    def measure(shots, indices, prior=None):
        result = dict(prior or {})
        start = time.perf_counter()
        for i in indices:
            # The selected frame crosses from red to blue for the four-to-six-second edit.
            instant = shots["shots"][i]["durationSeconds"] * 0.4
            result[i] = subprocess.check_output([
                "ffmpeg", "-nostdin", "-v", "error", "-ss", str(instant), "-i", str(movie),
                "-map", "0:v:0", "-frames:v", "1", "-f", "hash", "-hash", "sha256", "-",
            ], text=True).strip()
            assert result[i].startswith("SHA256=")
        return result, round(time.perf_counter() - start, 3)

    prior, baseline_seconds = measure(packet, range(count))
    affected = {row["shot_id"] for row in edited["recheck"] if "take" in row["artifacts"]}
    indices = [i for i, f in enumerate(frames) if f["frame_id"] in affected]
    measured, incremental_seconds = measure(revised, indices, prior)
    oracle, full_seconds = measure(revised, range(count))
    assert measured == oracle and prior[0] != oracle[0]
    assert len(indices) == (count if chain else 1)
    return {"shots": count, "edit": "first duration 4 to 6 s", "chain": chain,
            "baseline_frame_checks": count, "incremental_frame_checks": len(indices),
            "clean_rebuild_frame_checks": count, "incremental_matches_clean": True,
            "scheduled_shots": len(edited["recheck"]), "baseline_seconds": baseline_seconds,
            "incremental_seconds": incremental_seconds, "clean_rebuild_seconds": full_seconds}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--shots", type=int, default=100)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if args.shots < 1:
        parser.error("--shots must be positive")
    report = [evaluate(chain, args.shots) for chain in (False, True)]
    data = json.dumps(report, indent=2)
    print(data)
    if args.out:
        args.out.write_text(data + "\n", encoding="utf-8")
