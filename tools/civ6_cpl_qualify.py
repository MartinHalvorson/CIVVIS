#!/usr/bin/env python3
"""Compare private Premier openings, installed mods, resolved rules and simulator starts.

Run against an offline RHAI practice database. No game launches, network
requests or writes to the evidence. A pass is about the tested settings and
opening boards, never a conduct verdict, match result or CPL certification.
"""

from __future__ import annotations

import argparse
import contextlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
import unittest

import civ6_cpl_balance as balance_audit
import civ6_cpl_match as match
import civ6_cpl_reference as rulebook
import civ6_cpl_series as series
from civ6_control import cpl, cpl_board, cpl_draft, cpl_endowment, cpl_provenance, cpl_records, cpl_rules, cpl_worked

ROOT = Path(__file__).resolve().parents[1]
TOOLS = ROOT / "tools"
TESTS = ("test_civ6_cpl*.py", "test_cpl*.py", "test_bbg_combat_classes.py")
REQUIRED = {"test_civ6_cpl_match", "test_civ6_cpl_victory", "test_cpl_replay", "test_cpl_transcripts",
            "test_bbg_combat_classes", "test_civ6_cpl_rules", "test_civ6_cpl_rhai", "test_civ6_cpl_endowment",
            "test_civ6_cpl_worked"}
LUA = {"cpl_board_test.lua", "cpl_conduct_test.lua", "cpl_remap_test.lua", "cpl_worked_test.lua"}


def rival() -> dict:
    mod = match.rival_mods.REGISTRY[match.RHAI]
    return dict(id=mod.mod_id, digest=mod.digest, release=mod.release)


def practices(plan: dict | None, gold: str | None, domestic: bool) -> tuple[bool, bool]:
    if plan is None:
        if gold not in (None, "immediate", "monitored"):
            raise ValueError("unknown gold policy")
        # The standalone checker originally accepted only immediate payments.
        return gold != "monitored", domestic
    if gold is not None or domestic:
        raise ValueError("the series determines gold and Amani policies")
    return plan["immediate_gold"], plan.get("domestic_amani", False)


def check_fixture(folder: Path, record: dict, plan: dict | None) -> None:
    source, observed = record["inputs"], record["observed"]
    if plan is None:
        # A standalone archive can establish agreement between installer and
        # first-turn observer. Only a predeclared plan pins them independently.
        lock = (dict(runner_profile=cpl_provenance.PROFILE, scripts=source["runner"])
                if "runner" in source else {})
    else:
        name = folder.parent.parent.name
        lock = plan["lock"]
        fixture = next((row for row in plan["fixtures"] if row["name"] == name), None)
        if (fixture is None or series.encoded(fixture["draft"]) != series.encoded(source["draft"])
                or series.fingerprint(record["requested"]) != fixture["request"]):
            raise ValueError("opening is not a declared fixture")
        if (any(source[k] != lock[k] for k in ("presets", "mods", "rhai"))
                or source["database"].get("rhai_balance") != lock.get("rhai_balance")):
            raise ValueError("fixture conditions differ from the series")
    cpl_provenance.check(source, observed, lock)
    if plan is not None:
        events = [json.loads(line) for line in (folder / "events.jsonl").read_text().splitlines()]
        if not all(isinstance(row, dict) for row in events):
            raise ValueError("invalid seat log")
        errors = match.check_seats(record["requested"], observed, events, record["side"] == "control", lock["build"])
        if errors:
            raise ValueError(", ".join(errors))


def check_opening(folder: Path, stack: dict, database: dict, plan: dict | None = None) -> dict:
    record = json.loads((folder / "match.json").read_text())
    inputs = record["inputs"]
    if any(inputs[key] != stack[key] for key in ("mods", "presets")):
        raise ValueError("recorded mods or MPH presets differ from the verified files")
    if inputs["database"] != database:
        raise ValueError("resolved gameplay checks differ from the recorded game")
    if record["errors"] != [] or record["technical_review"] != []:
        raise ValueError("game has setup, host or technical issues")
    if inputs.get("rhai") != rival():
        raise ValueError("opponent release differs from the pinned fair RHAI")
    if record["side"] not in ("civvis", "control") or record["side"] != folder.name:
        raise ValueError("unknown practice arm")
    draft = cpl_draft.validate(inputs["draft"])
    if folder.parent.name != draft["map"]:
        raise ValueError("map directory differs from the recorded draft")
    # The normal archive layout is <fixture>/<map>/<side>. Rederive both
    # seeds from the fixture name, and the lobby from the current rules.
    expected = match.setup(folder.parent.parent.name, draft["map"], stack["presets"]["premier"], draft)
    expected.update(CaptureGrid=True, ImmediateGold=database["gold_policy"] == "immediate")
    if database.get("amani_policy") == "domestic":
        expected["DomesticAmani"] = True
    if "rhai_balance" in database:
        expected["RhaiBalance"] = match.cpl_rhai.PROFILE
    if json.dumps(expected, sort_keys=True) != json.dumps(record["requested"], sort_keys=True):
        raise ValueError("recorded lobby or fixture seeds differ from the selected Premier policies")
    if series.encoded(series.read(folder / "inputs.json")) != series.encoded(inputs):
        raise ValueError("opening and installer receipts differ")
    check_fixture(folder, record, plan)
    actual = record["observed"]
    errors = (match.validate_settings(expected, actual, record["side"] == "control")
              + match.check_start(actual))
    if errors:
        raise ValueError(", ".join(errors))
    opening = cpl_board.archive(folder, record, verify=True)
    return dict(map=draft["map"], opening=opening["sha256"], tiles=opening["tiles"],
                settings=len(actual), host=inputs["host"], runner=inputs.get("runner"),
                format=opening["format"], income_sample=actual.get("income_sample"))


