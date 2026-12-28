#!/usr/bin/env python3
"""The engine functions CIVVIS AI fix calls, and which part of Civ VI has them.

The mod runs as two scripts: `CivvisRivals.lua` in the gameplay engine, where the
opponents decide, and `CivvisReport.lua` in the interface. They do not get the same
functions. `GameConfiguration.IsHotseat` exists in the interface only; the gameplay script
called it, stopped there, and no Hot Seat game ever had a CIVVIS opponent. Our simulated
game (`civ6_control/rivals/play.lua`) supplied the function, so every test passed.

`civ6_ai_fix_names.json` records where each function name occurs in Civ VI:

    b  the engine of the standard rules        g  the engine of Gathering Storm
    r  the engine of Rise and Fall             a  the app itself, for the interface only

    python3 tools/civ6_ai_fix_names.py            # check the scripts against the record
    python3 tools/civ6_ai_fix_names.py --record   # on a Mac with Civ VI: write the record anew

That record does not say which of the two scripts can call a function of the engine. The
engine gives a city, a unit or a player other functions in the game script than in the
interface. SiegeTheDay was to open a war against an exposed capital (#10331), but its rule
asked `read(city, "IsOriginalCapital", false)` in the game script, whose cities cannot say:
the answer was always no, every test passed, and no such war was ever declared.
`civ6_ai_fix_interface_only.json` lists all 511 functions the game script lacks everywhere.
It must ask the interface for them, as it does for `ExposedMembers.CivvisRivalsOriginal`.

A script may call a function some ruleset lacks only if it looks for it first: through
`read(object, "Name", ...)`, or with a test such as `if object.Name then`. And `WITHOUT`
below must say what a rival does then: a test that ends the script is worse than none,
since nothing shows. A name in the record says that this part of the game knows the word,
not that every object has it, so a new call still has to be seen working in Civ VI once.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import textwrap
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_env as env  # noqa: E402
from civ6_control import rivals  # noqa: E402

RECORD = Path(__file__).with_name("civ6_ai_fix_names.json")
INTERFACE_ONLY = Path(__file__).with_name("civ6_ai_fix_interface_only.json")
#: The game ships the symbols of its engine, the functions of each script object among them.
SYMBOLS = "DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.map"
#: The game script has these under another symbol. We saw them there in the running game.
ELSEWHERE = {"GetMoveToPath", "GetNumPolicySlots"}
PARTS = {"b": "GameCore_Base.dll", "r": "GameCore_XP1.dll", "g": "GameCore_XP2.dll", "a": "Civ6_Exe_Child"}
RULESETS = {"b": "the standard rules", "r": "Rise and Fall", "g": "Gathering Storm"}
GAMEPLAY, INTERFACE = "CivvisRivals.lua", "CivvisReport.lua"
#: The functions some ruleset lacks, and what the scripts do there. `if not culture.CanPolicyBeSlotted then return end`
#: passed every check, and until version 8 no rival chose a policy card outside Gathering Storm.
WITHOUT = {
    "CanPolicyBeSlotted": "a card that is unlocked and not obsolete can be chosen",
    "IsPolicyBanned": "no card is banned: there is no World Congress",
    "GetCoastalLowlandType": "no tile floods, so no city needs a Flood Barrier",
    "IsProtected": "no tile floods, so no city needs a Flood Barrier",
    "GetDiplomaticVictoryPoints": "nobody has points: there is no Diplomatic Victory",
    "GetEmergencyManager": "no competition deadline is inferred from a missing tracker",
    "GetEmergencyInfoTable": "without the tracker the rival keeps its existing project choices",
    "GetFavor": "nobody has Diplomatic Favor",
    "GetScienceVictoryPoints": "no expedition is under way: Mars ends the Science Victory",
    "GetScienceVictoryPointsPerTurn": "no expedition is under way: Mars ends the Science Victory",
    "GetScienceVictoryPointsTotalNeeded": "no expedition is under way: Mars ends the Science Victory",
    "GetPower": "there are no laser stations to power",
    "GetRequiredPower": "no station is inferred from city demand",
    "GetFreePower": "no shortage is inferred from city supply",
    "GetTemporaryPower": "no shortage is inferred from city supply",
    "IsFullyPowered": "no power project is ordered",
    "IsFullyPoweredByActiveProject": "no power project is renewed",
    "IsHotseat": "the gameplay script reads the setting GAME_MODE instead",
    "GetGovernors": "there are no Governors in the standard rules, so Governor steering is a no-op",
    "GetGovernorPoints": "there are no Governors in the standard rules",
    "GetGovernorPointsSpent": "there are no Governors in the standard rules",
    "CanAppoint": "there are no Governors in the standard rules",
    "CanAppointGovernor": "checked optionally when present; CanEverAppointGovernor and CanAppoint guard appointment",
    "CanEverAppointGovernor": "there are no Governors in the standard rules",
    "HasGovernor": "there are no Governors in the standard rules",
    "GetGovernor": "there are no Governors in the standard rules",
    "CanEarnPromotion": "there are no Governors in the standard rules",
    "CanAssignGovernor": "there are no Governors in the standard rules",
    "GetAssignedCity": "there are no Governors in the standard rules",
    "GetAssignedGovernor": "there are no Governors in the standard rules",
    "GetNeutralizedTurns": "there are no Governors in the standard rules",
    "GetCurrentEra": "a trade is priced by the rival's own era: there is no world era in the standard rules",
    "GetCulturalIdentity": "no city loses Loyalty, so a luxury is not needed against it",
    "GetResourceStockpileCap": "a strategic resource is counted in copies, and a trade never overfills",
    "GetResourceAccumulationPerTurn": "a strategic resource is counted in copies: none comes in by the turn",
    "GetResourceImportPerTurn": "a strategic resource is counted in copies: none comes in by the turn",
    "GetBonusResourcePerTurn": "a strategic resource is counted in copies: none comes in by the turn",
    "GetUnitResourceDemandPerTurn": "no unit burns a resource by the turn, so none is kept for it",
    "GetPowerResourceDemandPerTurn": "no plant burns a resource, so none is kept for it",
}
#: Came to Civ VI together: a script that has looked for the second may call the first.
TOGETHER = {"GetCoastalLowlandType": "IsProtected"}


def code(script: str) -> str:
    """The script without comments, and without what is not the engine's: tables, events, our own functions."""
    script = re.sub(r"--\[\[.*?\]\]", "", script, flags=re.S)
    script = re.sub(r"--[^\n]*", "", script)
    script = re.sub(r"\bGameInfo\.\w+\s*\(", "(", script)
    script = re.sub(r"\bpcall\(ExposedMembers\.\w+", "pcall(", script)
    return re.sub(r"\b(?:Game|Lua)?Events\.\w+(?:\.\w+)?\s*\(", "(", script)


