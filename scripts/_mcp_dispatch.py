#!/usr/bin/env python3
"""Run an installed CLI shim with exact option names for MCP requests."""

from __future__ import annotations

import argparse
import runpy
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from kubrick.paths import SCRIPTS  # noqa: E402
from kubrick.runtime.caller_paths import project_path_value  # noqa: E402
from kubrick.runtime.project_context import project_root  # noqa: E402

_ORIGINAL_INIT = argparse.ArgumentParser.__init__
_ORIGINAL_GET_VALUE = argparse.ArgumentParser._get_value


def _project_parser_init(parser, *args, **kwargs):
    kwargs["allow_abbrev"] = False
    kwargs["fromfile_prefix_chars"] = None
    _ORIGINAL_INIT(parser, *args, **kwargs)


def _project_arg_value(parser, action, arg_string):
    # argparse applies this after selecting the actual option, for every value
    # of repeated, multivalue and positional arguments.
    flag = next((name for name in action.option_strings if name.startswith("--")), "")
    force_path = action.type is Path or (
        flag == "--retake" and Path(sys.argv[0]).name == "take_ledger.py"
    )
    try:
        arg_string = project_path_value(
            flag, arg_string, project_root(), force_path=force_path,
        )
    except (OSError, RuntimeError, ValueError) as exc:
        raise argparse.ArgumentError(action, str(exc)) from exc
    return _ORIGINAL_GET_VALUE(parser, action, arg_string)


def main() -> None:
    script = Path(sys.argv[1]).resolve(strict=True)
    if script.parent != SCRIPTS:
        raise SystemExit("MCP dispatch requires a packaged Kubrick script")
    setattr(argparse.ArgumentParser, "__init__", _project_parser_init)
    setattr(argparse.ArgumentParser, "_get_value", _project_arg_value)
    sys.argv = [str(script), *sys.argv[2:]]
    runpy.run_path(str(script), run_name="__main__")


if __name__ == "__main__":
    main()
