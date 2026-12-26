#!/usr/bin/env python3
"""Run every checked-in differential corpus as a reviewable fidelity ratchet.

The comparator's unit tests prove individual rules.  These corpora prove that
sanitized multi-turn replays remain ordered transition streams: transport
metadata and mathematical-set order may vary, while state, yields, city growth,
combat, religion, diplomacy, modifiers, action order, and frame boundaries may
not.  Each manifest is committed so a fixture or canonicalisation change
requires an explicit review update, and every corpus is discovered by glob so
a new fixture cannot quietly go unchecked.
"""

from __future__ import annotations

import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
TOOLS = ROOT / "tools"
sys.path.insert(0, str(TOOLS))

import civ6_differential as differential  # noqa: E402


FIXTURE_DIR = ROOT / "tests/fixtures/differential"
ORACLE_PATH = FIXTURE_DIR / "golden.jsonl"
CANDIDATE_PATH = FIXTURE_DIR / "candidate.jsonl"
MANIFEST_PATH = FIXTURE_DIR / "manifest.json"


def _canonical_hashes(trace: differential.Trace) -> list[dict[str, object]]:
    return [
        {
            "key": list(frame.key),
            "kind": frame.kind,
            "sha256": differential.state_hash(
                differential.canonical_payload(frame.payload)
            ),
        }
        for frame in trace.frames
    ]


def _fail(message: str) -> int:
    print(f"differential golden ratchet: {message}", file=sys.stderr)
    return 1


def discover_corpora(directory: Path = FIXTURE_DIR) -> list[tuple[str, Path, Path, Path]]:
    """Discover every ``*manifest.json`` corpus pair in ``directory``."""
    manifests = sorted(directory.glob("*manifest.json"))
    corpora: list[tuple[str, Path, Path, Path]] = []
    for manifest in manifests:
        prefix = manifest.name[: -len("manifest.json")]
        oracle = directory / f"{prefix}golden.jsonl"
        candidate = directory / f"{prefix}candidate.jsonl"
        label = prefix.rstrip("_") or "default"
        corpora.append((label, oracle, candidate, manifest))
    return corpora


