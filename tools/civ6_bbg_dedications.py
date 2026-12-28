"""Resolve Better Balanced Game's dedication era windows and altered rules.

Reads ``CommemorationTypes``, ``Eras`` and ``CommemorationModifiers`` from the
modded Civ VI gameplay database and applies the exact era windows, normal-age
triggers and Golden Age notes that Better Balanced Game 7.5.1 changes
(``sql/XP1/Other_XP1_or_XP2.sql``).
"""

from contextlib import closing
from pathlib import Path
import sqlite3

COMMEMORATION_IDS = {
    "COMMEMORATION_INFRASTRUCTURE": "monumentality",
    "COMMEMORATION_CULTURAL": "pen_brush_and_voice",
    "COMMEMORATION_SCIENTIFIC": "free_inquiry",
    "COMMEMORATION_RELIGIOUS": "exodus_of_the_evangelists",
    "COMMEMORATION_EXPLORATION": "hic_sunt_dracones",
    "COMMEMORATION_ECONOMIC": "reform_the_coinage",
    "COMMEMORATION_MILITARY": "to_arms",
    "COMMEMORATION_INDUSTRIAL": "heartbeat_of_steam",
    "COMMEMORATION_ESPIONAGE": "bodyguard_of_lies",
    "COMMEMORATION_AERONAUTICAL": "sky_and_stars",
    "COMMEMORATION_TOURISM": "wish_you_were_here",
    "COMMEMORATION_AUTOMATON": "automaton_warfare",
}

BBG_GOLDEN_NOTES = {
    "monumentality": (
        "+2 Movement for Builders. Civilian units may be purchased with Faith, "
        "and Builders and Settlers are 10% cheaper."
    ),
    "pen_brush_and_voice": (
        "Each Inspiration gives a further 10% of the civic's cost, and each "
        "specialty district gives its city +2 Culture and +1 Gold."
    ),
    "exodus_of_the_evangelists": (
        "+15% Production toward military units. +1 Production from Encampments "
        "and their buildings. +2 Horses, Iron, and Niter per turn once revealed. "
        "Kills grant Culture equal to 40% of defeated Combat Strength."
    ),
    "hic_sunt_dracones": (
        "+2 Movement for Settlers and naval units. All newly settled cities "
        "start with 3 more Population. Cities with fewer than 2 specialty "
        "districts gain +100% Production toward districts."
    ),
    "to_arms": (
        "+15% Production toward military and support units, +10 Combat Strength "
        "attacking cities, Gold from kills, and +2 Niter, Coal, and Oil per "
        "turn once revealed."
    ),
    "heartbeat_of_steam": (
        "+10% Production toward Industrial-era and later wonders, +25% "
        "Production toward all projects, and Campus Science adjacency also "
        "provides Production."
    ),
    "wish_you_were_here": (
        "Cities with Governors receive +50% Tourism from World Wonders, +2 "
        "Great Musician points per city (doubled with a Broadcast Center), and "
        "+1 Appeal in cities with a National Park."
    ),
    "sky_and_stars": (
        "Grants Eurekas for Smart Materials and Offworld Mission. Aluminum "
        "mines accumulate +2 more per turn. +100% experience for all air units."
    ),
    "automaton_warfare": (
        "A Giant Death Robot in the Capital once Robotics is researched, +25% "
        "Production toward Giant Death Robots, 3 Uranium per turn, and Uranium "
        "mines accumulate +1 more per turn."
    ),
}


def apply(modded_path: Path, dedications: dict) -> None:
    """Update ``dedications`` in place from the BBG-modded database."""
    with closing(sqlite3.connect(f"file:{modded_path}?mode=ro", uri=True)) as db:
        eras = [
            row[0]
            for row in db.execute(
                "SELECT EraType FROM Eras ORDER BY ChronologyIndex"
            ).fetchall()
        ]
        if not eras:
            raise ValueError("missing Eras table in modded database")
        rows = db.execute(
            "SELECT CommemorationType, MinimumGameEra, MaximumGameEra "
            "FROM CommemorationTypes"
        ).fetchall()
        modifiers: dict[str, set[str]] = {}
        for kind, modifier in db.execute(
            "SELECT CommemorationType, ModifierId FROM CommemorationModifiers"
        ).fetchall():
            modifiers.setdefault(kind, set()).add(modifier)

    seen = set()
    for kind, minimum, maximum in rows:
        name = COMMEMORATION_IDS.get(kind)
        if name is None or name not in dedications:
            continue
        seen.add(name)
        first = eras.index(minimum) if minimum else 0
        last = eras.index(maximum) if maximum else len(eras) - 1
        dedications[name]["eras"] = [first, last]
        if name in BBG_GOLDEN_NOTES:
            dedications[name]["golden"] = BBG_GOLDEN_NOTES[name]

    if seen != set(COMMEMORATION_IDS.values()):
        missing = sorted(set(COMMEMORATION_IDS.values()) - seen)
        raise ValueError("missing CommemorationTypes rows: " + ", ".join(missing))

    drums = modifiers.get("COMMEMORATION_RELIGIOUS", set())
    if "COMMEMORATION_AERONAUTICAL_GREAT_PERSON_QUEST" in drums:
        dedications["exodus_of_the_evangelists"]["triggers"] = {"great_person": 1}
        dedications["exodus_of_the_evangelists"]["normal"] = (
            "+1 Era Score each time a Great Person is earned or purchased."
        )
