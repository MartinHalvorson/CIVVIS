#!/usr/bin/env python3
"""Compare the resolved rules for private stock and RHAI Premier controls.

Read only private DebugGameplay files from the same practice conditions.
Print counts and hashes, never the underlying data. See docs/CPL_RHAI.md.
"""

from __future__ import annotations

import argparse
from collections import Counter
from contextlib import closing
import hashlib
import json
from pathlib import Path
import sqlite3

import civ6_cpl_match as match
import rival_mod_audit
from civ6_control import cpl_rhai

# The rival's planning signals, diplomatic preferences and supporting rows
# remain visible in the residual report. Unclassified changes stop the check.
# Same paired Prince board. Regenerate independently before accepting a
# release change, including changes inside an existing planner table.
REFERENCE = "51cafff0db98f911355f83123f7d5a2a1ad928847d7d7a1632104466c14765b7"
REVIEWED = frozenset("""
    Adjacency_YieldChanges AgendaTraits AiBuildSpecializations AiFavoredItems AiListTypes AiLists
    AiOperationDefs AiOperationLists AiOperationTypes AiOperationTeams AiTeams
    AllowedMoves AllowedOperations BehaviorTreeNodes BehaviorTrees
    BeliefModifiers BuildingModifiers CivicModifiers CivilopediaPageExcludes CommemorationModifiers
    CongressAiChanges DiplomaticStateActions DiplomaticStateTransitions DiplomaticTriggeredTransitions
    DistrictModifiers District_Adjacencies DynamicModifiers GlobalParameters GovernmentModifiers
    GovernorPromotionModifiers GreatPersonIndividualActionModifiers ImprovementModifiers LeaderTraits
    Leaders ModifierArguments ModifierStrings Modifiers OpTeamRequirements PlotEvalConditions
    PolicyModifiers ProjectCompletionModifiers PseudoYields RequirementArguments RequirementSetRequirements
    RequirementSets Requirements ResolutionEffects Resolutions Strategies StrategyConditions Strategy_Priorities
    Tags TechnologyModifiers TraitModifiers Traits TreeData TypeTags Types UnitAbilities UnitAbilityModifiers
    UnitAiInfos UnitAiTypes UnitPromotionModifiers UnitUpgrades Units Units_XP2 Victories Yields
""".split())


def tables(db):
    return {name for name, in db.execute("SELECT name FROM sqlite_master WHERE type='table'")
            if not name.startswith("sqlite_")}


def rows(db, table):
    quoted = table.replace('"', '""')
    return Counter(db.execute(f'SELECT * FROM "{quoted}"'))


def differences(before, after):
    common = tables(before)
    if missing := common - tables(after):
        raise ValueError("missing gameplay tables " + ", ".join(sorted(missing)))
    report = {}
    for table in sorted(common):
        old, new = rows(before, table), rows(after, table)
        if old == new:
            continue
        if table not in REVIEWED:
            raise ValueError(f"unreviewed rule difference in {table}")
        # Preserve duplicates, ignore physical row order and do not reveal any rows.
        removed = sorted(map(repr, (old - new).elements()))
        added = sorted(map(repr, (new - old).elements()))
        payload = json.dumps([removed, added], separators=(",", ":")).encode()
        report[table] = dict(removed=len(removed), added=len(added), sha256=hashlib.sha256(payload).hexdigest())
    additional = {}
    for name in sorted(tables(after) - common):
        payload = json.dumps(sorted(map(repr, rows(after, name).elements()))).encode()
        additional[name] = hashlib.sha256(payload).hexdigest()
    return dict(compared=len(common), identical=len(common) - len(report), residual=report,
                additional_tables=len(additional), additional=additional)


def fingerprint(changes: dict) -> str:
    return hashlib.sha256(json.dumps(changes, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def check_reference(changes: dict) -> str:
    actual = fingerprint(changes)
    if actual != REFERENCE:
        raise ValueError(f"Premier gameplay differences require review ({actual})")
    return actual


def compare(stock: Path, rival: Path, immediate: bool, domestic: bool):
    flags = dict(immediate_gold=immediate, domestic_amani=domestic)
    first = match.database(stock, stock=True, **flags)
    second = match.database(rival, require_balance=True, **flags)
    for key in ("base_ai", "rhai_absent", "rhai_disabled"):
        first.pop(key)
        second.pop(key)

    def read(path):
        return closing(sqlite3.connect(path.resolve(strict=True).as_uri() + "?mode=ro&immutable=1", uri=True))

    with read(stock) as before, read(rival) as after:
        first["rhai_balance"] = cpl_rhai.check(before, stock=True)
        if first != second:
            raise ValueError("controls use different league or practice settings")
        if rival_mod_audit.starting_units(before) != rival_mod_audit.starting_units(after):
            raise ValueError("different AI-only starting units")
        extra = rival_mod_audit.bonuses(rival_mod_audit.Rules(before), rival_mod_audit.Rules(after))
        if any(item["attached"] for item in extra.values()):
            raise ValueError("additional attached AI-only effect")
        changes = differences(before, after)
        return dict(profile=second["rhai_balance"], changed_ai_starting_units=0,
                    unattached_ai_rows=len(extra), differences_sha256=check_reference(changes), **changes)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stock", type=Path, required=True)
    parser.add_argument("--rhai", type=Path, required=True)
    parser.add_argument("--immediate-gold", action="store_true")
    parser.add_argument("--domestic-amani", action="store_true")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.stock, args.rhai, args.immediate_gold, args.domestic_amani), sort_keys=True))
    except (ValueError, KeyError, OSError, sqlite3.Error) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
