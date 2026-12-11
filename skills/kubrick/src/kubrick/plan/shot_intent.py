"""Join authored beat locks to propagated frame states and operator review."""

from __future__ import annotations

from kubrick.runtime.runtime_identity import value_digest as fingerprint


def compile_review(brief, state, packet=None, previous=None):
    rules = brief.get("shot_contract", {})
    frames = state["frames"]
    by_id = {f["frame_id"]: f for f in frames}
    if len(by_id) != len(frames):
        raise ValueError("duplicate storyboard frame id")
    if not isinstance(rules, dict) or set(rules) - by_id.keys():
        raise ValueError("shot contract references an unknown frame")
    public = {f["frame_id"]: f for f in (packet or {}).get("frames", [])}
    if packet and "shots" in packet:
        # Keyframe uses an ordered shot array in its public movie contract.
        movie_shots = packet["shots"]
        if len(movie_shots) != len(frames):
            raise ValueError("Keyframe shot count differs from storyboard")
        public = {
            f["frame_id"]: {"prompt": s.get("imagePrompt", "")} for f, s in zip(frames, movie_shots)
        }
    old = {s["shot_id"]: s["evidence_key"] for s in (previous or {}).get("shots", [])}
    keys: dict[str, str] = {}
    shots, errors = [], []
    for frame in frames:
        shot = frame["frame_id"]
        rule = rules.get(shot, {})
        if rules and not rule:
            errors.append(f"{shot}: missing shot contract")
        prior = rule.get("depends_on", [])
        if any(p not in keys for p in prior):
            errors.append(f"{shot}: dependencies must identify earlier frames")
        facts = rule.get("facts", [])
        if rule and not facts:
            errors.append(f"{shot}: missing visible lock")
        verified = []
        for fact in facts:
            field, key, expected = fact["field"], fact.get("key"), fact.get("value")
            if not expected:
                errors.append(f"{shot}: missing {field}.{key or ''}")
                continue
            observed = frame.get(field, {})
            match = (
                observed.get(key) == expected
                if isinstance(observed, dict)
                else isinstance(observed, list) and expected in observed
            )
            if not match:
                errors.append(
                    f"{shot}: {field}.{key or ''} expected {expected!r}, observed {observed!r}"
                )
            if (
                packet
                and str(expected).casefold()
                not in str(public.get(shot, {}).get("prompt", "")).casefold()
            ):
                errors.append(f"{shot}: provider prompt missing {expected!r}")
            verified.append(expected)
        facts_for_review = {
            "cause": rule.get("cause") or brief.get("dramatic_problem"),
            "motif_owner": {k: v for k, v in frame.get("motif_ownership", {}).items() if v},
            "prior_state": {p: by_id[p]["object_states"] for p in prior if p in by_id},
            "state_change": rule.get("change") or frame.get("required_mutations"),
            "persistent_consequence": frame.get("residue", []),
            "visible_locks": verified,
            "object_states": frame.get("object_states", {}),
            "node_states": frame.get("node_states", {}),
            "material_states": frame.get("material_states", {}),
            "light_states": frame.get("light_states", {}),
        }
        keys[shot] = fingerprint(
            [facts_for_review, public.get(shot, {}).get("prompt"), [keys.get(p) for p in prior]]
        )
        shots.append(dict(shot_id=shot, evidence_key=keys[shot], **facts_for_review))
    affected = [s for s in keys if keys[s] != old.get(s)] if previous else []
    return {
        "authority": "PROPOSED",
        "graph_id": state["graph_id"],
        "shots": shots,
        "errors": errors,
        "recheck": [
            {"shot_id": s, "artifacts": ["provider_packet", "board", "take"]} for s in affected
        ],
        "removed": sorted(old.keys() - keys.keys()),
    }
