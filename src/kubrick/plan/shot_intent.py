"""Join authored beat locks to propagated frame states and operator review."""

from __future__ import annotations

from kubrick.gates.board_image_plan import on_screen
from kubrick.gates.hold_scope import frame_view, shot_location
from kubrick.plan.revision_evidence import (
    ARTIFACTS,
    MEDIA_KEY_VERSION,
    VERSION,
    CarrierIdentities,
    artifact_keys,
)
from kubrick.plan.storyboard import chain_source, characters_of
from kubrick.runtime.runtime_identity import value_digest as fingerprint


def compile_review(
    brief, state, packet=None, previous=None, *, plan=None, asset_base=None, asset_root=None,
):
    rules = brief.get("shot_contract", {})
    frames = state["frames"]
    by_id = {f["frame_id"]: f for f in frames}
    if len(by_id) != len(frames):
        raise ValueError("duplicate storyboard frame id")
    if not isinstance(rules, dict) or set(rules) - by_id.keys():
        raise ValueError("shot contract references an unknown frame")
    packet = packet or {}
    public = {f["frame_id"]: f for f in packet.get("frames", [])}
    if "shots" in packet:
        # Keyframe uses an ordered shot array in its public movie contract.
        movie_shots = packet["shots"]
        if len(movie_shots) != len(frames):
            raise ValueError("Keyframe shot count differs from storyboard")
        public = {f["frame_id"]: s for f, s in zip(frames, movie_shots)}
    old = {s["shot_id"]: s for s in (previous or {}).get("shots", [])}
    previous_version = (previous or {}).get("evidence_key_version")
    keys: dict[str, dict[str, str]] = {}
    shots, errors, recheck = [], [], []
    document = {**state, **(plan or {})}
    authored = {
        spec.get("frame_id", f"frame-{ordinal:03d}"): spec
        for ordinal, spec in enumerate((plan or {}).get("frames", []), start=1)
    }
    candidates = ("provider", "aspectRatio", "style", "qualityPreset",
                  "referenceImages", "reference_images")
    carrier = CarrierIdentities(asset_base, asset_root)
    cut_ranges = {
        row["shot"]: (row["source_in"], row["source_out"])
        for row in packet.get("cut_list", [])
    }
    latent = packet.get("shared_latent_graph") or {}
    shared = carrier({
        **{name: packet[name] for name in candidates if name in packet},
        **{name: document[name] for name in ("reference_images", "board_image_gate")
           if name in document},
        **{name: latent[name] for name in ("continuity_rules", "prohibited_resets")
           if latent.get(name)},
    })
    continuity = {}
    costs = packet.get("spend_estimate") or {}
    prices = {item["shot"]: item["credits"] for item in costs.get("shots", [])
              if isinstance(item, dict) and isinstance(item.get("shot"), str)
              and type(item.get("credits")) in (int, float) and item["credits"] >= 0}
    for frame in frames:
        shot = frame["frame_id"]
        provider_shot = public.get(shot, {})
        image_prompt = provider_shot.get("imagePrompt", provider_shot.get("prompt", ""))
        rule = rules.get(shot, {})
        if rules and not rule:
            errors.append(f"{shot}: missing shot contract")
        prior = rule.get("depends_on", [])
        if any(p not in keys for p in prior):
            errors.append(f"{shot}: dependencies must identify earlier frames")
        source = None
        start = provider_shot.get("startImage")
        if isinstance(start, dict) and "sourceFrame" in start:
            name = start["sourceFrame"]
            if isinstance(name, str) and name in keys:
                source = (name, keys[name]["take"])
            else:
                errors.append(f"{shot}: startImage.sourceFrame {name!r} must name an earlier frame")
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
            if packet and str(expected).casefold() not in str(image_prompt).casefold():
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
        current, direct = artifact_keys(
            shot, facts_for_review, frame, authored.get(shot, {}), provider_shot, shared,
            document, [(name, keys.get(name, {})) for name in prior], source, carrier,
            cut_range=cut_ranges.get(shot),
        )
        merged = {**authored.get(shot, {}), **frame}
        parents = list(prior)
        for linked in (source[0] if source else None, chain_source(merged)):
            if linked and linked in keys and linked not in parents:
                parents.append(linked)
        continuity[shot] = {
            "depends_on": parents,
            "cast": on_screen(merged, list(characters_of(document))),
            "location": shot_location(document, merged),
            "view": frame_view(merged),
            "wardrobe": merged.get("wardrobe"),
            "props": list(frame.get("object_states", {})),
            "regeneration_credits": prices.get(shot) if costs.get("status") == "INFERRED" else None,
        }
        keys[shot] = current
        shots.append(dict(shot_id=shot, evidence_key=fingerprint(current),
                          artifact_keys=current, artifact_inputs=direct, **facts_for_review))
        if previous is not None:
            changed = _changes(current, direct, old.get(shot), previous_version)
            if changed:
                recheck.append({"shot_id": shot, "artifacts": list(changed), "reasons": changed})
    return {
        "authority": "PROPOSED",
        "graph_id": state["graph_id"],
        "evidence_key_version": VERSION,
        "shots": shots,
        "continuity": continuity,
        "errors": errors,
        # Compile still produces the full plan. These are proposed follow-up checks.
        "recheck": recheck,
        "removed": sorted(old.keys() - keys.keys()),
    }


def _changes(current, direct, previous_shot, previous_version):
    if previous_shot is None:
        return dict.fromkeys(ARTIFACTS, "added")
    old_keys = previous_shot.get("artifact_keys")
    old_inputs = previous_shot.get("artifact_inputs")
    if (previous_version not in (MEDIA_KEY_VERSION, VERSION)
            or not isinstance(old_keys, dict) or not isinstance(old_inputs, dict)):
        return dict.fromkeys(ARTIFACTS, "legacy")
    changed = {}
    for name in ARTIFACTS:
        if (name not in old_keys or name not in old_inputs
                or (name == "editorial" and previous_version == MEDIA_KEY_VERSION)):
            changed[name] = "legacy"
        elif current[name] != old_keys[name] or direct[name] != old_inputs[name]:
            changed[name] = "direct" if direct[name] != old_inputs[name] else "upstream"
    return changed