def _write_mutated_trace(
    source_path: Path, target_path: Path, mutator
) -> None:
    lines = [
        json.loads(line)
        for line in source_path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    mutated = mutator(lines)
    target_path.write_text(
        "\n".join(json.dumps(record, separators=(",", ":")) for record in mutated) + "\n",
        encoding="utf-8",
    )


def _run_probes(oracle_path: Path, candidate_path: Path, probes: list[tuple]) -> str | None:
    cli = str(TOOLS / "civ6_differential.py")
    with tempfile.TemporaryDirectory() as temporary:
        temp_dir = Path(temporary)
        for label, mutator, expected_type, expected_turn, expected_phase, expected_path in probes:
            mutated_path = temp_dir / f"{label}.jsonl"
            _write_mutated_trace(candidate_path, mutated_path, mutator)
            proc = subprocess.run(
                [
                    sys.executable,
                    cli,
                    "--oracle",
                    str(oracle_path),
                    "--candidate",
                    str(mutated_path),
                    "--require-contiguous",
                    "--json",
                ],
                check=False,
                capture_output=True,
                text=True,
            )
            if proc.returncode != 1:
                return (
                    f"fault probe {label} exited with {proc.returncode} instead of 1: "
                    f"stderr={proc.stderr!r}"
                )
            report = json.loads(proc.stdout)
            if report.get("equal"):
                return f"fault probe {label} reported equal=True"
            drift = report.get("first_divergence") or {}
            if drift.get("type") != expected_type:
                return f"fault probe {label}: expected type {expected_type!r}, got {drift!r}"
            if drift.get("path") != expected_path:
                return f"fault probe {label}: expected path {expected_path!r}, got {drift.get('path')!r}"
            if expected_type in ("state", "frame_count"):
                frame = drift.get("frame") or {}
                if frame.get("turn") != expected_turn or frame.get("phase") != expected_phase:
                    return (
                        f"fault probe {label}: expected frame ({expected_turn}, {expected_phase}), "
                        f"got {frame!r}"
                    )
    return None


def _check_live_mirror_fault_injections(oracle_path: Path, candidate_path: Path) -> str | None:
    """Exercise mirror-sync fault injection probes on the sanitized bridge corpus."""

    def mutate_frame(turn: int, phase: str, fn):
        def apply(records: list[dict]) -> list[dict]:
            out = copy.deepcopy(records)
            for rec in out:
                if rec.get("turn") == turn and rec.get("phase") == phase:
                    fn(rec)
                    return out
            raise AssertionError(f"missing frame ({turn}, {phase})")

        return apply

    probes = [
        (
            "mirror_turn2_city_pop",
            mutate_frame(2, "setup", lambda r: r["state"]["cities"][0].__setitem__("pop", 5)),
            "state",
            2,
            "setup",
            "/cities/0/pop",
        ),
        (
            "mirror_turn3_gold_drift",
            mutate_frame(3, "setup", lambda r: r["state"].__setitem__("gold", 1700)),
            "state",
            3,
            "setup",
            "/gold",
        ),
        (
            "mirror_turn4_unit_x_drift",
            mutate_frame(4, "setup", lambda r: r["state"]["units"][0].__setitem__("x", 999)),
            "state",
            4,
            "setup",
            "/units/0/x",
        ),
        (
            "mirror_turn5_revealed_plots_drift",
            mutate_frame(5, "end", lambda r: r.__setitem__("revealed_plots", 0)),
            "state",
            5,
            "end",
            "/revealed_plots",
        ),
    ]
    return _run_probes(oracle_path, candidate_path, probes)


def _check_live_mirror_midgame_fault_injections(
    oracle_path: Path, candidate_path: Path
) -> str | None:
    """Exercise combat HP/XP, envoy, and religion fault probes on the mid-game bridge corpus."""

    def mutate_frame(turn: int, phase: str, fn):
        def apply(records: list[dict]) -> list[dict]:
            out = copy.deepcopy(records)
            for rec in out:
                if rec.get("turn") == turn and rec.get("phase") == phase:
                    fn(rec)
                    return out
            raise AssertionError(f"missing frame ({turn}, {phase})")

        return apply

    probes = [
        (
            "midgame_turn95_combat_hp",
            mutate_frame(95, "setup", lambda r: r["state"]["units"][0].__setitem__("hp", 17)),
            "state",
            95,
            "setup",
            "/units/0/hp",
        ),
        (
            "midgame_turn96_combat_xp",
            mutate_frame(96, "setup", lambda r: r["state"]["units"][0].__setitem__("xp", 99)),
            "state",
            96,
            "setup",
            "/units/0/xp",
        ),
        (
            "midgame_turn96_religion_followers",
            mutate_frame(
                96,
                "setup",
                lambda r: r["state"]["cities"][0]["religion_followers"].__setitem__("Buddhism", 13),
            ),
            "state",
            96,
            "setup",
            "/cities/0/religion_followers/Buddhism",
        ),
        (
            "midgame_turn97_diplomacy_envoys",
            mutate_frame(
                97,
                "setup",
                lambda r: r["state"]["diplomacy"]["envoys"].__setitem__("Cardiff", 10),
            ),
            "state",
            97,
            "setup",
            "/diplomacy/envoys/Cardiff",
        ),
    ]
    return _run_probes(oracle_path, candidate_path, probes)


def _check_cli_fault_injections(oracle_path: Path, candidate_path: Path) -> str | None:
    """Exercise semantic and structural fault injection end-to-end via the CLI.

    A ratchet that only ever checks equal traces can silently stop comparing
    payloads after a refactor.  Each probe perturbs one domain field in a copy
    of the multi-turn candidate and verifies that ``civ6_differential.py`` exits
    with status 1 and localizes the drift to the exact turn, phase, and RFC 6901
    JSON pointer.
    """

    def mutate_frame(turn: int, phase: str, fn):
        def apply(records: list[dict]) -> list[dict]:
            out = copy.deepcopy(records)
            for rec in out:
                if rec.get("turn") == turn and rec.get("phase") == phase:
                    fn(rec)
                    return out
            raise AssertionError(f"missing frame ({turn}, {phase})")

        return apply

    def reorder_turn_2(records: list[dict]) -> list[dict]:
        out = copy.deepcopy(records)
        indices = [
            i for i, rec in enumerate(out)
            if rec.get("turn") == 2 and rec.get("phase") in ("orders", "end")
        ]
        assert len(indices) == 2
        out[indices[0]], out[indices[1]] = out[indices[1]], out[indices[0]]
        return out

    def drop_last_frame(records: list[dict]) -> list[dict]:
        return copy.deepcopy(records[:-1])

    probes = [
        (
            "yields_science",
            mutate_frame(1, "setup", lambda r: r["state"]["cities"][0]["yields"].__setitem__("science", 99)),
            "state",
            1,
            "setup",
            "/cities/0/yields/science",
        ),
        (
            "city_growth_pop",
            mutate_frame(2, "setup", lambda r: r["state"]["cities"][0].__setitem__("pop", 7)),
            "state",
            2,
            "setup",
            "/cities/0/pop",
        ),
        (
            "combat_hp",
            mutate_frame(3, "setup", lambda r: r["state"]["units"][0].__setitem__("hp", 50)),
            "state",
            3,
            "setup",
            "/units/0/hp",
        ),
        (
            "orders_target",
            mutate_frame(3, "orders", lambda r: r["orders"][0].__setitem__("target", 999)),
            "state",
            3,
            "orders",
            "/orders/0/target",
        ),
        (
            "religion_majority",
            mutate_frame(4, "setup", lambda r: r["state"]["cities"][0].__setitem__("religion", "rel_b")),
            "state",
            4,
            "setup",
            "/cities/0/religion",
        ),
        (
            "diplomacy_envoys",
            mutate_frame(4, "setup", lambda r: r["state"]["diplomacy"]["envoys"].__setitem__("cs_1", 9)),
            "state",
            4,
            "setup",
            "/diplomacy/envoys/cs_1",
        ),
        (
            "modifier_embarked_sight",
            mutate_frame(4, "setup", lambda r: r["state"]["units"][1].__setitem__("sight", 2)),
            "state",
            4,
            "setup",
            "/units/1/sight",
        ),
        (
            "turn_summary_score",
            mutate_frame(5, "end", lambda r: r.__setitem__("score", 999)),
            "state",
            5,
            "end",
            "/score",
        ),
        (
            "phase_reorder",
            reorder_turn_2,
            "frame",
            2,
            "orders",
            "/frame",
        ),
        (
            "missing_tail_frame",
            drop_last_frame,
            "frame_count",
            5,
            "end",
            "/frame",
        ),
    ]

    return _run_probes(oracle_path, candidate_path, probes)


def _check_live_mirror_midgame_fault_injections(
    oracle_path: Path, candidate_path: Path
) -> str | None:
    """Exercise combat HP/XP, envoy, and religion fault probes on the mid-game bridge corpus."""

    def mutate_frame(turn: int, phase: str, fn):
        def apply(records: list[dict]) -> list[dict]:
            out = copy.deepcopy(records)
            for rec in out:
                if rec.get("turn") == turn and rec.get("phase") == phase:
                    fn(rec)
                    return out
            raise AssertionError(f"missing frame ({turn}, {phase})")

        return apply

    probes = [
        (
            "midgame_turn95_combat_hp",
            mutate_frame(95, "setup", lambda r: r["state"]["units"][0].__setitem__("hp", 17)),
            "state",
            95,
            "setup",
            "/units/0/hp",
        ),
        (
            "midgame_turn96_combat_xp",
            mutate_frame(96, "setup", lambda r: r["state"]["units"][0].__setitem__("xp", 99)),
            "state",
            96,
            "setup",
            "/units/0/xp",
        ),
        (
            "midgame_turn96_religion_followers",
            mutate_frame(
                96,
                "setup",
                lambda r: r["state"]["cities"][0]["religion_followers"].__setitem__("Buddhism", 13),
            ),
            "state",
            96,
            "setup",
            "/cities/0/religion_followers/Buddhism",
        ),
        (
            "midgame_turn97_diplomacy_envoys",
            mutate_frame(
                97,
                "setup",
                lambda r: r["state"]["diplomacy"]["envoys"].__setitem__("Cardiff", 10),
            ),
            "state",
            97,
            "setup",
            "/diplomacy/envoys/Cardiff",
        ),
    ]
    return _run_probes(oracle_path, candidate_path, probes)


def main() -> int:
    corpora = discover_corpora()
    if not corpora:
        return _fail(f"no *manifest.json corpora discovered under {FIXTURE_DIR}")

    cli = str(TOOLS / "civ6_differential.py")
    total_frames = 0
    fault_probes_checked = 0

    for label, oracle_path, candidate_path, manifest_path in corpora:
        try:
            oracle = differential.load_trace(oracle_path, require_contiguous=True)
            candidate = differential.load_trace(candidate_path, require_contiguous=True)
        except differential.TraceError as exc:
            return _fail(f"{label}: {exc}")

        expected = json.loads(manifest_path.read_text(encoding="utf-8"))
        actual = {
            "records": len(oracle.frames),
            "turns": list(oracle.turns),
            "frames": _canonical_hashes(oracle),
        }
        if actual != expected:
            return _fail(
                f"{label}: oracle fixture or canonicalisation changed; update the "
                "manifest only with a reviewed fidelity change\n"
                f"expected={json.dumps(expected, sort_keys=True)}\n"
                f"actual={json.dumps(actual, sort_keys=True)}"
            )

        equal = differential.compare_traces(oracle, candidate)
        if not equal["equal"]:
            return _fail(f"{label}: candidate fixture drifted: {equal['first_divergence']}")

        # Verify the CLI entrypoint directly so CLI parsing, defaults, and exit
        # status stay locked to the library comparison.
        proc = subprocess.run(
            [
                sys.executable,
                cli,
                "--oracle",
                str(oracle_path),
                "--candidate",
                str(candidate_path),
                "--require-contiguous",
                "--json",
            ],
            check=False,
            capture_output=True,
            text=True,
        )
        if proc.returncode != 0 or not json.loads(proc.stdout).get("equal"):
            return _fail(
                f"{label}: CLI comparison failed (rc={proc.returncode}): {proc.stderr}"
            )

        # In-process negative mutation check on every corpus.
        mutated = copy.deepcopy(candidate.frames[0].payload)
        mutated["score"] = 999_999
        if differential.state_hash(mutated) == differential.state_hash(oracle.frames[0].payload):
            return _fail(f"{label}: mutation did not change the state hash")
        path, _, _ = differential.first_difference(
            differential.canonical_payload(oracle.frames[0].payload),
            differential.canonical_payload(mutated),
        )
        if path != "/score":
            return _fail(f"{label}: mutation was not localized to /score: {path}")

        if label == "multi_turn":
            problem = _check_cli_fault_injections(oracle_path, candidate_path)
            if problem is not None:
                return _fail(problem)
            fault_probes_checked += 10
        elif label == "live_mirror":
            problem = _check_live_mirror_fault_injections(oracle_path, candidate_path)
            if problem is not None:
                return _fail(problem)
            fault_probes_checked += 4
        elif label == "live_mirror_midgame":
            problem = _check_live_mirror_midgame_fault_injections(oracle_path, candidate_path)
            if problem is not None:
                return _fail(problem)
            fault_probes_checked += 4

        total_frames += actual["records"]

    if fault_probes_checked < 18:
        return _fail(
            "expected multi_turn, live_mirror, and live_mirror_midgame corpora for fault-injection probes"
        )

    print(
        "differential golden ratchet: PASS "
        f"({len(corpora)} corpora, {total_frames} frames, {fault_probes_checked} fault probes)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
