"""Gameplay differences measured against the same Premier lobby without RHAI.

These constants are from the private stock-AI control. They apply after
the regular fair overlay in this practice room only. See docs/CPL_RHAI.md.
"""

from __future__ import annotations

import hashlib
import json
import sqlite3

PROFILE = "pl6-shared-1"
MARK = "CIVVIS_CPL_SHARED_RULES"

# Deliberately leave AI_* timing, AI evaluation and strategy rows alone.
PARAMETERS = {
    "COMBAT_STRENGTH_REDUCTION_INSUFFICIENT_FUEL": "20",
    "DIPLOMACY_WAR_MIN_TURNS": "10",
    "WAR_WEARINESS_DECAY_PEACE_DECLARED": "2000",
    "WAR_WEARINESS_DECAY_TURN_AT_PEACE": "200",
    "WARMONGER_LIBERATE_POINTS": "32",
    "WARMONGER_FINAL_MAJOR_CITY_MULTIPLIER": "200",
    "WARMONGER_FINAL_MINOR_CITY_MULTIPLIER": "100",
    "WARMONGER_RAZE_PENALTY_PERCENT": "200",
    "MAYHEM_DENOUNCEMENT": "1",
    "MAYHEM_PEACE": "-1",
    "MAYHEM_DECLARATION_OF_WAR": "2",
    "MAYHEM_PLAYER_DESTROYED": "3.0",
    "MAYHEM_BUILDING_PILLAGED": "2.0",
    "MAYHEM_DISTRICT_PILLAGED": "1.5",
    "MAYHEM_IMPROVEMENT_PILLAGED": "1.0",
    "MAYHEM_NUCLEAR_LAUNCH": "5.0",
}
PRODUCTION = {"MINOR_CIV_PRODUCTION_MILITARY": "200", "MINOR_CIV_PRODUCTION_WALLS": "200"}
YIELDS = dict(ALLIED=50, DECLARED_FRIEND=25, FRIENDLY=25, NEUTRAL=0, UNFRIENDLY=-25, DENOUNCED=-75)
WARS = dict(IDEOLOGICAL_WAR=(0, 50, 50, 150), WAR_MINOR_CIV=(0, 0, 0, 0))

# Restore the regular legal terrain, including the existing civic gate.
FLAT = ("GRASS", "PLAINS")
HILLS = ("GRASS_HILLS", "PLAINS_HILLS")
TERRAIN = dict(BATEY=("PLAINS",), COLOSSAL_HEAD=FLAT + HILLS, FARM=HILLS,
               MOAI=("GRASS", "GRASS_HILLS"), MONASTERY=FLAT + HILLS,
               SOLAR_FARM=FLAT, TRADING_DOME=("PLAINS",) + HILLS, WIND_FARM=HILLS)
PLOTS = {("IMPROVEMENT_" + kind, "TERRAIN_" + land):
         ("CIVIC_CIVIL_ENGINEERING" if kind == "FARM" else None)
         for kind, lands in TERRAIN.items() for land in lands}
# Preserve the blocks on the rival's own extra nuclear units. The seven
# below close ordinary unit choices to computer players only.
BLOCKS = ("AI_NO_UNIT_BIPLANE", "AI_NO_UNIT_SUPPLY_CONVOY", "AI_NO_UNIT_MEDIC",
          "AI_NO_UNIT_OBSERVATION_BALLOON", "AI_NO_UNIT_DRONE", "RH_DIS_MILITARY_ENGINEER",
          "RH_NO_SUBS_LATE")
DETACH = (*BLOCKS, "RH_CLASSICAL_STOCKPILE", "RH_MINOR_CIV_FREE_ANCIENT_WALLS",
          *(("" if kind in ("IMPROVEMENT_FARM", "IMPROVEMENT_SOLAR_FARM", "IMPROVEMENT_WIND_FARM")
             else "RH_") + land + "_" + kind for kind, land in PLOTS))
ALPINE = ("ABILITY_ALPINE_TRAINING", "CLASS_HEAVY_CHARIOT")


