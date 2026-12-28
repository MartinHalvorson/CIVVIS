#!/usr/bin/env python3
"""Atomic, idempotent scoreboard snapshot refresher (`CIVVIS_SCOREBOARD_REFRESH_CMD` target).

Exports or copies a validated scoreboard JSON snapshot (same schema as
`~/.civvis-scoreboard-live.json`, produced by `beta/elo_page.py`), stamps a
fresh ISO-8601 UTC `generated_utc` timestamp, and replaces the target file
atomically (`tempfile` + `os.fsync` + `os.replace`). On any fetch, parse, or
validation failure it exits non-zero and leaves any prior valid snapshot
untouched.

    # Default: export from the local repo via `beta/elo_page.py`
    python3 tools/refresh_scoreboard_snapshot.py --output ~/.civvis-scoreboard-live.json

    # Refresh from a local exported JSON file (scoreboard or full elo_page envelope)
    python3 tools/refresh_scoreboard_snapshot.py --source-json /path/to/elo.json --output {scoreboard}

    # Refresh from an arbitrary producer command writing JSON to stdout
    python3 tools/refresh_scoreboard_snapshot.py --source-cmd "python3 beta/elo_page.py ." --output {scoreboard}

    # Recommended supervisor conductor hook:
    export CIVVIS_SCOREBOARD_REFRESH_CMD="python3 tools/refresh_scoreboard_snapshot.py --output {scoreboard}"
"""

from __future__ import annotations

import argparse
import datetime
import json
import math
import os
import shlex
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
sys.path.insert(0, str(HERE))

import scoreboard_scheduler as sched  # noqa: E402

#: Default timeout (seconds) when running an external `--source-cmd` exporter.
DEFAULT_SOURCE_TIMEOUT_S = 120.0


def _format_utc(epoch: float) -> str:
    return datetime.datetime.fromtimestamp(epoch, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def validate_scoreboard_snapshot(payload: Any) -> dict[str, Any]:
    """Validate and normalize a scoreboard snapshot or full `beta/elo_page.py` envelope.

    Accepts either a raw scoreboard dict (`{"columns": [...], "rows": [...]}`)
    or an `elo_page.record(...)` envelope (`{"scoreboard": {...}}`). Raises
    `ValueError` on any missing or malformed structure.
    """
    if not isinstance(payload, dict):
        raise ValueError("scoreboard payload must be a JSON object")

    board = payload.get("scoreboard") if isinstance(payload.get("scoreboard"), dict) else payload
    if not isinstance(board, dict):
        raise ValueError("scoreboard payload has no valid scoreboard object")

    columns = board.get("columns")
    if not isinstance(columns, list) or not columns:
        raise ValueError("scoreboard snapshot must contain a non-empty 'columns' list")
    known_keys = set(sched.COLUMN_SPECS)
    seen_keys: list[str] = []
    for idx, col in enumerate(columns):
        if not isinstance(col, dict) or not isinstance(col.get("key"), str) or not col["key"].strip():
            raise ValueError(f"scoreboard column[{idx}] is missing a valid string 'key'")
        seen_keys.append(col["key"].strip())
    if not any(key in known_keys for key in seen_keys):
        raise ValueError(
            f"scoreboard columns {seen_keys!r} match none of the known columns {sorted(known_keys)!r}"
        )

    rows = board.get("rows")
    if not isinstance(rows, list) or not rows:
        raise ValueError("scoreboard snapshot must contain a non-empty 'rows' list")
    for idx, row in enumerate(rows):
        if not isinstance(row, dict):
            raise ValueError(f"scoreboard row[{idx}] must be an object")
        if not isinstance(row.get("kind"), str) or not row["kind"].strip():
            raise ValueError(f"scoreboard row[{idx}] is missing a string 'kind'")
        if not isinstance(row.get("elo"), dict):
            raise ValueError(f"scoreboard row[{idx}] is missing an 'elo' object")

    return dict(board)


def stamp_generated_utc(board: dict[str, Any], *, now: float | None = None) -> dict[str, Any]:
    """Return a copy of `board` stamped with a fresh ISO-8601 UTC `generated_utc`."""
    epoch = time.time() if now is None else float(now)
    if not math.isfinite(epoch) or epoch <= 0.0:
        raise ValueError("timestamp epoch must be a positive finite number")
    stamped = dict(board)
    stamped["generated_utc"] = _format_utc(epoch)
    return stamped


def write_snapshot_atomically(target: Path, snapshot: dict[str, Any]) -> Path:
    """Serialize `snapshot` to a sibling temp file, fsync, and `os.replace` atomically."""
    resolved = target.expanduser()
    resolved.parent.mkdir(parents=True, exist_ok=True)
    serialized = json.dumps(snapshot, ensure_ascii=False, indent=2) + "\n"
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            "w",
            encoding="utf-8",
            dir=resolved.parent,
            prefix=f".{resolved.name}.",
            suffix=".tmp",
            delete=False,
        ) as handle:
            temporary = handle.name
            handle.write(serialized)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, resolved)
    except OSError:
        if temporary:
            Path(temporary).unlink(missing_ok=True)
        raise
    return resolved


def load_from_file(path: Path) -> Any:
    """Load raw JSON payload from an existing local file."""
    resolved = path.expanduser()
    return json.loads(resolved.read_text(encoding="utf-8"))


