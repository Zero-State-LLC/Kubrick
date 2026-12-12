"""Audio render routing before any paid provider call.

ElevenLabs is approved only with boolean consent, a passing credit check,
and a finite estimate. The approval does not submit a job. Local and
procedural placeholders record 0 credits. A missing paid figure stays null.
"""
from __future__ import annotations

import math
from collections.abc import Mapping

from kubrick.qc.audio_take_lifecycle import reduce_audio_take
from kubrick.runtime.value_coerce import as_mapping, as_number

_PAID = frozenset({"elevenlabs"})
_LOCAL = frozenset({"local_placeholder", "procedural"})
_ASSETS = {
    "local_placeholder": "procedural_silence",
    "procedural": "procedural_tone",
}


def _finite(value: object) -> float | None:
    number = as_number(value)
    if number is None or not math.isfinite(number) or number < 0:
        return None
    return number


def _shown(value: float) -> int | float:
    return int(value) if value.is_integer() else value


def _step(result: Mapping[str, object]) -> dict[str, object]:
    return {key: result[key] for key in ("from", "event", "state", "accepted", "code")}


def _paid_block(request: Mapping[str, object]) -> tuple[str | None, float | None]:
    """Return a refusal code and the finite estimate, or None when the guard can pass."""
    if request.get("consent") is not True or request.get("credit_check") != "pass":
        return "PRE_SPEND_REFUSED", None
    estimate = _finite(request.get("estimate_credits")) if "estimate_credits" in request else None
    if "estimate_credits" not in request or estimate is None:
        return "CREDITS_NOT_COMPUTABLE", None
    if "cap_credits" in request and request.get("cap_credits") is not None:
        cap = _finite(request.get("cap_credits"))
        if cap is None:
            return "CAP_NOT_COMPUTABLE", None
        if estimate > cap:
            return "CAP_EXCEEDED", None
    return None, estimate


def _payload(
    *,
    status: str,
    lifecycle: str,
    code: str,
    message: str,
    provider: object,
    credits: object,
    consent: object,
    asset: dict[str, object] | None,
    trace: list[dict[str, object]],
) -> dict[str, object]:
    return {
        "status": status,
        "authority": status,
        "lifecycle": lifecycle,
        "code": code,
        "message": message,
        "provider": provider if isinstance(provider, str) else None,
        "executes": False,
        "spend": {
            "credits": credits,
            "live_call": False,
            "consent": consent is True,
        },
        "asset": asset,
        "trace": trace,
    }


def route_audio(request: object) -> dict[str, object]:
    """Route one audio render. This function does not call a provider."""
    trace: list[dict[str, object]] = []
    state = "UNSCORED"
    body = as_mapping(request)

    def fire(event: str, context: Mapping[str, object] | None = None) -> Mapping[str, object]:
        nonlocal state
        result = reduce_audio_take(state, event, context)
        trace.append(_step(result))
        if result.get("accepted") is True:
            state = str(result["state"])
        return result

    if body is None:
        fire("REJECT_SPEC")
        return _payload(
            status="NOT_COMPUTABLE",
            lifecycle=state,
            code="CONTRACT_INVALID",
            message="audio spend request is not an object",
            provider=None,
            credits=None,
            consent=False,
            asset=None,
            trace=trace,
        )
    contract = as_mapping(body.get("contract"))
    shot = contract.get("shot_id") if contract is not None else None
    shot_id = shot.strip() if isinstance(shot, str) else ""
    provider = body.get("provider")
    provider_name = provider if isinstance(provider, str) else ""
    if not shot_id:
        fire("REJECT_SPEC")
        return _payload(
            status="NOT_COMPUTABLE",
            lifecycle=state,
            code="CONTRACT_INVALID",
            message="audio contract needs a shot id",
            provider=provider_name or None,
            credits=None,
            consent=body.get("consent"),
            asset=None,
            trace=trace,
        )
    if provider_name not in _PAID and provider_name not in _LOCAL:
        fire("REJECT_SPEC")
        return _payload(
            status="NOT_COMPUTABLE",
            lifecycle=state,
            code="UNKNOWN_PROVIDER",
            message="audio provider is not a paid route or a zero-spend placeholder",
            provider=provider_name or None,
            credits=None,
            consent=body.get("consent"),
            asset=None,
            trace=trace,
        )
    fire("VALIDATE_SPEC")
    fire("REQUEST_PRE_SPEND")
    if provider_name in _LOCAL:
        fire("SELECT_PLACEHOLDER")
        return _payload(
            status="PROPOSED",
            lifecycle=state,
            code="PLACEHOLDER_ONLY",
            message="zero-spend audio placeholder",
            provider=provider_name,
            credits=0,
            consent=body.get("consent"),
            asset={"kind": _ASSETS[provider_name], "label": "PLACEHOLDER", "shot_id": shot_id},
            trace=trace,
        )
    reason, estimate = _paid_block(body)
    approved = fire("APPROVE_PAID", {
        "consent": body.get("consent"),
        "credit_check": body.get("credit_check"),
        "estimate_ok": reason is None,
    })
    if approved.get("accepted") is not True:
        fire("DENY_PAID")
        return _payload(
            status="NOT_COMPUTABLE",
            lifecycle=state,
            code=reason or "PRE_SPEND_REFUSED",
            message="paid audio render was not approved",
            provider=provider_name,
            credits=None,
            consent=body.get("consent"),
            asset=None,
            trace=trace,
        )
    return _payload(
        status="PROPOSED",
        lifecycle=state,
        code="APPROVED_FOR_RENDER",
        message="paid audio render is approved and has not been submitted",
        provider=provider_name,
        credits=None if estimate is None else _shown(estimate),
        consent=True,
        asset=None,
        trace=trace,
    )


def route_elevenlabs(
    estimate: object,
    *,
    consent: object,
    credit_check: object,
    contract: Mapping[str, object],
    cap_credits: object = None,
) -> dict[str, object]:
    """Map a fixture ElevenLabs estimate onto the router. No provider call."""
    quoted = as_mapping(estimate)
    request: dict[str, object] = {
        "provider": "elevenlabs",
        "contract": dict(contract),
        "consent": consent,
        "credit_check": credit_check,
    }
    if quoted is not None and "total_credits" in quoted:
        request["estimate_credits"] = quoted.get("total_credits")
    if cap_credits is not None:
        request["cap_credits"] = cap_credits
    elif quoted is not None and quoted.get("cap_credits") is not None:
        request["cap_credits"] = quoted.get("cap_credits")
    return route_audio(request)