def inspect_start(cli: Path, folder: Path, rules_id: str) -> dict:
    grid = json.loads((folder / cpl_board.FILE).read_text())
    result = subprocess.run([cli, "scrimmage", "--side-a", "siege,jack,holy,moonshot",
                             "--side-b", "swing,foundry,tourist,forward", "--inspect-starts",
                             "--require-clear-start", "--opening", folder],
                            stdout=subprocess.PIPE, text=True, timeout=60, check=True)
    start = json.loads(result.stdout)
    cpl_rules.check_lobby(start, grid, rules_id)
    if (start["map"] != grid["map"] or start["teams"] != grid["teams"]
            or start["seed"] != grid["map_seed"] or start["draft"]["seats"] != grid["leaders"]
            or start["starts"]["city_states"] != len(grid["minors"])
            or start["starts"]["settlers"] != [[x - y // 2, y] for x, y in grid["starts"]]
            or start["opening"]["sha256"] != cpl_records.digest(folder / cpl_board.FILE)
            or start["opening"]["board"] != grid["board"]
            or "games" in start or "outcome" in start):
        raise ValueError("simulator and recorded opening differ")
    return start


def test_modules(folder: Path) -> list[str]:
    modules = sorted({p.stem for pattern in TESTS for p in folder.glob(pattern)})
    missing = REQUIRED.difference(modules)
    if missing:
        raise ValueError("missing Premier test modules " + ", ".join(sorted(missing)))
    return modules


def run_tests(modules: list[str]) -> int:
    suite = unittest.TestSuite()
    for name in modules:
        tests = unittest.defaultTestLoader.loadTestsFromName(name)
        if not tests.countTestCases():
            raise ValueError(f"empty test module {name}")
        suite.addTests(tests)
    with contextlib.redirect_stdout(sys.stderr):
        result = unittest.TextTestRunner(verbosity=1).run(suite)
    if not result.wasSuccessful() or not result.testsRun or result.skipped or result.expectedFailures:
        for case, reason in result.skipped:
            print(f"skipped {case} ({reason})", file=sys.stderr)
        raise ValueError("all Premier checks must run and pass")
    return result.testsRun


def run_lua(folder: Path) -> int:
    scripts = sorted(folder.glob("cpl_*.lua"))
    fixtures = [p for p in scripts if p.name.endswith("_test.lua")]
    if not LUA.issubset(p.name for p in fixtures):
        raise ValueError("missing Premier Lua fixtures")
    lua = shutil.which("lua5.1")
    luac = shutil.which("luac5.1")
    if not lua or not luac:
        raise ValueError("Premier qualification needs Lua 5.1 (lua5.1 and luac5.1 on PATH)")
    for script in scripts:
        subprocess.run([luac, "-p", script], check=True, timeout=30)
    for fixture in fixtures:
        subprocess.run([lua, fixture], check=True, stdout=sys.stderr, timeout=30)
    return len(fixtures)


def compare_controls(stock: Path, database: Path, *, immediate=True, domestic=False) -> dict:
    proof = balance_audit.compare(stock, database, immediate=immediate, domestic=domestic)
    return {key: proof[key] for key in ("differences_sha256", "compared", "identical", "additional_tables",
                                        "changed_ai_starting_units", "unattached_ai_rows")}


def qualify(database: Path, cli: Path, openings: list[Path], all_maps: bool,
            stock: Path | None = None, *, gold: str | None = None, domestic=False,
            plan: dict | None = None, worked_yields=False) -> dict:
    immediate, domestic = practices(plan, gold, domestic)
    if not openings:
        raise ValueError("at least one private opening is required")
    stack = cpl.checked(cpl.cache())
    if problem := match.rival_mods.problem(match.RHAI):
        raise ValueError(problem)
    files = dict(cli=cli, database=database, configuration=database.with_name("DebugConfiguration.sqlite"))
    if stock is not None:
        files.update(stock=stock, stock_configuration=stock.with_name("DebugConfiguration.sqlite"))
    hashes = {key: cpl_records.digest(p) for key, p in files.items()}
    rules = match.database(database, immediate_gold=immediate, domestic_amani=domestic,
                           require_balance=stock is not None)
    controls = (compare_controls(stock, database, immediate=immediate, domestic=domestic)
                if stock is not None else None)
    boards = [check_opening(p, stack, rules, plan) for p in openings]
    maps = sorted({entry["map"] for entry in boards})
    missing = sorted(set(cpl_draft.MAPS) - set(maps))
    if all_maps and missing:
        raise ValueError("missing Premier maps " + ", ".join(missing))
    rules_id = cpl_rules.fingerprint(ROOT)
    for folder, board in zip(openings, boards, strict=True):
        start = inspect_start(cli, folder, rules_id)
        grid = json.loads((folder / cpl_board.FILE).read_text())
        board["endowment"] = cpl_endowment.compare(folder, grid, start["opening_balances"])
        if board["income_sample"] not in (None, "v1"):
            raise ValueError("unsupported opening income sample")
        if worked_yields or board["income_sample"] == "v1":
            board["worked_yields"] = cpl_worked.compare(folder, grid, start["opening_city_yields"])
    balance = cpl_rules.check_balance(match.lab.assets(), cpl.cache() / "BetterBalancedGame")
    os.environ.update(CIVVIS_CPL_DATABASE=str(database), CIVVIS_CPL_VICTORY_DATABASE=str(database),
                      CIVVIS_CPL_CLI=str(cli), CIVVIS_CPL_OPENING=str(openings[0] / cpl_board.FILE))
    if stock is not None:
        os.environ["CIVVIS_CPL_STOCK_DATABASE"] = str(stock)
    lua = run_lua(TOOLS / "civ6_control")
    modules = test_modules(TOOLS)
    cases = run_tests(modules)
    if (any(cpl_records.digest(path) != hashes[key] for key, path in files.items())
            or cpl_rules.fingerprint(ROOT) != rules_id or cpl.checked(cpl.cache()) != stack):
        raise ValueError("evidence changed during the checks")
    return dict(scope="private Premier rules and starts", maps=maps, untested_maps=missing,
                series=series.fingerprint(plan) if plan is not None else None,
                gold_policy=rules["gold_policy"], amani_policy=rules.get("amani_policy", "standard"),
                rhai_balance=rules.get("rhai_balance", "legacy"), stock_comparison=controls,
                boards=boards, mods=stack["mods"], rhai=rival(), hashes=hashes, python=cases,
                rules_fingerprint=rules_id, balance=balance, python_modules=modules, lua=lua, skipped=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--database", required=True, type=Path, help="offline DebugGameplay.sqlite")
    parser.add_argument("--stock-database", type=Path,
                        help="also require the current profile and compare a paired private stock control")
    parser.add_argument("--cli", required=True, type=Path, help="locally built civvis executable")
    parser.add_argument("--opening", required=True, action="append", type=Path,
                        help="private <fixture>/<map>/<side> directory (repeatable)")
    parser.add_argument("--all-maps", action="store_true", help="require at least one accepted board for every map")
    parser.add_argument("--gold-policy", choices=("monitored", "immediate"),
                        help="standalone payment rules (default immediate)")
    parser.add_argument("--domestic-amani", action="store_true", help="standalone domestic Amani practice")
    parser.add_argument("--worked-yields", action="store_true",
                        help="require matching turn-two yields on the actual worker tiles")
    parser.add_argument("--series", type=Path, help="derive policies and check openings against this fixture plan")
    parser.add_argument("--expect", help="original series fingerprint, required with --series")
    parser.add_argument("--rulebook", help="Premier export file or 'current' to check the published rulebook")
    args = parser.parse_args()
    if (args.series is None) != (args.expect is None):
        parser.error("supply --series and --expect together")
    try:
        reference = rulebook.check(args.rulebook)
        db, cli = args.database.resolve(strict=True), args.cli.resolve(strict=True)
        openings = [path.resolve(strict=True) for path in args.opening]
        plan = series.load(args.series, args.expect) if args.series is not None else None
        stock = args.stock_database.resolve(strict=True) if args.stock_database else None
        previous = Path.cwd()
        try:
            os.chdir(ROOT)
            result = qualify(db, cli, openings, args.all_maps, stock, gold=args.gold_policy,
                             domestic=args.domestic_amani, plan=plan, worked_yields=args.worked_yields)
        finally:
            os.chdir(previous)
        return dict(result, rulebook=reference)
    except (ValueError, KeyError, IndexError, TypeError, AttributeError, OSError,
            sqlite3.Error, subprocess.SubprocessError) as exc:
        parser.error(str(exc))


def report(run):
    # This is the CLI boundary. Lupa's native print can flush to file
    # descriptor 1 at process exit, after Python's redirect_stdout ends.
    # Keep that descriptor on diagnostics until exit. Only the receipt
    # goes to the original pipe, even on a buffered, non-interactive run.
    with os.fdopen(os.dup(1), "w", encoding="utf-8") as receipt:
        os.dup2(2, 1)
        print(json.dumps(run(), sort_keys=True), file=receipt)


if __name__ == "__main__":
    report(main)