def calls(script: str) -> dict[str, bool]:
    """Each engine function a script calls, and whether it always looks for it first."""
    script = code(script)
    own = set(re.findall(r"function\s+(?:\w+[.:])*(\w+)\s*\(", script))
    own |= set(re.findall(r"\blocal\s+(\w+)\s*=", script))
    safe = set(re.findall(r'\bread\([^"\n]*?,\s*"([A-Z]\w+)"', script))
    plain = set(re.findall(r"[.:]([A-Z]\w+)\s*\(", script)) | set(re.findall(r"\bpcall\([\w.]+\.([A-Z]\w+)\s*,", script))
    # A mention that is not a call: `if TerrainManager.IsProtected then`.
    asked = set(re.findall(r"\w\.([A-Z]\w+)\b(?!\s*(?:[(,.:]|=[^=]))", script))
    return {name: name not in plain or name in asked or TOGETHER.get(name) in asked
            for name in sorted((safe | plain) - own)}


def faults(files: dict[str, str], record: dict[str, str]) -> list[str]:
    found = []
    for script in (GAMEPLAY, INTERFACE):
        for name, looks in calls(files[script]).items():
            where = record.get(name)
            if where is None:
                found.append(f"{script} calls {name}, which is not in {RECORD.name}: check that Civ VI has it "
                             "there, then run civ6_ai_fix_names.py --record on a Mac with the game")
            elif script == INTERFACE and "a" in where or looks and name in WITHOUT:
                continue
            elif lacks := [RULESETS[part] for part in RULESETS if part not in where]:
                only = " (only the interface has it)" if where == "a" else ""
                found.append(f"{script} calls {name} without looking for it first, and the engine of "
                             f"{', '.join(lacks)} does not have it{only}" if not looks else
                             f"{script} looks for {name} first, but WITHOUT does not say what a rival does under "
                             f"{', '.join(lacks)}, which does not have it{only}")
    # Observe.lua is part of both scripts, and the game script has the interface's copy look.
    observe = Path(rivals.__file__).with_name("Observe.lua").read_text().strip()
    absent = set(json.loads(INTERFACE_ONLY.read_text()))
    found += [f"{GAMEPLAY} calls {name}, which only the interface has: no object of the game script knows it, and "
              "read() then gives its fallback every time. Ask through ExposedMembers"
              for name in calls(files[GAMEPLAY].replace(observe, "")) if name in absent]
    return found


def interface_only() -> list[str]:
    """What the engine offers only to interface scripts: `?lIsOriginalCapital@ICity@Lua@Cache@GameCore@@…` is the
    interface's, `?lGetOwner@ICity@Lua@GameCore@@…` the game script's."""
    sides: dict[bool, set[str]] = {True: set(), False: set()}
    text = (env.assets_dir() / SYMBOLS).read_text(errors="replace")
    for name, cached in re.findall(r"\?l([A-Z]\w*)@I\w+@(?:XP[12]@)?Lua@(Cache@)?GameCore@@", text):
        sides[bool(cached)].add(name)
    return sorted(sides[True] - sides[False] - ELSEWHERE)


def words(path: Path) -> set[str]:
    return {word.decode() for word in re.findall(rb"(?<![ -~])[A-Z]\w{2,}(?![ -~])", path.read_bytes())}


def recorded(files: dict[str, str]) -> dict[str, str]:
    """Where the installed game has each name the scripts call. Reads its files, changes none."""
    folder = env.assets_dir().parent / "MacOS"
    known = {part: words(folder / file) for part, file in PARTS.items()}
    names = sorted(set(calls(files[GAMEPLAY])) | set(calls(files[INTERFACE])))
    return {name: "".join(part for part in PARTS if name in known[part]) for name in names}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--record", action="store_true", help="write the record from the installed game")
    options = parser.parse_args()
    files = rivals.files()
    if options.record:
        RECORD.write_text(json.dumps(recorded(files), indent=0, sort_keys=True) + "\n")
        lines = textwrap.wrap(", ".join(f'"{name}"' for name in interface_only()), 150)
        INTERFACE_ONLY.write_text("[\n" + "\n".join(lines) + "\n]\n")
    found = faults(files, json.loads(RECORD.read_text()))
    print("\n".join(found) or f"CIVVIS AI fix: Civ VI has all {len(json.loads(RECORD.read_text()))} functions the scripts call.")
    return 1 if found else 0


if __name__ == "__main__":
    raise SystemExit(main())