def sql() -> str:
    """Only fixed identifiers and constants from this module enter the host script."""
    lines = [f"UPDATE GlobalParameters SET Value='{v}' WHERE Name='{k}';" for k, v in PARAMETERS.items()]
    lines += [f"UPDATE ModifierArguments SET Value='{v}' WHERE ModifierId='{k}' AND Name='Amount';"
              for k, v in PRODUCTION.items()]
    lines += [f"UPDATE DiplomaticStates SET DiplomaticYieldBonus={v} WHERE StateType='DIPLO_STATE_{k}';"
              for k, v in YIELDS.items()]
    for war, (cost, base, capture, raze) in WARS.items():
        lines.append(f"UPDATE DiplomaticActions SET Cost={cost}, WarmongerPercent={base}, "
                     f"CaptureWarmongerPercent={capture}, RazeWarmongerPercent={raze} "
                     f"WHERE DiplomaticActionType='DIPLOACTION_DECLARE_{war}';")
    for (kind, land), civic in PLOTS.items():
        requirement = repr(civic) if civic else "NULL"
        lines.append("INSERT OR IGNORE INTO Improvement_ValidTerrains "
                     "(ImprovementType, TerrainType, PrereqCivic) "
                     f"VALUES ('{kind}', '{land}', {requirement});")
    lines += [f"DELETE FROM TraitModifiers WHERE ModifierId='{name}';" for name in DETACH]
    lines.append(f"DELETE FROM TypeTags WHERE Type='{ALPINE[0]}' AND Tag='{ALPINE[1]}';")
    lines.append(f"INSERT INTO GlobalParameters(Name,Value) VALUES ('{MARK}','{PROFILE}');")
    return "\n" + "\n".join(lines) + "\n"


def check(db: sqlite3.Connection, *, stock: bool = False) -> dict:
    """Check every restored row. A marker alone is insufficient evidence."""
    def expect(table, columns, values, size=1, where=""):
        keys = set(x[:size] for x in values)
        got = [tuple(row) for row in db.execute(f"SELECT {columns} FROM {table} {where}") if tuple(row[:size]) in keys]
        if sorted(got) != sorted(values):
            raise ValueError(f"Premier values differ in {table}")

    expect("GlobalParameters", "Name,Value", list(PARAMETERS.items()))
    expect("ModifierArguments", "ModifierId,Value", list(PRODUCTION.items()), where="WHERE Name='Amount'")
    expect("DiplomaticStates", "StateType,DiplomaticYieldBonus", [("DIPLO_STATE_" + k, v) for k, v in YIELDS.items()])
    expect("DiplomaticActions", "DiplomaticActionType,Cost,WarmongerPercent,CaptureWarmongerPercent,"
           "RazeWarmongerPercent", [("DIPLOACTION_DECLARE_" + k, *v) for k, v in WARS.items()])
    expect("Improvement_ValidTerrains", "ImprovementType,TerrainType,PrereqTech,PrereqCivic",
           [(*key, None, req) for key, req in PLOTS.items()], size=2)
    if set(DETACH).intersection(row[0] for row in db.execute("SELECT ModifierId FROM TraitModifiers")):
        raise ValueError("Premier contains an additional build restriction, terrain rule or grant")
    if db.execute("SELECT 1 FROM TypeTags WHERE Type=? AND Tag=?", ALPINE).fetchone():
        raise ValueError("unexpected Alpine Training eligibility")
    flag = db.execute("SELECT Value FROM GlobalParameters WHERE Name=?", (MARK,)).fetchall()
    if [row[0] for row in flag] != ([] if stock else [PROFILE]):
        raise ValueError("wrong Premier RHAI balance profile")
    return receipt()


def receipt() -> dict:
    return dict(profile=PROFILE, parameters=len(PARAMETERS), minor_production=len(PRODUCTION),
                diplomatic_rules=len(YIELDS) + len(WARS), terrains=len(PLOTS), detached=len(DETACH),
                script=hashlib.sha256(sql().encode()).hexdigest())