def load_from_command(cmd: str, *, timeout_s: float = DEFAULT_SOURCE_TIMEOUT_S) -> Any:
    """Invoke a producer command and parse its JSON stdout."""
    if not cmd or not cmd.strip():
        raise ValueError("--source-cmd must be a non-empty command")
    if not math.isfinite(timeout_s) or timeout_s <= 0.0:
        raise ValueError("--timeout-s must be a positive finite number")
    argv = shlex.split(cmd)
    if not argv:
        raise ValueError("--source-cmd parsed to empty argv")
    try:
        completed = subprocess.run(
            argv,
            capture_output=True,
            text=True,
            timeout=timeout_s,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise RuntimeError(f"source command timed out after {timeout_s:.0f}s") from exc
    except OSError as exc:
        raise RuntimeError(f"source command could not start: {exc}") from exc
    if completed.returncode != 0:
        detail = (completed.stderr or completed.stdout or "").strip().splitlines()
        tail = f": {detail[-1]}" if detail else ""
        raise RuntimeError(f"source command exited {completed.returncode}{tail}")
    try:
        return json.loads(completed.stdout)
    except ValueError as exc:
        raise ValueError(f"source command produced invalid JSON: {exc}") from exc


def load_from_elo_page(repo: Path) -> Any:
    """Export the live scoreboard directly from `beta/elo_page.py` for `repo`."""
    beta_dir = str(REPO / "beta")
    if beta_dir not in sys.path:
        sys.path.insert(0, beta_dir)
    import elo_page  # noqa: PLC0415

    record = elo_page.record(repo.expanduser())
    if not isinstance(record, dict) or not isinstance(record.get("scoreboard"), dict):
        raise RuntimeError(f"beta/elo_page.py returned no scoreboard for {repo}")
    return record


def refresh_snapshot(
    *,
    output_path: Path,
    source_json: Path | None = None,
    source_cmd: str | None = None,
    repo: Path = REPO,
    timeout_s: float = DEFAULT_SOURCE_TIMEOUT_S,
    now: float | None = None,
    check_only: bool = False,
) -> dict[str, Any]:
    """Fetch, validate, timestamp-stamp, and atomically write a scoreboard snapshot."""
    if source_json is not None and source_cmd is not None:
        raise ValueError("specify at most one of source_json and source_cmd")
    if source_json is not None:
        raw = load_from_file(source_json)
        source_label = f"file:{source_json}"
    elif source_cmd is not None:
        raw = load_from_command(source_cmd, timeout_s=timeout_s)
        source_label = "command"
    else:
        raw = load_from_elo_page(repo)
        source_label = f"elo_page:{repo}"

    validated = validate_scoreboard_snapshot(raw)
    stamped = stamp_generated_utc(validated, now=now)
    written = False
    if not check_only:
        write_snapshot_atomically(output_path, stamped)
        written = True

    return {
        "output": str(output_path.expanduser()),
        "source": source_label,
        "generated_utc": stamped["generated_utc"],
        "columns": len(stamped["columns"]),
        "rows": len(stamped["rows"]),
        "written": written,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--output",
        default=None,
        metavar="PATH",
        help=(
            "target scoreboard JSON path "
            "(default: $CIVVIS_SCOREBOARD_PATH or ~/.civvis-scoreboard-live.json)"
        ),
    )
    source = parser.add_mutually_exclusive_group()
    source.add_argument(
        "--source-json",
        type=Path,
        default=None,
        metavar="PATH",
        help="read and validate a scoreboard JSON file (or full beta/elo_page.py envelope)",
    )
    source.add_argument(
        "--source-cmd",
        default=None,
        metavar="CMD",
        help="run an exporter command whose stdout is scoreboard JSON (or elo_page envelope)",
    )
    parser.add_argument(
        "--repo",
        type=Path,
        default=REPO,
        metavar="DIR",
        help="repository root passed to beta/elo_page.py when no --source-* flag is given",
    )
    parser.add_argument(
        "--timeout-s",
        type=float,
        default=DEFAULT_SOURCE_TIMEOUT_S,
        metavar="SECONDS",
        help=f"timeout in seconds for --source-cmd (default: {DEFAULT_SOURCE_TIMEOUT_S:.0f})",
    )
    parser.add_argument(
        "--check-only",
        action="store_true",
        help="validate the snapshot without writing --output",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="emit machine-readable refresh summary as JSON",
    )
    args = parser.parse_args(argv)
    if not math.isfinite(args.timeout_s) or args.timeout_s <= 0.0:
        parser.error("--timeout-s must be a positive finite number")

    target_str = args.output or os.environ.get("CIVVIS_SCOREBOARD_PATH") or str(sched.DEFAULT_SCOREBOARD)
    output_path = Path(target_str).expanduser()

    try:
        summary = refresh_snapshot(
            output_path=output_path,
            source_json=args.source_json,
            source_cmd=args.source_cmd,
            repo=args.repo,
            timeout_s=args.timeout_s,
            check_only=args.check_only,
        )
    except (OSError, ValueError, RuntimeError) as error:
        print(f"refresh_scoreboard_snapshot: {error}", file=sys.stderr)
        return 1

    if args.json:
        print(json.dumps(summary, indent=2, sort_keys=True))
    else:
        verb = "validated" if args.check_only else "refreshed"
        print(
            f"refresh_scoreboard_snapshot: {verb} {summary['output']} "
            f"({summary['columns']} columns, {summary['rows']} rows, "
            f"generated_utc={summary['generated_utc']})"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
