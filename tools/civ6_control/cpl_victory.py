"""Read back the effective victory rules of an uncast Premier practice game.

BBG 7.5.1's preset 5 loads three actions from sql/victories. Check the
resolved database because seeing the value in game configuration alone
does not establish that those actions took effect.
"""

from __future__ import annotations

import argparse
import json
import sqlite3
from contextlib import closing
from pathlib import Path

GLOBALS = {
    "TOURISM_BASE_FROM_WONDER": 5,
    "TOURISM_TOURISM_TO_MOVE_CITIZEN": 150,
    "GREATWORK_ART_LOCK_TIME": 2,
    "DIPLOMATIC_VICTORY_POINTS_REQUIRED": 20,
    "RELIGION_SPREAD_ADJACENT_CITY_DISTANCE": 10,
    "SCIENCE_VICTORY_POINTS_REQUIRED": 50,
}
BONUSES = {
    ("PROJECT_COMPLETION_GRANT_CULTURE_BASED_ON_SCIENCE_RATE", "Multiplier"): 5,
    ("COMPUTERS_BOOST_ALL_TOURISM", "Amount"): 50,
    ("CULTURAL_HEGEMONY_BOOST_ALL_TOURISM", "Amount"): 25,
    ("ENVIRONMENTALISM_BOOST_ALL_TOURISM", "Amount"): 25,
    ("PRINTING_BOOST_WRITING_TOURISM", "ScalingFactor"): 200,
    ("OPERA_BALLET_BOOST_WRITING_TOURISM", "ScalingFactor"): 200,
    **{("STEAMPOWER_BOOST_ART_TOURISM_GREATWORKOBJECT_" + kind, "ScalingFactor"): 150
       for kind in ("PORTRAIT", "LANDSCAPE", "RELIGIOUS", "SCULPTURE")},
}
# Test each unlock too. An unattached modifier has no effect.
UNLOCKS = {
    "PROJECT_COMPLETION_GRANT_CULTURE_BASED_ON_SCIENCE_RATE": "PROJECT_LAUNCH_MOON_LANDING",
    "COMPUTERS_BOOST_ALL_TOURISM": "TECH_COMPUTERS",
    "CULTURAL_HEGEMONY_BOOST_ALL_TOURISM": "CIVIC_CULTURAL_HEGEMONY",
    "ENVIRONMENTALISM_BOOST_ALL_TOURISM": "CIVIC_ENVIRONMENTALISM",
    "PRINTING_BOOST_WRITING_TOURISM": "TECH_PRINTING",
    "OPERA_BALLET_BOOST_WRITING_TOURISM": "CIVIC_OPERA_BALLET",
    **{key: "TECH_STEAM_POWER" for key, _ in BONUSES if key.startswith("STEAMPOWER_")},
}
LINKS = {
    "TECH": ("TechnologyModifiers", "TechnologyType"),
    "CIVIC": ("CivicModifiers", "CivicType"),
    "PROJECT": ("ProjectCompletionModifiers", "ProjectType"),
}
# Tourism, primary yield, amount.
WORKS = {
    "ARTIFACT": (8, "CULTURE", 6),
    "WRITING": (2, "CULTURE", 3),
    "RELIC": (4, "FAITH", 4),
    "MUSIC": (8, "CULTURE", 12),
    **{kind: (4, "CULTURE", 4) for kind in ("LANDSCAPE", "PORTRAIT", "RELIGIOUS", "SCULPTURE")},
}
SLOTS = {"ART": (4, 4), "ARTIFACT": (6, 6), "PALACE": (4, 4)}


def check(db):
    """Require both specific BBG actions and the untouched victory targets."""
    def expect(label, rows, expected):
        if list(rows) != [expected]:
            raise ValueError(f"BBG Default victory setting differs for {label}")

    for key, value in GLOBALS.items():
        expect(key, db.execute("SELECT CAST(Value AS TEXT) FROM GlobalParameters WHERE Name=?", (key,)),
               (str(value),))
    for (key, argument), value in BONUSES.items():
        expect(key, db.execute("SELECT CAST(Value AS TEXT) FROM ModifierArguments WHERE ModifierId=? AND Name=?",
                               (key, argument)), (str(value),))
        unlock = UNLOCKS[key]
        table, source = LINKS[unlock.split("_", 1)[0]]
        expect(key, db.execute(f"SELECT {source} FROM {table} WHERE ModifierId=?", (key,)), (unlock,))
        if argument == "ScalingFactor":
            target = "GREATWORKOBJECT_" + (key.rsplit("_", 1)[-1] if key.startswith("STEAMPOWER_") else "WRITING")
            expect(key, db.execute("SELECT Value FROM ModifierArguments WHERE ModifierId=? AND Name='GreatWorkObjectType'",
                                   (key,)), (target,))
    expect("World Leader", db.execute("SELECT EarliestEra FROM Resolutions WHERE ResolutionType='WC_RES_DIPLOVICTORY'"),
           ("ERA_MEDIEVAL",))
    expect("Future Civic", db.execute("SELECT Cost FROM Civics WHERE CivicType='CIVIC_FUTURE_CIVIC'"), (5250,))
    totals = {}
    for name, (tourism, primary, amount) in WORKS.items():
        rows = list(db.execute("""
            SELECT g.Tourism, y.YieldChange FROM GreatWorks g
            LEFT JOIN GreatWork_YieldChanges y ON y.GreatWorkType=g.GreatWorkType AND y.YieldType=?
            WHERE g.GreatWorkObjectType=?
        """, ("YIELD_" + primary, "GREATWORKOBJECT_" + name)))
        if not rows or any(row != (tourism, amount) for row in rows):
            raise ValueError(f"BBG Default Great Works differ for {name}")
        totals[name] = len(rows)
    for name, expected in SLOTS.items():
        rows = list(db.execute("""
            SELECT NonUniquePersonYield, NonUniquePersonTourism FROM Building_GreatWorks WHERE GreatWorkSlotType=?
        """, ("GREATWORKSLOT_" + name,)))
        if not rows or any(row != expected for row in rows):
            raise ValueError(f"BBG Default slot rules differ for {name}")
    return dict(profile="bbg_default", requirements=GLOBALS, world_leader="ERA_MEDIEVAL",
                future_civic=5250, bonuses={k: amount for (k, _), amount in BONUSES.items()}, works=totals)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("database", type=Path)
    args = ap.parse_args()
    try:
        with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            print(json.dumps(check(db), indent=2, sort_keys=True))
    except (ValueError, sqlite3.Error) as error:
        ap.error(str(error))


if __name__ == "__main__":
    main()
