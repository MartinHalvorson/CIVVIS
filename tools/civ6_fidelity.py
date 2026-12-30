#!/usr/bin/env python3
"""Diff CIVVIS rules data against the shipped Civilization VI game database.

CIVVIS' ``data/*.json`` was hand-authored from the Civilopedia and the wiki.
The real game ships every rules constant as readable XML under
``Base/Assets/Gameplay/Data`` (plus expansion overlays), so the authoritative
values are available locally on any machine with the game installed. This tool
loads that database in the game's own load order, projects both sides onto a
common schema, and reports every numeric divergence.

It reads the game files; it never writes them, and it does not copy the game
database into the repository. Only the divergence report is an artifact.

Usage::

    python tools/civ6_fidelity.py                     # markdown report
    python tools/civ6_fidelity.py --json out.json     # machine-readable
    python tools/civ6_fidelity.py --check --max 0     # CI ratchet

``--check`` reads the compiled cache the game leaves behind and is the form
the workflow runs: on a machine with no Civilization VI (every hosted runner)
it prints a named skip notice and passes, so the ratchet is only ever a real
number on a fleet Mac with the game installed — run it there before ready.

``--civ6`` (or ``$CIV6_INSTALL``/``$CIV6_DIR``) overrides install
auto-detection, and accepts either the install root or the assets directory
inside the macOS app bundle. Exit status is
1 when the divergence count exceeds ``--max-divergences``, so the audit can be
wired into CI as a ratchet once a table reaches parity.
"""

from __future__ import annotations

import argparse
import sqlite3
import urllib.parse
import datetime
import json
import os
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_ability_values as ability_values  # noqa: E402
import civ6_congress as congress  # noqa: E402
import civ6_env  # noqa: E402

REPO = Path(__file__).resolve().parent.parent

# Gathering Storm ruleset: base game, then the two expansion overlays, applied
# in the order the game applies them, then the content packs a standard
# all-content game enables (civilization, leader and landmark packs).
# Scenario and optional-game-mode packs stay out: their rules only apply
# inside those modes.
CONTENT_PACKS = [
    "Aztec_Montezuma",
    "Poland_Jadwiga",
    "Australia",
    "Macedonia_Persia",
    "Nubia_Amanitore",
    "Indonesia_Khmer",
    "Maya_GranColombia",
    "GranColombia_Maya",
    "Ethiopia",
    "Byzantium_Gaul",
    "Babylon",
    "KublaiKhan_Vietnam",
    "Portugal",
    "VikingsLandmarks",
    "CatherineDeMedici",
    "TeddyRoosevelt",
    "GreatBuilders",
    "GreatNegotiators",
    "GreatWarlords",
    "RulersOfChina",
    "RulersOfEngland",
    "RulersOfTheSahara",
    "JuliusCaesar",
]
LOAD_ORDER = [
    "Base/Assets/Gameplay/Data",
    "DLC/Expansion1/Data",
    "DLC/Expansion2/Data",
] + [f"DLC/{pack}/Data" for pack in CONTENT_PACKS]

# Pack files that never carry rules tables, or that belong to optional modes.
#
# ``RemoveData`` is *not* excluded: those files are how the later packs retire
# content, and skipping them left the audit comparing rows the shipped game no
# longer has. The Biosphere is the case that found it — Byzantium & Gaul
# deletes its `+8 Science` yield when Gathering Storm is active, so the audit
# reported CIVVIS as missing a yield it is correct not to have.
PACK_EXCLUDE = re.compile(
    r"_MODE|Icons|Colors|Config|Civilopedia|Loc_|Text|Audio|ARX",
    re.IGNORECASE,
)

# An expansion ships a compatibility overlay that only applies when the *other*
# expansion is also installed (`Expansion1_Expansion2.xml` is the Gathering
# Storm rebalance of Rise and Fall content). Sorted filename order applies it
# before the rows it edits exist, so its `<Update>` elements silently match
# nothing: the Eye of the Sahara kept Rise and Fall's 1 Production instead of
# Gathering Storm's 2. These are applied last, after every base table is in.
CROSS_EXPANSION = re.compile(r"_Expansion[12]\.xml$", re.IGNORECASE)

# Tables we project onto CIVVIS' schema, and the primary key of each.
TABLE_KEYS = {
    "Units": "UnitType",
    "Units_XP2": "UnitType",
    "Buildings_XP2": "BuildingType",
    "UnitUpgrades": ("Unit", "UpgradeUnit"),
    "Unit_BuildingPrereqs": ("Unit", "PrereqBuilding"),
    "BuildingReplaces": "CivUniqueBuildingType",
    "Technologies": "TechnologyType",
    "Civics": "CivicType",
    "Technologies_XP2": "TechnologyType",
    "Civics_XP2": "CivicType",
    "TechnologyRandomCosts": ("TechnologyType", "Cost"),
    "CivicRandomCosts": ("CivicType", "Cost"),
    "Buildings": "BuildingType",
    "Building_TourismBombs_XP2": "BuildingType",
    "Districts": "DistrictType",
    "TechnologyPrereqs": ("Technology", "PrereqTech"),
    "CivicPrereqs": ("Civic", "PrereqCivic"),
    "Terrains": "TerrainType",
    "Terrain_YieldChanges": ("TerrainType", "YieldType"),
    "Features": "FeatureType",
    # Gathering Storm's own feature columns live in a side table, not in
    # `Features`. `Volcano` is the one the audit reads: it names the four
    # features that can go active and erupt.
    "Features_XP2": "FeatureType",
    "Improvements_XP2": "ImprovementType",
    "Feature_YieldChanges": ("FeatureType", "YieldType"),
    "Feature_AdjacentYields": ("FeatureType", "YieldType"),
    "Resources": "ResourceType",
    "Resource_YieldChanges": ("ResourceType", "YieldType"),
    "Resource_ValidTerrains": ("ResourceType", "TerrainType"),
    "Resource_ValidFeatures": ("ResourceType", "FeatureType"),
    "Improvements": "ImprovementType",
    "Improvements_MODE": "ImprovementType",
    "Improvement_Tourism": ("ImprovementType", "TourismSource"),
    "Improvement_YieldChanges": ("ImprovementType", "YieldType"),
    "Improvement_ValidTerrains": ("ImprovementType", "TerrainType"),
    "Improvement_ValidFeatures": ("ImprovementType", "FeatureType"),
    "Improvement_ValidResources": ("ImprovementType", "ResourceType"),
    "Improvement_ValidBuildUnits": ("ImprovementType", "UnitType"),
    # ⚠ NOT keyed by `Id`. The shipped table carries a duplicate: Id 225 is
    # both `CAMP / GOLD / TECH_SYNTHETIC_MATERIALS` and `FISHING_BOATS /
    # PRODUCTION / CIVIC_COLONIALISM`, so an Id key silently kept one row and
    # dropped the other, and Colonialism's +1 Production on Fishing Boats went
    # unaudited for the life of this tool — CIVVIS never modelled it, and the
    # first per-plot export (run civvis-20260816T115139Z) showed every worked
    # boat one Production under the host for fifty turns. The prerequisite
    # columns are alternately NULL, so `_key` fills the absent one with "".
    "Improvement_BonusYieldChanges": (
        "ImprovementType", "YieldType", "PrereqTech", "PrereqCivic",
    ),
    "Resource_Harvests": ("ResourceType", "YieldType"),
    "Feature_Removes": ("FeatureType", "YieldType"),
    "District_Adjacencies": ("DistrictType", "YieldChangeId"),
    "Adjacency_YieldChanges": "ID",
    "Boosts": ("TechnologyType", "CivicType"),
    "GoodyHuts": "GoodyHutType",
    "GoodyHutSubTypes": "SubTypeGoodyHut",
    "ModifierArguments": ("ModifierId", "Name"),
    "TraitModifiers": ("TraitType", "ModifierId"),
    "Eras": "EraType",
    "GreatPersonIndividuals": "GreatPersonIndividualType",
    "GlobalParameters": "Name",
    "GreatWorks": "GreatWorkType",
    "GreatWork_YieldChanges": ("GreatWorkType", "YieldType"),
    "WMDs": "WeaponType",
    "Maps": "MapSizeType",
    "Happinesses": "HappinessType",
    "Happinesses_XP1": "HappinessType",
    "Routes": "RouteType",
    "RandomEvents": "RandomEventType",
    "RandomEvent_Frequencies": ("RandomEventType", "RealismSettingType"),
    "RandomEvent_Damages": ("RandomEventType", "DamageType"),
    "RandomEvent_Yields": ("RandomEventType", "YieldType", "FeatureType"),
    "RandomEvent_PillagedImprovements": ("RandomEventType", "ImprovementType"),
    "Building_YieldChanges": ("BuildingType", "YieldType"),
    "Building_YieldsPerEra": ("BuildingType", "YieldType"),
    "Building_GreatPersonPoints": ("BuildingType", "GreatPersonClassType"),
    "Building_GreatWorks": ("BuildingType", "GreatWorkSlotType"),
    "Building_ValidTerrains": ("BuildingType", "TerrainType"),
    "Building_ValidFeatures": ("BuildingType", "FeatureType"),
    "Building_RequiredFeatures": ("BuildingType", "FeatureType"),
    "Policies": "PolicyType",
    "ObsoletePolicies": ("PolicyType", "ObsoletePolicy"),
    "Policy_GovernmentExclusives_XP2": ("PolicyType", "GovernmentType"),
    "Governments": "GovernmentType",
    "Government_SlotCounts": ("GovernmentType", "GovernmentSlotType"),
    "Beliefs": "BeliefType",
    "UnitPromotions": "UnitPromotionType",
    "UnitPromotionPrereqs": ("UnitPromotion", "PrereqUnitPromotion"),
    "Projects": "ProjectType",
    "Project_GreatPersonPoints": ("ProjectType", "GreatPersonClassType"),
    "Project_YieldConversions": ("ProjectType", "YieldType"),
    # The difficulty ladder. The handicaps are ordinary modifiers whose
    # arguments scale off the rung (`LinearScaleFromDefaultHandicap`) and whose
    # requirement sets name the rung they start at, so the rung tables alone
    # say nothing: `Difficulties` is eight names.
    "Difficulties": "DifficultyType",
    "Modifiers": "ModifierId",
    "Requirements": "RequirementId",
    "RequirementArguments": ("RequirementId", "Name"),
    "RequirementSetRequirements": ("RequirementSetId", "RequirementId"),
    "MajorStartingUnits": ("Unit", "Era", "District", "MinDifficulty"),
    "StartingBuildings": ("Building", "Era", "District", "MinDifficulty"),
    "BarbarianAttackForces": "AttackForceType",
}
TABLE_KEYS.update(ability_values.TABLES)
TABLE_KEYS.update(congress.TABLES)

# Key columns the shipped schema leaves NULL on some rows. `_key` fills them
# with "" rather than dropping the row: a `MajorStartingUnits` row with no
# `MinDifficulty` is the grant every rung receives, not a malformed row.
NULLABLE_KEY_COLUMNS = {
    "Improvement_BonusYieldChanges": {"PrereqTech", "PrereqCivic"},
    "MajorStartingUnits": {"MinDifficulty"},
    "StartingBuildings": {"MinDifficulty"},
}

# Only parse files that can carry those tables. Parsing every gameplay XML
# costs about a minute; this keeps a full audit under a couple of seconds.
# The expansions ship a plain overlay plus a ``_Major`` overlay per table; the
# latter carries the rebalance passes and is applied after it, which sorted
# filename order already gives us ('.' sorts before '_').
FILE_PATTERN = re.compile(
    r"^(Expansion[12]_)?"
    r"(Units|Technologies|Civics|Buildings|Districts|Terrains|Features|Resources"
    r"|Improvements|Policies|Governments|Beliefs|UnitPromotions|Projects|GreatWorks"
    r"|GoodyHuts|Eras|GreatPeople(?:_[A-Za-z]+)?|GlobalParameters|WMDs|Maps"
    r"|Happinesses|Happinesses_XP1|Routes|Alliances|Barbarians|Difficulties|Leaders|RandomEvents"
    r"|Governors|UnitAbilities|Civilizations|CityStates|Moments|Emergencies"
    r"|Congress|Modifiers)"
    r"(_Major)?\.xml$",
    re.IGNORECASE,
)

# The expansions' retirement files: `<Delete>` rows against base tables.
REMOVE_DATA = re.compile(r"^Expansion[12]_RemoveData\.xml$", re.IGNORECASE)

ERAS = [
    "ERA_ANCIENT",
    "ERA_CLASSICAL",
    "ERA_MEDIEVAL",
    "ERA_RENAISSANCE",
    "ERA_INDUSTRIAL",
    "ERA_MODERN",
    "ERA_ATOMIC",
    "ERA_INFORMATION",
    "ERA_FUTURE",
]


def find_install(explicit: str | None) -> Path:
    r"""The assets root to audit against, via the one shared resolver.

    ★★★★★ THIS AUDIT COULD NOT FIND AN INSTALL ON ANY MACHINE IN THIS FLEET.
    The list that stood here held four paths and every one of them began
    ``C:\`` or ``D:\``. The fleet runs on macOS, where the gameplay database
    is not at the install root at all but inside the signed app bundle, at
    ``Civ6.app/Contents/Assets``. So the guard against modelling a *different
    game* than Civilization VI reported "install not found" and did nothing,
    unless someone happened to pass the nested path by hand.

    That is not hypothetical damage. It is why #2049 read the compiled
    ``DebugGameplay.sqlite`` cache directly instead — bypassing this tool's
    ruleset refusal — and shipped Vanilla belief values as Gathering Storm,
    retracted the next day in #2050.

    ``civ6_env`` already knew the bundle layout; its ``ASSETS_SUBPATH``
    constant is documented as the path *this audit wants*. The accommodation
    was written and never wired up.
    """
    path = civ6_env.assets_dir(explicit)
    if not (path / LOAD_ORDER[0]).is_dir():
        raise SystemExit(f"no Civilization VI gameplay data under {path}")
    return path


# ---------------------------------------------------------------- game database


class Database:
    """The subset of the gameplay database this audit needs.

    Rows are keyed by primary key so that ``<Update>``, ``<Replace>`` and
    ``<Delete>`` elements from the expansion overlays resolve exactly the way
    the game's own loader resolves them.
    """

    def __init__(self) -> None:
        self.tables: dict[str, dict[tuple, dict]] = {}
        # Per table, each column's lower-case name -> the spelling in use.
        # The compiled database has ``BeliefModifiers.ModifierID``, the XML has
        # ``ModifierId``.
        self.columns: dict[str, dict[str, str]] = {
            "Units": {"domain": "Domain"},
            "BeliefModifiers": {"modifierid": "ModifierId"},
        }

    def _key(self, table: str, row: dict) -> tuple | None:
        spec = TABLE_KEYS[table]
        if table == "Boosts":
            # A boost row names the technology OR the civic it boosts,
            # never both.
            node = row.get("TechnologyType") or row.get("CivicType")
            return (node,) if node else None
        columns = spec if isinstance(spec, tuple) else (spec,)
        optional = NULLABLE_KEY_COLUMNS.get(table, set())
        if not all(column in row for column in columns if column not in optional):
            return None
        return tuple(row.get(column, "") for column in columns)

    @staticmethod
    def _fields(node) -> dict:
        """Columns of a row-ish node.

        The gameplay XML uses both spellings interchangeably: attributes
        (``<Row Cost="80"/>``) in the base tables, child elements
        (``<Set><Cost>730</Cost></Set>``) in most expansion updates. Missing
        the second form silently drops every expansion rebalance.
        """
        fields = dict(node.attrib)
        for child in node:
            fields[child.tag] = (child.text or "").strip()
        return fields

    def _delete_types(self, node) -> None:
        """Retire every row whose key names a type the ruleset just deleted.

        ⚠ `Types` IS THE PARENT TABLE OF THE WHOLE GAMEPLAY DATABASE. Every
        `<Policies>`-style row's key column is declared
        ``REFERENCES Types(Type) ON DELETE CASCADE``, so a single
        ``<Types><Delete Type="POLICY_MERITOCRACY"/>`` removes the policy, its
        modifiers and its Civilopedia page at once — and a pack that retires
        content this way ships **no** `<Policies><Delete>` beside it.

        Without this the audit read those rows as content CIVVIS was missing.
        Five of them were sitting in the "only in Civ VI" column on 2026-08-23:
        Gathering Storm deletes `POLICY_MERITOCRACY` and `POLICY_SACK` (both
        expansions retire them), and `Expansion2_Projects.xml` deletes
        `PROJECT_LAUNCH_MARS_HABITATION`, `_HYDROPONICS` and `_REACTOR` when it
        replaces the Mars space race with the Exoplanet Expedition. Four
        Beliefs and Genghis Khan are retired the same way. CIVVIS is correct
        not to carry any of them, and an agent closing the coverage gap by
        reading that column would have modelled content the shipped game does
        not have — the exact failure the `RemoveData` comment in
        `load_database` records twice already.
        """
        doomed = {
            child.attrib["Type"]
            for child in node
            if child.tag == "Delete" and child.attrib.get("Type")
        }
        if not doomed:
            return
        for rows in self.tables.values():
            for key in [key for key in rows if doomed.intersection(key)]:
                del rows[key]

    def _spelled(self, table: str, row: dict) -> dict:
        """`row` with each column named as the table's earlier rows name it.

        SQLite ignores the case of a column name; a dictionary does not.
        `Expansion1_Units.xml` writes the Supply Convoy's `DOMAIN`, and
        `Expansion2_Districts.xml` sets the Aerodrome's `Airslots` to 2, which
        this audit read as a new column beside an `AirSlots` still at 4.
        """
        names = self.columns.setdefault(table, {})
        return {names.setdefault(column.lower(), column): value for column, value in row.items()}

    def apply_file(self, path: Path) -> None:
        try:
            root = ET.parse(path).getroot()
        except ET.ParseError as exc:  # a malformed overlay should not be fatal
            print(f"warning: {path.name}: {exc}", file=sys.stderr)
            return
        if root.tag != "GameInfo":
            return
        for table_node in root:
            table = table_node.tag
            if table == "Types":
                self._delete_types(table_node)
                continue
            if table not in TABLE_KEYS:
                continue
            rows = self.tables.setdefault(table, {})
            for node in table_node:
                if node.tag in ("Row", "Replace"):
                    row = self._spelled(table, self._fields(node))
                    key = self._key(table, row)
                    if key is None:
                        continue
                    rows.setdefault(key, {}).update(row)
                elif node.tag == "Update":
                    where_node, set_node = node.find("Where"), node.find("Set")
                    where = self._spelled(table, self._fields(where_node)) if where_node is not None else {}
                    updates = self._spelled(table, self._fields(set_node)) if set_node is not None else {}
                    for row in rows.values():
                        if all(row.get(k) == v for k, v in where.items()):
                            row.update(updates)
                elif node.tag == "Delete":
                    # Expansion2_Policies.xml:210–212 names one predecessor
                    # in a child element. Reading only the attributes made
                    # the predicate empty and erased all ObsoletePolicies.
                    where = self._spelled(table, self._fields(node))
                    doomed = [
                        key
                        for key, row in rows.items()
                        if all(row.get(k) == v for k, v in where.items())
                    ]
                    for key in doomed:
                        del rows[key]

    def rows(self, table: str) -> list[dict]:
        # Unlisted, a table is never loaded, and every comparison against it
        # would pass on nothing.
        if table not in TABLE_KEYS:
            raise KeyError(f"{table} is not in TABLE_KEYS")
        return list(self.tables.get(table, {}).values())


CACHE_DATABASE_PATHS = (
    "~/Library/Application Support/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite",
    # The Aspyr build nests the user directory one level deeper.
    "~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/"
    "Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite",
    "~/AppData/Local/Firaxis Games/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite",
)


def find_cache_database(explicit: str | None = None) -> Path | None:
    """The compiled gameplay database a previous run of the game left behind.

    This is the same ruleset ``load_database`` reconstructs from XML, already
    resolved through the load order, and it survives uninstalling the game. It
    is the only route to the shipped numbers on a machine without an install.

    The newest file wins, not the first path. The game moved its user directory
    and left the old one behind: until 2026-12-23 this Mac's audits read a
    database from March 2023 while the game wrote a new one every launch.
    """
    if explicit:
        path = Path(explicit).expanduser()
        return path if path.is_file() else None
    found = [path for path in map(lambda p: Path(p).expanduser(), CACHE_DATABASE_PATHS)
             if path.is_file()]
    return max(found, key=lambda path: path.stat().st_mtime, default=None)


def written(reference: Path) -> str:
    """When a compiled database was written, for the line that names it."""
    if not reference.is_file():
        return ""
    day = datetime.date.fromtimestamp(reference.stat().st_mtime)
    return f", written {day.isoformat()}"


# Rows that exist only once Gathering Storm is in the load order. CIVVIS models
# the Gathering Storm ruleset, so a reference without these is a DIFFERENT GAME
# and every number it disagrees about is a false divergence.
#
# ⚠⚠ THIS IS NOT HYPOTHETICAL AND THE FAILURE IS SILENT AND EXPENSIVE. The
# compiled cache under `Cache/DebugGameplay.sqlite` is whatever ruleset the game
# last ran, and a session launched without the expansion leaves a vanilla
# database sitting exactly where `--cache` looks for it. Audited against one of
# those, this tool reported **210 divergent fields across 27 tables** — and
# printed "(Gathering Storm load order)" at the top of the report while doing
# it, because that line was a hard-coded claim rather than something checked.
#
# Acting on that report means editing correct Gathering Storm values to match
# vanilla ones: `astronomy` from 730 to 660, `banking` from 600 to 540, and so
# on down forty-two technologies. The audit would then read clean, and the rules
# data would be wrong.
#
# Sentinels are spread across three tables so a partial or corrupt reference
# cannot pass by carrying one of them.
GATHERING_STORM_SENTINELS: tuple[tuple[str, str, str], ...] = (
    ("Technologies", "TechnologyType", "TECH_BUTTRESS"),
    ("Technologies", "TechnologyType", "TECH_REFINING"),
    ("Technologies", "TechnologyType", "TECH_SEASTEADS"),
    ("Civics", "CivicType", "CIVIC_ENVIRONMENTALISM"),
    ("Units", "UnitType", "UNIT_SUPPLY_CONVOY"),
)


def missing_gathering_storm_rows(database: "Database") -> list[str]:
    """Which Gathering Storm sentinels the reference does not carry."""
    missing = []
    for table, column, value in GATHERING_STORM_SENTINELS:
        rows = database.tables.get(table) or {}
        if not any(row.get(column) == value for row in rows.values()):
            missing.append(f"{table}.{value}")
    return missing


def refuse_a_reference_from_another_ruleset(database: "Database", where: Path) -> int:
    """0 when the reference is Gathering Storm; 2 with an explanation when not."""
    missing = missing_gathering_storm_rows(database)
    if not missing:
        return 0
    print(
        f"{where} is not a Gathering Storm database: it is missing "
        f"{', '.join(missing)}.\n"
        "CIVVIS models the Gathering Storm ruleset, so every difference against "
        "this reference would be a false divergence, and 'fixing' them would "
        "replace correct expansion values with vanilla ones.\n"
        "The compiled cache is whatever ruleset the game last ran. Launch "
        "Civilization VI once with Gathering Storm enabled to rewrite it, or "
        "audit against an install with `--civ6 <path>`.",
        file=sys.stderr,
    )
    return 2


def load_cache_database(path: Path, *, require_gathering_storm: bool = True) -> Database:
    """The compiled cache, refused unless it is the ruleset CIVVIS models.

    ★★★★★ THE CHECK IS IN THE DOOR AND NOT BESIDE IT, BECAUSE BESIDE IT WAS
    WALKED PAST. `main` called `refuse_a_reference_from_another_ruleset` right
    after loading and that was the whole protection: any other caller — a tool,
    a test, an agent opening the same file with `sqlite3` in three lines —
    inherited none of it. On 2026-08-18 that is exactly what happened. #2049
    read the Founder-belief modifiers straight out of this cache, found the
    domestic/foreign distinction the base game draws, and shipped it as a
    fidelity fix. The cache held Vanilla. `Expansion2_RemoveData.xml` deletes
    all four of those modifiers and Gathering Storm replaces them with the
    per-city and per-follower forms `beliefs.json` already had, so the "fix"
    replaced correct expansion values with base-game ones, moved the frozen
    rating anchor and burned a ledger version. #2050 reverted it.

    `require_gathering_storm=False` is for a caller that deliberately wants a
    foreign ruleset — the tests do — and is the only way past this.
    """
    database = Database()
    uri = f"file:{urllib.parse.quote(str(path))}?mode=ro&immutable=1"
    connection = sqlite3.connect(uri, uri=True)
    try:
        connection.row_factory = sqlite3.Row
        present = {
            name
            for (name,) in connection.execute(
                "select name from sqlite_master where type = 'table'"
            )
        }
        for table in TABLE_KEYS:
            if table not in present:
                continue
            rows = database.tables.setdefault(table, {})
            for record in connection.execute(f'select * from "{table}"'):
                # A NULL column is an absent attribute, not an empty one, so
                # the projections fall back to the same defaults they use for
                # a row the XML simply did not spell out.
                row = {
                    column: str(value)
                    for column, value in dict(record).items()
                    if value is not None
                }
                row = database._spelled(table, row)
                key = database._key(table, row)
                if key is None:
                    continue
                rows[key] = row
    finally:
        connection.close()
    if require_gathering_storm:
        code = refuse_a_reference_from_another_ruleset(database, path)
        if code != 0:
            raise SystemExit(code)
    return database


def game_mode_criteria(manifest: ET.Element) -> set[str]:
    """The manifest's criteria that hold only with an optional game mode on."""
    return {
        criteria.attrib.get("id", "")
        for criteria in manifest.iterfind("ActionCriteria/Criteria")
        if any(
            (node.text or "").strip().startswith("GAMEMODE_")
            for node in criteria.iterfind("ConfigurationValueMatches/ConfigurationId")
        )
    }


def content_pack_database_files(pack_root: Path) -> list[Path]:
    """Return a content pack's gameplay files in the order Civ VI loads them.

    Content packs do not use lexical filename order.  Their ``.modinfo``
    declares one ``UpdateDatabase`` action for the base pack and later actions
    for each expansion; a later action is allowed to update rows introduced by
    the earlier one.  Sorting the directory made those overlays run first:
    ``Byzantium_Gaul_Expansion2.xml`` preceded ``Byzantium_Gaul_Units.xml`` and
    was then overwritten by the latter.  The same failure inverted Prasat,
    Sukiennice, Tlachtli, and Eyjafjallajökull.

    A priority on a ``File`` is a descending load priority (the shipped
    ``RemoveData`` files use 2 so they retire rows before the ordinary overlay
    at the default priority).  Packs without a manifest retain the old sorted
    fallback; the shipped roster has one manifest for every pack whose data
    needs a staged overlay.
    """
    data_directory = pack_root / "Data"
    if not data_directory.is_dir():
        data_directory = pack_root
    manifests = sorted(pack_root.glob("*.modinfo"))
    if not manifests:
        return [
            path
            for path in sorted(data_directory.rglob("*.xml"))
            if not PACK_EXCLUDE.search(path.name)
        ]

    try:
        root = ET.parse(manifests[0]).getroot()
    except ET.ParseError as exc:
        print(f"warning: {manifests[0].name}: {exc}", file=sys.stderr)
        return [
            path
            for path in sorted(data_directory.rglob("*.xml"))
            if not PACK_EXCLUDE.search(path.name)
        ]

    ordered: list[Path] = []
    seen: set[Path] = set()
    in_game_actions = root.find("InGameActions")
    actions = (
        in_game_actions.findall("UpdateDatabase")
        if in_game_actions is not None
        else []
    )
    optional_modes = game_mode_criteria(root)
    for action in actions:
        if action.attrib.get("criteria") in optional_modes:
            # Not every such file says `_MODE`: Dramatic Ages retires Twilight
            # Valor in `Byzantium_Gaul_RemoveData_Expansion1.xml`.
            seen.update(
                pack_root / (node.text or "").strip() for node in action.findall("File")
            )
            continue
        action_files: list[tuple[int, int, Path]] = []
        for index, file_node in enumerate(action.findall("File")):
            relative = (file_node.text or "").strip()
            if not relative or not relative.lower().endswith(".xml"):
                continue
            path = pack_root / relative
            if (
                not path.is_file()
                or PACK_EXCLUDE.search(path.name)
                or path in seen
            ):
                continue
            try:
                priority = int(file_node.attrib.get("Priority", "0"))
            except ValueError:
                priority = 0
            action_files.append((-priority, index, path))
        action_files.sort()
        for _, _, path in action_files:
            seen.add(path)
            ordered.append(path)

    # A manifest can omit a tracked data file on older ports.  Keep the audit
    # complete without allowing the omitted file to leap ahead of a declared
    # overlay: append only such files, in the historical lexical fallback.
    for path in sorted(data_directory.rglob("*.xml")):
        if not PACK_EXCLUDE.search(path.name) and path not in seen:
            ordered.append(path)
    return ordered


def core_database_files(pack_root: Path) -> list[Path]:
    """Return an expansion core's gameplay files in manifest order.

    ``Expansion1_Expansion2.xml`` runs before the later core content.
    Deferring it would give Pike and Shot upkeep 3 instead of 4. In
    Gathering Storm, Expansion2 also ships its own versions of Rise and
    Fall's core data. Loading both would retire Limitanei at Martial Law,
    an edge absent from the compiled Gathering Storm database.
    """
    data_directory = pack_root / "Data"
    if not data_directory.is_dir():
        data_directory = pack_root
    manifests = sorted(pack_root.glob("*.modinfo"))
    if not manifests:
        return [
            path
            for path in sorted(data_directory.rglob("*.xml"))
            if REMOVE_DATA.match(path.name)
            or FILE_PATTERN.match(path.name)
            or CROSS_EXPANSION.search(path.name)
        ]

    try:
        root = ET.parse(manifests[0]).getroot()
    except ET.ParseError as exc:
        print(f"warning: {manifests[0].name}: {exc}", file=sys.stderr)
        return [
            path
            for path in sorted(data_directory.rglob("*.xml"))
            if REMOVE_DATA.match(path.name)
            or FILE_PATTERN.match(path.name)
            or CROSS_EXPANSION.search(path.name)
        ]

    # Exclude only a criterion that requires the earlier game core alone.
    # Expansion1AndBeyond also names Expansion1, alongside a RuleSetInUse
    # alternative which admits Gathering Storm.
    earlier_core = {
        criterion.get("id")
        for criterion in root.findall("ActionCriteria/Criteria")
        if criterion.get("id")
        and len(criterion) == 1
        and criterion.findtext("GameCoreInUse", "").strip() == "Expansion1"
    }
    inactive: set[Path] = set()
    ordered: list[Path] = []
    seen: set[Path] = set()
    for action in root.findall("InGameActions/UpdateDatabase"):
        if action.get("criteria") in earlier_core:
            # Keep the fallback below from reinstating these files. A
            # second, active declaration can still load a shared file.
            inactive.update(pack_root / (f.text or "").strip() for f in action.findall("File"))
            continue
        action_files: list[tuple[int, int, Path]] = []
        for index, file_node in enumerate(action.findall("File")):
            relative = (file_node.text or "").strip()
            if not relative or not relative.lower().endswith(".xml"):
                continue
            path = pack_root / relative
            if (
                not path.is_file()
                or PACK_EXCLUDE.search(path.name)
                or path in seen
                or not (
                    REMOVE_DATA.match(path.name)
                    or FILE_PATTERN.match(path.name)
                    or CROSS_EXPANSION.search(path.name)
                )
            ):
                continue
            try:
                priority = int(file_node.attrib.get("Priority", "0"))
            except ValueError:
                priority = 0
            action_files.append((-priority, index, path))
        action_files.sort()
        for _, _, path in action_files:
            seen.add(path)
            ordered.append(path)

    for path in sorted(data_directory.rglob("*.xml")):
        if (
            path not in seen
            and path not in inactive
            and not PACK_EXCLUDE.search(path.name)
            and (
                REMOVE_DATA.match(path.name)
                or FILE_PATTERN.match(path.name)
                or CROSS_EXPANSION.search(path.name)
            )
        ):
            ordered.append(path)
    return ordered


def load_database(install: Path) -> Database:
    database = Database()
    for relative in LOAD_ORDER:
        directory = install / relative
        if not directory.is_dir():
            if not relative.startswith("DLC/"):
                print(f"warning: missing load-order directory {relative}", file=sys.stderr)
            continue
        core = relative in LOAD_ORDER[:3]
        # ⚠ AN EXPANSION RETIRES BASE ROWS IN `<Expansion>_RemoveData.xml`, AND
        # THAT FILE NEVER MATCHED `FILE_PATTERN`. Expansion1 ships 394 `<Delete>`
        # rows and Expansion2 572 — TechnologyPrereqs, Policies, Resource_
        # ValidFeatures, Improvement_BonusYieldChanges, District_Adjacencies
        # among them — and none was ever applied, so this route's reference
        # kept rows the shipped game deleted: Robotics still granting Pasture
        # Production (Id 9, retired for Replaceable Parts) "confirmed" a wrong
        # CIVVIS grant, Cartography and Mass Production kept a Shipbuilding
        # prerequisite the game removed, Niter kept a Floodplains feature, the
        # Sphinx kept Snow, and Colonialism's Fishing Boats Production sat
        # behind a duplicate Id (see TABLE_KEYS). The modinfo loads the file
        # at `Priority="1"` — FIRST in its expansion — so the base rows it
        # retires are gone before the expansion re-adds its own (every base
        # Boost is deleted here and re-declared in Expansion2_Technologies);
        # it is applied first here for the same reason.
        if core:
            paths = core_database_files(directory.parent)
            for path in paths:
                if REMOVE_DATA.match(path.name):
                    database.apply_file(path)
            for path in paths:
                if not REMOVE_DATA.match(path.name):
                    database.apply_file(path)
        else:
            for path in content_pack_database_files(directory.parent):
                # Content packs interleave tables freely (and ship
                # ``<Pack>_Expansion2.xml`` compat overlays).  The manifest
                # order matters: an expansion action updates rows from the
                # pack's base action, so lexical rglob order can silently
                # erase the final value.  apply_file still skips tables the
                # audit does not track.
                database.apply_file(path)
    return database


# ------------------------------------------------------------------ projection


# CIVVIS spells a handful of identifiers without the game's article. These are
# naming choices, not rules divergences, so the audit resolves them.
ALIASES = {
    "the_wheel": "wheel",
    # Firaxis's internal district type predates the final Civilopedia name.
    "theater": "theater_square",
    # Wonders CIVVIS names in the order the Civilopedia does. Without these
    # three the audit silently compares nothing for them.
    "halicarnassus_mausoleum": "mausoleum_at_halicarnassus",
    "statue_liberty": "statue_of_liberty",
    "university_sankore": "university_of_sankore",
    # Unique units: the game prefixes them with their civilization, CIVVIS
    # names them the way the Civilopedia does. Nine units compared nothing at
    # all before these, which is the whole point of the three above.
    "roman_legion": "legion",
    "greek_hoplite": "hoplite",
    "aztec_eagle_warrior": "eagle_warrior",
    "sumerian_war_cart": "war_cart",
    "nubian_pitati": "pitati_archer",
    "egyptian_chariot_archer": "maryannu_chariot_archer",
    "scythian_horse_archer": "saka_horse_archer",
    "mongolian_keshig": "keshig",
    "polish_hussar": "winged_hussar",
    "chinese_crouching_tiger": "crouching_tiger",
    # Four more of the same shape, found by reading the two "only in" columns
    # together: each of these was reported missing from CIVVIS *and* extra in
    # CIVVIS at the same time, which is what an unresolved rename looks like.
    "portuguese_nau": "nau",
    "maori_toa": "toa",
    "ethiopian_oromo_cavalry": "oromo_cavalry",
    "lahore_nihang": "nihang",
    "antiair_gun": "anti_air_gun",
    "gaul_gaesatae": "gaesatae",
    "japanese_samurai": "samurai",
    "macedonian_hypaspist": "hypaspist",
    "indian_varu": "varu",
    "mali_mandekalu_cavalry": "mandekalu_cavalry",
    "russian_cossack": "cossack",
    "american_rough_rider": "rough_rider",
    "vietnamese_voi_chien": "voi_chien",
    # The rest of the shipped roster, added together from the installed
    # database (docs/DECISIVE_WINDOWS.md §6).
    "arabian_mamluk": "mamluk",
    "babylonian_sabum_kibittum": "sabum_kibittum",
    "brazilian_minas_geraes": "minas_geraes",
    "byzantine_dromon": "dromon",
    "canada_mountie": "mountie",
    "cree_okihtcitaw": "okihtcitaw",
    "norwegian_longship": "viking_longship",
    "english_seadog": "sea_dog",
    "english_redcoat": "redcoat",
    "french_garde_imperiale": "garde_imperiale",
    "georgian_khevsureti": "khevsureti",
    "german_uboat": "u_boat",
    "hungary_huszar": "huszar",
    "hungary_black_army": "black_army",
    "inca_warakaq": "warakaq",
    "indonesian_jong": "jong",
    "khmer_domrey": "domrey",
    "korean_hwacha": "hwacha",
    "macedonian_hetairoi": "hetairoi",
    "mapuche_malon_raider": "malon_raider",
    "mayan_hulche": "hulche",
    "norwegian_berserker": "berserker",
    "ottoman_barbary_corsair": "barbary_corsair",
    "suleiman_janissary": "janissary",
    "persian_immortal": "immortal",
    "scottish_highlander": "highlander",
    "spanish_conquistador": "conquistador",
    "sweden_carolean": "carolean",
    "zulu_impi": "impi",
    "american_p51": "p51_mustang",
    # Warrior Monk promotions carry a MONK_ prefix in the shipped table, and
    # three more differ by a word. Same blind spot as the unique units.
    "monk_shadow_strike": "shadow_strike",
    "monk_twilight_veil": "twilight_veil",
    "monk_exploding_palms": "exploding_palms",
    "monk_disciples": "disciples",
    "monk_sweeping_wind": "sweeping_wind",
    "monk_dancing_crane": "dancing_crane",
    "monk_cobra_strike": "cobra_strike",
    # Spy promotions carry a SPY_ prefix in the shipped table; CIVVIS names them
    # the way the promotion screen does, and the espionage engine has always
    # spelled them that way. `guerilla` is Firaxis' spelling, not a second
    # promotion — `civ6_unit_promotion_name` already translates that one letter.
    "spy_ace_driver": "ace_driver",
    "spy_cat_burglar": "cat_burglar",
    "spy_con_artist": "con_artist",
    "spy_covert_action": "covert_action",
    "spy_demolitions": "demolitions",
    "spy_disguise": "disguise",
    "spy_guerilla_leader": "guerrilla_leader",
    "spy_license_to_kill": "license_to_kill",
    "spy_linguist": "linguist",
    "spy_polygraph": "polygraph",
    "spy_quartermaster": "quartermaster",
    "spy_rocket_scientist": "rocket_scientist",
    "spy_satchel_charges": "satchel_charges",
    "spy_seduction": "seduction",
    "spy_smear_campaign": "smear_campaign",
    "spy_surveillance": "surveillance",
    "spy_technologist": "technologist",
    "surf_rock": "surf_band",
    "goes_to": "goes_to_11",
    "pop": "pop_star",
    "super_carrier": "supercarrier",
    # Government Plaza buildings ship under a GOV_ theme name rather than
    # their title. GOV_TALL/GOV_WIDE are resolved by effect, not by guess:
    # TALL carries the Governor Amenities/Housing/Loyalty modifiers (Audience
    # Chamber), WIDE the Settler production and free Builder (Ancestral Hall).
    "gov_tall": "audience_chamber",
    "gov_wide": "ancestral_hall",
    "gov_conquest": "warlords_throne",
    "gov_citystates": "foreign_ministry",
    "gov_faith": "grand_masters_chapel",
    "gov_spies": "intelligence_agency",
    "gov_culture": "national_history_museum",
    "gov_science": "royal_society",
    "gov_military": "war_department",
    "museum_art": "art_museum",
    "museum_artifact": "archaeological_museum",
    # Walls and power plants are named for their era's fortification and fuel.
    "castle": "medieval_walls",
    "star_fort": "renaissance_walls",
    "fossil_fuel_power_plant": "oil_power_plant",  # Electricity, 360
    "power_plant": "nuclear_power_plant",  # Nuclear Fission, 480
    "theater": "theater_square",
    "government": "government_plaza",
    "water_entertainment_complex": "water_park",
    "water_street_carnival": "copacabana",
    "beach_resort": "seaside_resort",
    "mountain_road": "qhapaq_nan",
    "pyramid": "nubian_pyramid",
    # Rows that were reported "Only in CIVVIS" — i.e. compared against nothing.
    "byzantine_tagma": "tagma",
    "rembrandt_van_rijn": "rembrandt",
    "defender_of_faith": "defender_of_the_faith",
    # District projects ship as ENHANCE_DISTRICT_<district>; the space-race and
    # laser projects are named for the launch rather than the payload.
    "enhance_district_campus": "campus_research_grants",
    "enhance_district_commercial_hub": "commercial_hub_investment",
    "enhance_district_encampment": "encampment_training",
    "enhance_district_harbor": "harbor_shipping",
    "enhance_district_holy_site": "holy_site_prayers",
    "enhance_district_industrial_zone": "industrial_zone_logistics",
    "enhance_district_theater": "theater_square_festival",
    # A Water Park runs the same project under a row of its own.
    "water_bread_and_circuses": "bread_and_circuses",
    "water_carnival": "carnival",
    "launch_exoplanet_expedition": "exoplanet_expedition",
    "launch_mars_base": "launch_mars_colony",
    "orbital_laser": "lagrange_laser_station",
    "terrestrial_laser": "terrestrial_laser_station",
}


def slug(game_type: str, prefix: str) -> str:
    name = game_type[len(prefix):].lower() if game_type.startswith(prefix) else game_type.lower()
    return ALIASES.get(name, name)


def number(raw: str | None, default=0):
    if raw is None:
        return default
    try:
        return int(raw)
    except ValueError:
        try:
            return float(raw)
        except ValueError:
            return default


def truthy(raw: str | None, default=False) -> bool:
    return default if raw is None else raw.strip().lower() in ("true", "1")


def buildings_needed(database: Database) -> dict[str, str]:
    """The building a city needs for each unit that asks for one. A unique building
    counts as the one it replaces, and a wonder is left out."""
    unique = {row["CivUniqueBuildingType"] for row in database.rows("BuildingReplaces")}
    wonders = {
        row["BuildingType"] for row in database.rows("Buildings") if truthy(row.get("IsWonder"))
    }
    needed: dict[str, set[str]] = {}
    for row in database.rows("Unit_BuildingPrereqs"):
        if (building := row["PrereqBuilding"]) not in unique | wonders:
            name = slug(building, "BUILDING_")
            needed.setdefault(row["Unit"], set()).add(BUILDING_ALIASES.get(name, name))
    return {unit: " or ".join(sorted(names)) for unit, names in needed.items()}


def project_units(database: Database) -> dict[str, dict]:
    upgrades = {
        slug(row["Unit"], "UNIT_"): slug(row["UpgradeUnit"], "UNIT_")
        for row in database.rows("UnitUpgrades")
    }
    materials = {row["UnitType"]: row for row in database.rows("Units_XP2")}
    needed = buildings_needed(database)
    projected = {}
    for row in database.rows("Units"):
        # A `Units_XP2` row can name an amount for a unit that spends nothing
        # (the Catapult's 20, the Toa's 5): `StrategicResource` decides.
        resource = slug(row.get("StrategicResource") or "", "RESOURCE_")
        material = materials.get(row["UnitType"], {}) if resource else {}
        entry = {
            "major_civ_only": truthy(materials.get(row["UnitType"], {}).get("MajorCivOnly")),
            "requires_resource": resource,
            "resource_cost": number(material.get("ResourceCost")),
            "cost": number(row.get("Cost")),
            "maintenance": number(row.get("Maintenance")),
            "moves": number(row.get("BaseMoves")),
            "sight": number(row.get("BaseSightRange"), 2),
            "strength": number(row.get("Combat")),
            "ranged_strength": number(row.get("RangedCombat")),
            "bombard_strength": number(row.get("Bombard")),
            "anti_air_strength": number(row.get("AntiAirCombat")),
            "range": number(row.get("Range")),
            # One CIVVIS field covers four game columns: builders spend build
            # charges, religious units spend spread charges, gurus spend heal
            # charges, Naturalists and Mounties park charges. They are never
            # combined on one unit.
            "charges": max(
                number(row.get("BuildCharges")),
                number(row.get("SpreadCharges")),
                number(row.get("ReligiousHealCharges")),
                number(row.get("ParkCharges")),
            ),
            "zone_of_control": truthy(row.get("ZoneOfControl")),
            "wmd_capable": truthy(row.get("WMDCapable")),
            # Theological combat: the strength an Apostle brings to it, and the
            # share of rival pressure the unit strips when it acts. CIVVIS
            # spends the Inquisitor's through Remove Heresy rather than Spread,
            # so its 75 shows up as pressure retained at a quarter.
            "religious_strength": number(row.get("ReligiousStrength")),
            # There is no spread-strength column: RELIGION_SPREAD_STRENGTH_
            # MULTIPLIER is 200, so a unit spreads at twice its Religious
            # Strength. CIVVIS stores the product, which is why an Apostle
            # carries 110 and 220.
            "religious_spread": number(row.get("ReligiousStrength")) * 2,
            # UnitUpgrades is a separate table; MandatoryObsoleteTech is the
            # column that closes a unit's production menu for good.
            "upgrade_to": upgrades.get(slug(row["UnitType"], "UNIT_")),
            "requires_building": needed.get(row["UnitType"]),
            "obsolete_tech": (
                slug(row["MandatoryObsoleteTech"], "TECH_")
                if row.get("MandatoryObsoleteTech")
                else None
            ),
            "cost_per_copy": (
                number(row.get("CostProgressionParam1"))
                if row.get("CostProgressionModel") == "COST_PROGRESSION_PREVIOUS_COPIES"
                else 0
            ),
            "cost_progression_max_pct": (
                number(row.get("CostProgressionParam1"))
                if row.get("CostProgressionModel") == "COST_PROGRESSION_GAME_PROGRESS"
                else 0
            ),
        }
        # Religious units carry neither column: a building opens them.
        if row.get("PrereqTech"):
            entry["tech"] = slug(row["PrereqTech"], "TECH_")
        if row.get("PrereqCivic"):
            entry["civic"] = slug(row["PrereqCivic"], "CIVIC_")
        # Upkeep may be paid in a resource the unit does not cost to train.
        upkeep = materials.get(row["UnitType"], {}).get("ResourceMaintenanceAmount")
        entry["resource_maintenance"] = number(upkeep)
        projected[slug(row["UnitType"], "UNIT_")] = entry
    return projected


def plunder(row: dict) -> list:
    """What a raider is paid for pillaging this row: [yield, amount], or [] for nothing."""
    kind = slug(row.get("PlunderType") or "", "PLUNDER_")
    if kind in ("", "none", "no_plunder"):
        return []
    return [kind, number(row.get("PlunderAmount"))]


# `Improvement_Tourism.TourismSource` -> the effect that pays it in improvements.json.
TOURISM_EFFECTS = {
    "appeal": "appeal_tourism",
    "gold": "gold_tourism",
    "faith": "faith_tourism_after_flight",
    "food": "food_tourism_after_flight",
}


def ours_plunder(entry: dict) -> list:
    kind = entry.get("plunder_type") or "none"
    return [] if kind == "none" else [kind, entry.get("plunder_amount", 0)]


# `Technologies_XP2` / `Civics_XP2` in the compiled cache carry 74 and 66 rows,
# and *every* row has both RandomPrereqs and HiddenUntilPrereqComplete set to 1,
# spread evenly across all nine eras (8 technologies per era). Civilization VI
# randomizes the Future era and nothing else — an Ancient tree that shuffled
# Archery behind Astrology would be a different game. So the column cannot mean
# per-entry randomization here; the cache appears to store a default for every
# row the expansion touched. Read it for the Future era only, which is both what
# the game does and what the engine implements.
FUTURE_ERA = "ERA_FUTURE"


def project_techs(database: Database) -> dict[str, dict]:
    prereqs: dict[str, set[str]] = {}
    for row in database.rows("TechnologyPrereqs"):
        prereqs.setdefault(slug(row["Technology"], "TECH_"), set()).add(
            slug(row["PrereqTech"], "TECH_")
        )
    future = {
        slug(row["TechnologyType"], "TECH_")
        for row in database.rows("Technologies")
        if row.get("EraType") == FUTURE_ERA
    }
    randomized = {
        slug(row["TechnologyType"], "TECH_")
        for row in database.rows("Technologies_XP2")
        if truthy(row.get("RandomPrereqs"))
    } & future
    random_costs: dict[str, list] = {}
    for row in database.rows("TechnologyRandomCosts"):
        random_costs.setdefault(slug(row["TechnologyType"], "TECH_"), []).append(
            number(row.get("Cost"))
        )
    projected = {}
    for row in database.rows("Technologies"):
        name = slug(row["TechnologyType"], "TECH_")
        era = row.get("EraType")
        projected[name] = {
            "cost": number(row.get("Cost")),
            "era": ERAS.index(era) if era in ERAS else -1,
            # See the civics projection below: a randomized entry has no
            # static prerequisite set to compare.
            "requires": set() if name in randomized else prereqs.get(name, set()),
            "random_prereqs": name in randomized,
            "random_costs": sorted(random_costs.get(name, [])) if name in future else [],
            "barbarian_free": truthy(row.get("BarbarianFree")),
        }
    return projected


def project_civics(database: Database) -> dict[str, dict]:
    prereqs: dict[str, set[str]] = {}
    for row in database.rows("CivicPrereqs"):
        prereqs.setdefault(slug(row["Civic"], "CIVIC_"), set()).add(
            slug(row["PrereqCivic"], "CIVIC_")
        )
    future = {
        slug(row["CivicType"], "CIVIC_")
        for row in database.rows("Civics")
        if row.get("EraType") == FUTURE_ERA
    }
    randomized = {
        slug(row["CivicType"], "CIVIC_")
        for row in database.rows("Civics_XP2")
        if truthy(row.get("RandomPrereqs"))
    } & future
    random_costs: dict[str, list] = {}
    for row in database.rows("CivicRandomCosts"):
        random_costs.setdefault(slug(row["CivicType"], "CIVIC_"), []).append(
            number(row.get("Cost"))
        )
    projected = {}
    for row in database.rows("Civics"):
        name = slug(row["CivicType"], "CIVIC_")
        era = row.get("EraType")
        projected[name] = {
            "cost": number(row.get("Cost")),
            "era": ERAS.index(era) if era in ERAS else -1,
            # A randomized entry has no static prerequisite set to compare:
            # the shipped rows are the seed the game shuffles, and the engine
            # deliberately stores none. Comparing them would push static
            # prereqs onto a civic whose whole point is that they move.
            "requires": set() if name in randomized else prereqs.get(name, set()),
            "random_prereqs": name in randomized,
            "random_costs": sorted(random_costs.get(name, [])) if name in future else [],
        }
    return projected


YIELDS = {
    "YIELD_FOOD": "food",
    "YIELD_PRODUCTION": "production",
    "YIELD_GOLD": "gold",
    "YIELD_SCIENCE": "science",
    "YIELD_CULTURE": "culture",
    "YIELD_FAITH": "faith",
}

# CIVVIS names a handful of terrain-layer entries differently from the game's
# type constants. Naming, not rules.
TERRAIN_ALIASES = {"grass": "grassland"}
DISTRICT_ALIASES = {
    "theater": "theater_square",
    "government": "government_plaza",
    "water_entertainment_complex": "water_park",
}
FEATURE_ALIASES = {
    "floodplains_grassland": "grassland_floodplains",
    "floodplains_plains": "plains_floodplains",
    "barrier_reef": "great_barrier_reef",
    "everest": "mount_everest",
    "forest": "forest",
    # Five more Natural Wonders whose shipped name is not their display name.
    # Without these the Features audit compared *nothing* for them, which is
    # exactly the blind spot the wonder and unique-unit aliases above exist to
    # close — and it hid wrong yields on all five until they were found by hand.
    "cliffs_dover": "cliffs_of_dover",
    "galapagos": "galapagos_islands",
    "ikkil": "ik_kil",
    "chocolatehills": "chocolate_hills",
    "devilstower": "mato_tipila",
    # And four more of the same kind, from the packs that complete the roster.
    "lysefjorden": "lysefjord",
    "roraima": "mount_roraima",
    "tsingy": "tsingy_de_bemaraha",
    "whitedesert": "sahara_el_beyda",
}


def yield_map(database: Database, table: str, key_column: str, prefix: str, aliases=None) -> dict[str, dict]:
    """``*_YieldChanges`` rows folded into {entry: {yield: amount}}."""
    folded: dict[str, dict] = {}
    for row in database.rows(table):
        yield_type = YIELDS.get(row.get("YieldType"))
        if yield_type is None:
            continue
        name = slug(row[key_column], prefix)
        if aliases:
            name = aliases.get(name, name)
        amount = number(row.get("YieldChange"))
        if amount:
            folded.setdefault(name, {})[yield_type] = amount
    return folded


def terrain_base(game_terrain: str) -> tuple[str, str]:
    """Split TERRAIN_GRASS_HILLS into (grassland, hills)."""
    name = slug(game_terrain, "TERRAIN_")
    for form in ("hills", "mountain"):
        if name.endswith("_" + form):
            base = name[: -len(form) - 1]
            return TERRAIN_ALIASES.get(base, base), form
    return TERRAIN_ALIASES.get(name, name), "flat"


def project_terrains(database: Database) -> dict[str, dict]:
    yields = yield_map(database, "Terrain_YieldChanges", "TerrainType", "TERRAIN_")
    projected: dict[str, dict] = {}
    hills: dict[str, dict] = {}
    for row in database.rows("Terrains"):
        base, form = terrain_base(row["TerrainType"])
        entry = {
            "yields": yields.get(slug(row["TerrainType"], "TERRAIN_"), {}),
            "water": truthy(row.get("Water")),
            "passable": not truthy(row.get("Impassable")),
            "move_cost": number(row.get("MovementCost"), 1),
            "defense": number(row.get("DefenseModifier")),
        }
        if form == "flat":
            projected[base] = entry
        elif form == "hills":
            hills[base] = entry
        elif form == "mountain":
            # CIVVIS models one impassable mountain terrain; the game ships a
            # variant per base terrain. All of them must agree for the single
            # entry to be faithful.
            merged = projected.setdefault(
                "mountain", {"yields": {}, "water": False, "passable": True, "defense": 0}
            )
            merged["passable"] = merged["passable"] and entry["passable"]
            merged["yields"] = merged["yields"] or entry["yields"]
    # CIVVIS stores hills as a tile flag with one engine-wide rule set. The
    # synthetic ``hills`` entry checks that rule against every game variant:
    # each must add the same yields on top of its base terrain.
    if hills:
        deltas = set()
        for base, entry in hills.items():
            flat = projected.get(base, {"yields": {}})
            delta = {
                yield_type: amount - flat["yields"].get(yield_type, 0)
                for yield_type, amount in entry["yields"].items()
                if amount != flat["yields"].get(yield_type, 0)
            }
            deltas.add(
                (
                    tuple(sorted(delta.items())),
                    entry["move_cost"],
                    entry["defense"],
                )
            )
        if len(deltas) == 1:
            ((delta, move_cost, defense),) = deltas
            projected["hills"] = {
                "yield_delta": dict(delta),
                "move_cost": move_cost,
                "defense": defense,
            }
    # Lakes are coast-terrain plots flagged as lakes; CIVVIS spells the flag
    # as its own terrain. Same rules row either way.
    if "coast" in projected:
        projected["lake"] = dict(projected["coast"])
    return projected


def project_features(database: Database) -> dict[str, dict]:
    yields = yield_map(
        database, "Feature_YieldChanges", "FeatureType", "FEATURE_", FEATURE_ALIASES
    )
    adjacent = yield_map(
        database, "Feature_AdjacentYields", "FeatureType", "FEATURE_", FEATURE_ALIASES
    )
    # `Features_XP2.Volcano` is the shipped roster of cones that can go active
    # and erupt, and it is four features wide: the generic Volcano plus the
    # three volcanic Natural Wonders. Reading the feature name instead left
    # Vesuvius, Kilimanjaro and Eyjafjallajokull permanently dormant.
    volcanoes = {
        FEATURE_ALIASES.get(
            slug(row["FeatureType"], "FEATURE_"), slug(row["FeatureType"], "FEATURE_")
        )
        for row in database.rows("Features_XP2")
        if truthy(row.get("Volcano"))
    }
    # A district or a wonder goes over a feature that is `Removable`, and over
    # the few that `Features_XP2` lets stay underneath. Nothing else is built on.
    stays_under = {
        FEATURE_ALIASES.get(
            slug(row["FeatureType"], "FEATURE_"), slug(row["FeatureType"], "FEATURE_")
        )
        for row in database.rows("Features_XP2")
        if truthy(row.get("ValidDistrictPlacement"))
    }
    chops: dict[str, dict] = {}
    for row in database.rows("Feature_Removes"):
        yield_type = slug(row["YieldType"], "YIELD_")
        chops.setdefault(slug(row["FeatureType"], "FEATURE_"), {})[yield_type] = number(
            row.get("Yield")
        )
    projected = {}
    for row in database.rows("Features"):
        name = slug(row["FeatureType"], "FEATURE_")
        name = FEATURE_ALIASES.get(name, name)
        entry = {
            "yields": yields.get(name, {}),
            "move_cost": number(row.get("MovementChange")),
            "impassable": truthy(row.get("Impassable")),
            "natural_wonder": truthy(row.get("NaturalWonder")),
            "volcano": name in volcanoes,
            "stays_under_districts": name in stays_under,
            "blocks_district": name not in stays_under
            and not any(
                truthy(row.get(column))
                for column in ("Removable", "Impassable", "NaturalWonder")
            ),
            "defense": number(row.get("DefenseModifier")),
            "sight_through": number(row.get("SightThroughModifier")),
            "chop": chops.get(name, {}),
        }
        if adjacent.get(name):
            entry["adjacent_yields"] = adjacent[name]
        projected[name] = entry
    return projected


RESOURCE_CLASSES = {
    "RESOURCECLASS_BONUS": "bonus",
    "RESOURCECLASS_LUXURY": "luxury",
    "RESOURCECLASS_STRATEGIC": "strategic",
    "RESOURCECLASS_ARTIFACT": "artifact",
}


LAND_BASES = {"desert", "grassland", "plains", "snow", "tundra"}


def collapse_terrains(rows) -> tuple[set, bool, bool, bool]:
    """Valid-terrain rows folded to CIVVIS base names.

    Returns (bases, any_flat_land, any_hills, any_mountain): the game encodes
    "hills only" and "flat only" by which variant rows exist, CIVVIS by
    boolean flags next to a base-terrain list.
    """
    bases, flat_land, hills, mountain = set(), False, False, False
    for game_terrain in rows:
        base, form = terrain_base(game_terrain)
        if form == "mountain":
            # CIVVIS spells every mountain variant as the one impassable
            # ``mountain`` terrain (Mountain Tunnels, Ski Resorts).
            bases.add("mountain")
            mountain = True
            continue
        bases.add(base)
        if form == "hills":
            hills = True
        elif base not in ("coast", "ocean", "lake"):
            flat_land = True
    return bases, flat_land, hills, mountain


def flat_only_terrains(rows) -> set:
    """The base terrains without a Hills row, where another base has one."""
    forms: dict[str, set] = {}
    for game_terrain in rows:
        base, form = terrain_base(game_terrain)
        forms.setdefault(base, set()).add(form)
    if not any("hills" in found for found in forms.values()):
        return set()
    return {base for base, found in forms.items() if "hills" not in found}


def project_resources(database: Database) -> dict[str, dict]:
    yields = yield_map(database, "Resource_YieldChanges", "ResourceType", "RESOURCE_")
    terrains: dict[str, list] = {}
    for row in database.rows("Resource_ValidTerrains"):
        terrains.setdefault(slug(row["ResourceType"], "RESOURCE_"), []).append(
            row["TerrainType"]
        )
    features: dict[str, set] = {}
    for row in database.rows("Resource_ValidFeatures"):
        name = slug(row["FeatureType"], "FEATURE_")
        features.setdefault(slug(row["ResourceType"], "RESOURCE_"), set()).add(
            FEATURE_ALIASES.get(name, name)
        )
    # A resource's improvement, preferring the land improvement when a sea
    # counterpart also accepts it (Oil: Oil Wells on land, Oil Rigs at sea —
    # CIVVIS keys the resource on the land build and lets the improvement's
    # own resource list cover the water case).
    sea_improvements = {
        slug(row["ImprovementType"], "IMPROVEMENT_")
        for row in database.rows("Improvements")
        if truthy(row.get("Coast")) or row.get("Domain") == "DOMAIN_SEA"
    }
    # Game-mode improvements are not a resource's improvement. The Industry
    # and Corporation of Monopolies & Corporations sit on top of a luxury that
    # is already improved, and they are land builds, so the land-over-sea rule
    # above would otherwise report them as the improvement for every marine
    # luxury: Pearls, Turtles and Whales are worked by Fishing Boats.
    # `Improvements_MODE` names them, so this stays data-driven.
    mode_improvements = {
        slug(row["ImprovementType"], "IMPROVEMENT_")
        for row in database.rows("Improvements_MODE")
    }
    improvements: dict[str, str] = {}
    for row in database.rows("Improvement_ValidResources"):
        name = slug(row["ResourceType"], "RESOURCE_")
        improvement = slug(row["ImprovementType"], "IMPROVEMENT_")
        if improvement in mode_improvements:
            continue
        current = improvements.get(name)
        if current is None or (current in sea_improvements and improvement not in sea_improvements):
            improvements[name] = improvement
    harvests: dict[str, dict] = {}
    for row in database.rows("Resource_Harvests"):
        entry = {
            "yield": slug(row["YieldType"], "YIELD_"),
            "amount": number(row.get("Amount")),
        }
        if row.get("PrereqTech"):
            entry["tech"] = slug(row["PrereqTech"], "TECH_")
        harvests[slug(row["ResourceType"], "RESOURCE_")] = entry
    civvis_features = set(load_ours("features"))
    projected = {}
    for row in database.rows("Resources"):
        name = slug(row["ResourceType"], "RESOURCE_")
        bases, flat_land, hills, _ = collapse_terrains(terrains.get(name, []))
        entry = {
            "class": RESOURCE_CLASSES.get(row.get("ResourceClassType"), "?"),
            "frequency": number(row.get("Frequency")),
            "sea_frequency": number(row.get("SeaFrequency")),
            "yields": yields.get(name, {}),
            "terrain": bases,
            # Some(true): hills-only spawns (Sheep); Some(false): flat-only
            # (grains); None: either form, or a sea/feature-placed resource.
            "hills": True if hills and not flat_land else (False if flat_land and not hills else None),
            # Placement on features CIVVIS does not model at all (volcanic
            # soil) is tracked by the Features table's missing-entry count,
            # not as noise on every resource.
            "feature": features.get(name, set()) & civvis_features,
        }
        if entry["class"] == "artifact":
            entry["hills"] = None  # dig sites spawn where history happened
        entry["harvest"] = harvests.get(name)
        if row.get("PrereqTech"):
            entry["tech"] = slug(row["PrereqTech"], "TECH_")
        if row.get("PrereqCivic"):
            entry["civic"] = slug(row["PrereqCivic"], "CIVIC_")
        if name in improvements:
            entry["improvement"] = improvements[name]
        projected[name] = entry
    return projected


def project_improvements(database: Database) -> dict[str, dict]:
    yields = yield_map(database, "Improvement_YieldChanges", "ImprovementType", "IMPROVEMENT_")
    terrains: dict[str, list] = {}
    gated: dict[str, set] = {}
    for row in database.rows("Improvement_ValidTerrains"):
        name = slug(row["ImprovementType"], "IMPROVEMENT_")
        if row.get("PrereqCivic") or row.get("PrereqTech"):
            # Conditional rows (farms on Hills with Civil Engineering) are a
            # separate rule; the base terrain set is what is always legal.
            gated.setdefault(name, set()).add(terrain_base(row["TerrainType"])[0])
            continue
        terrains.setdefault(name, []).append(row["TerrainType"])
    features: dict[str, set] = {}
    for row in database.rows("Improvement_ValidFeatures"):
        feature = slug(row["FeatureType"], "FEATURE_")
        features.setdefault(slug(row["ImprovementType"], "IMPROVEMENT_"), set()).add(
            FEATURE_ALIASES.get(feature, feature)
        )
    resources: dict[str, set] = {}
    for row in database.rows("Improvement_ValidResources"):
        resources.setdefault(slug(row["ImprovementType"], "IMPROVEMENT_"), set()).add(
            slug(row["ResourceType"], "RESOURCE_")
        )
    builder_built: set[str] = set()
    for row in database.rows("Improvement_ValidBuildUnits"):
        if row.get("UnitType") == "UNIT_BUILDER":
            builder_built.add(slug(row["ImprovementType"], "IMPROVEMENT_"))
    built_from_beside, disaster_resistant = (
        {
            slug(row["ImprovementType"], "IMPROVEMENT_")
            for row in database.rows("Improvements_XP2")
            if truthy(row.get(column))
        }
        for column in ("BuildOnAdjacentPlot", "DisasterResistant")
    )
    civvis_features = set(load_ours("features"))
    projected = {}
    # Culture is every other improvement's source, and CIVVIS pays it for any
    # Culture an improvement adds, so only the three that differ are compared.
    tourism = {
        slug(row["ImprovementType"], "IMPROVEMENT_"): slug(row["TourismSource"], "TOURISMSOURCE_")
        for row in database.rows("Improvement_Tourism")
    }
    for row in database.rows("Improvements"):
        name = slug(row["ImprovementType"], "IMPROVEMENT_")
        bases, flat_land, hills, mountain = collapse_terrains(terrains.get(name, []))
        valid_features = features.get(name, set()) & civvis_features
        hills_only = hills and not flat_land
        has_resources = bool(resources.get(name))
        has_features = bool(valid_features)
        hills_or_resource_or_feature = (
            hills_only and has_resources and has_features
        )
        hills_or_resource = hills_only and has_resources and not has_features
        hills_or_feature = hills_only and has_features and not has_resources
        entry = {
            "yields": yields.get(name, {}),
            # The game column counts half-Housing steps: Farms carry 1 for
            # their +0.5, Seasteads 4 for their +2.
            "plunder": plunder(row),
            "tourism_from": tourism.get(name, "").removeprefix("culture"),
            "min_appeal": number(row.get("MinimumAppeal"), -100),
            "housing": number(row.get("Housing")),
            "terrain": bases,
            "feature": valid_features,
            "resources": resources.get(name, set()),
            "builder_buildable": name in builder_built,
            "can_build_outside_territory": truthy(row.get("CanBuildOutsideTerritory")),
            "build_on_adjacent_plot": name in built_from_beside,
            "disaster_resistant": name in disaster_resistant,
            "requires_flat": flat_land and not hills and not mountain,
            # Outback Stations take the Hills of a Desert only.
            "flat_terrain": flat_only_terrains(terrains.get(name, [])),
            "requires_hills": hills_only and not has_resources and not has_features,
            "hills_or_resource": hills_or_resource,
            # Valid resources and features are independent alternative hosts.
            # Mine accepts Hills, its resource rows, or Volcanic Soil.
            "hills_or_resource_or_feature": hills_or_resource_or_feature,
            "hills_or_feature": hills_or_feature,
        }
        if row.get("PrereqTech"):
            entry["tech"] = slug(row["PrereqTech"], "TECH_")
        if row.get("PrereqCivic"):
            entry["civic"] = slug(row["PrereqCivic"], "CIVIC_")
        projected[name] = entry
    return projected


def project_improvement_upgrades(database: Database) -> dict[str, dict]:
    """Tech- and civic-gated improvement yields, keyed the way CIVVIS keys them.

    ``data/tree_effects.json`` records these as ``<improvement>_<yield>`` grants
    hung off the unlocking node, so the projection reshapes the game's rows into
    the same ``node -> {effect: amount}`` form.
    """
    projected: dict[str, dict] = {}
    for row in database.rows("Improvement_BonusYieldChanges"):
        node = row.get("PrereqTech") or row.get("PrereqCivic")
        if not node:
            continue
        node = slug(node, "TECH_" if row.get("PrereqTech") else "CIVIC_")
        improvement = slug(row["ImprovementType"], "IMPROVEMENT_")
        yield_name = slug(row["YieldType"], "YIELD_")
        effect = f"{improvement}_{yield_name}"
        amount = number(row.get("BonusYieldChange"))
        # An expansion restating a grant supersedes the base row rather than
        # stacking on top of it, so the larger value is the shipped one.
        entry = projected.setdefault(node, {})
        entry[effect] = max(entry.get(effect, 0), amount)
    return projected


BUILDING_ALIASES = {
    "museum_art": "art_museum",
    "museum_artifact": "archaeological_museum",
    # Gathering Storm added Coal and Oil ("fossil fuel") plants and reused
    # the vanilla type for the Nuclear Power Plant.
    "fossil_fuel_power_plant": "oil_power_plant",
    "power_plant": "nuclear_power_plant",
}


# Eureka/Inspiration triggers: the game's BoostClass rows spelled in the
# trigger vocabulary CIVVIS' engine evaluates (game/boosts.rs boost_met).
def boost_spec(row) -> dict | None:
    def named(game_type, prefix, aliases=None):
        entry = slug(game_type, prefix)
        return (aliases or {}).get(entry, entry)

    cls = (row.get("BoostClass") or "").replace("BOOST_TRIGGER_", "")
    n = number(row.get("NumItems"), 1)
    simple = {
        "DISCOVER_CONTINENT": "discover_continent",
        "CLEAR_CAMP": "camps",
        "CREATE_PANTHEON": "pantheon",
        "RECEIVE_DOW": "received_dow",
        "FOUND_RELIGION": "religion",
        "HAVE_AN_ALLIANCE": "alliances",
        "DOW_CASUS_BELLI": "casus_belli",
        "AIRBASE_FOREIGN_CONTINENT": "airbase_foreign_continent",
        "SETTLE_COAST": "coastal_city",
        "FIND_NATURAL_WONDER": "natural_wonder",
        "MEET_CIV": "met_civ",
        "CREATED_NATIONAL_PARK": "national_park",
        "ARTIFACT_EXTRACTED": "artifacts",
    }
    counted = {
        "HAVE_X_UNIQUE_SPECIALTY_DISTRICTS": "specialty_districts",
        "CITY_POPULATION": "pop",
        "EMPIRE_POPULATION": "total_pop",
        "MAINTAIN_X_TRADE_ROUTES": "trade_routes",
        "HAVE_WONDER_PAST_X_ERA": "wonder_era",
        "NUM_IMPROVED_TILES": "improvements",
        "MEET_X_CITY_STATES": "met_city_states",
        "HAVE_X_WONDERS": "wonders",
        "HAVE_X_LAND_UNITS": "land_units",
        "LAND_UNIT_LEVEL": "land_unit_level",
        "HAVE_ALLIANCE_LEVEL_X": "alliance_level",
        "HAVE_X_CITIES_FOLLOWING_YOUR_RELIGION": "religion_cities",
        "HAVE_X_GREAT_PEOPLE": "great_people",
        "HAVE_X_CORPS": "corps",
        "HAVE_X_ARMIES": "armies",
        "HAVE_X_THEMED_BUILDINGS": "themed_buildings",
        "NUM_BARBS_KILLED": "barbs_killed",
    }
    if cls == "NONE_LATE_GAME_CRITICAL_TECH":
        return None  # boostable only through espionage, never a trigger
    if cls in simple:
        return {"trigger": simple[cls]}
    if cls in counted:
        return {"trigger": counted[cls], "count": n}
    if cls == "HAVE_X_BUILDINGS":
        # BBG Base/base.sql changes Steel's trigger but leaves the zero
        # from the stock unit-and-mine requirement in NumItems. The new
        # LOC_BOOST_TRIGGER_STEEL asks for one set of Renaissance Walls.
        if (n == 0 and row.get("TechnologyType") == "TECH_STEEL"
                and row.get("BuildingType") == "BUILDING_STAR_FORT"):
            n = 1
        return {
            "trigger": f"building:{named(row['BuildingType'], 'BUILDING_', BUILDING_ALIASES)}",
            "count": n,
        }
    if cls == "CONSTRUCT_BUILDING":
        return {"trigger": f"building:{named(row['BuildingType'], 'BUILDING_', BUILDING_ALIASES)}"}
    if cls == "OWN_X_UNITS_OF_TYPE":
        return {"trigger": f"units_of:{named(row['Unit1Type'], 'UNIT_')}", "count": n}
    if cls == "HAVE_X_IMPROVEMENTS":
        key = "improvement_on_resource" if truthy(row.get("RequiresResource")) else "improvement"
        return {"trigger": f"{key}:{named(row['ImprovementType'], 'IMPROVEMENT_')}", "count": n}
    if cls == "HAVE_X_DISTRICTS":
        return {
            "trigger": f"district:{named(row['DistrictType'], 'DISTRICT_', DISTRICT_ALIASES)}",
            "count": n,
        }
    if cls == "RESEARCH_TECH":
        return {"trigger": f"tech:{named(row['BoostingTechType'], 'TECH_')}"}
    if cls == "CULTURVATE_CIVIC":
        return {"trigger": f"civic:{named(row['BoostingCivicType'], 'CIVIC_')}"}
    if cls == "KILL_WITH":
        return {"trigger": f"kill_with:{named(row['Unit1Type'], 'UNIT_')}"}
    if cls == "KILL_SPECIFIC_UNIT":
        return {"trigger": f"kill_kind:{named(row['Unit1Type'], 'UNIT_')}"}
    if cls == "IMPROVE_SPECIFIC_RESOURCE":
        return {"trigger": f"improve_resource:{named(row['ResourceType'], 'RESOURCE_')}"}
    if cls == "TRAIN_UNIT":
        unit = slug(row["Unit1Type"], "UNIT_")
        if unit.startswith("great_"):
            return {"trigger": f"great_person_of:{unit[len('great_'):]}"}
        return {"trigger": f"trained:{unit}"}
    if cls == "HAVE_GOVERNMENT_TIER":
        # The library compares the government's tier and never reads NumItems.
        return {"trigger": "government_tier", "count": int(row["GovernmentTierType"][len("Tier"):])}
    if cls == "DISTRICT_APPEAL_LEVEL_MINIMUM_X":
        return {
            "trigger": f"district_appeal:{named(row['DistrictType'], 'DISTRICT_', DISTRICT_ALIASES)}",
            "count": n,
        }
    if cls == "HAVE_BUILDING_MOUNTAIN":
        return {
            "trigger": "building_near_mountain:"
            + named(row["BuildingType"], "BUILDING_", BUILDING_ALIASES)
        }
    if cls == "HAVE_UNIT_AND_IMPROVEMENT":
        return {
            "trigger": f"unit_and_improve:{named(row['Unit1Type'], 'UNIT_')}"
            f":{named(row['ResourceType'], 'RESOURCE_')}"
        }
    return {"trigger": f"?{cls.lower()}"}


def project_boosts(database: Database) -> dict[str, dict]:
    projected = {}
    for row in database.rows("Boosts"):
        node = slug(
            row.get("TechnologyType") or row.get("CivicType"),
            "TECH_" if row.get("TechnologyType") else "CIVIC_",
        )
        spec = boost_spec(row)
        if spec is None:
            continue
        entry = {"trigger": spec["trigger"], "count": spec.get("count", 1)}
        percent = number(row.get("Boost"), 40)
        if percent != 40:
            entry["percent"] = percent
        projected[node] = entry
    return projected


def ours_boosts() -> dict[str, dict]:
    out = {}
    for name in ("techs", "civics"):
        for node, entry in load_ours(name).items():
            boost = entry.get("boost")
            if boost:
                row = {"trigger": boost.get("trigger", "?"), "count": boost.get("count", 1)}
                if boost.get("percent"):
                    row["percent"] = boost["percent"]
                out[node] = row
    return out


def project_goody_huts(database: Database) -> dict[str, dict]:
    """Tribal village rewards: weights, turn gates, city gates and amounts.

    The reward amounts live in each subtype's modifier arguments; ``Amount``
    (or the governor title's ``Delta``) is the number CIVVIS stores in its
    reward map. Weight-0 rows are rewards the shipped game has disabled.
    """
    arguments: dict[tuple, str] = {}
    for row in database.rows("ModifierArguments"):
        arguments[(row.get("ModifierId"), row.get("Name"))] = row.get("Value")
    projected = {}
    for row in database.rows("GoodyHutSubTypes"):
        weight = number(row.get("Weight"))
        if weight <= 0:
            continue
        category = slug(row.get("GoodyHut", ""), "GOODYHUT_")
        subtype = slug(row["SubTypeGoodyHut"], "GOODYHUT_")
        modifier = row.get("ModifierID")
        amount = number(
            arguments.get((modifier, "Amount")) or arguments.get((modifier, "Delta")), 1
        )
        projected[f"{category}/{subtype}"] = {
            "weight": weight,
            "min_turn": number(row.get("Turn")),
            "requires_city": truthy(row.get("MinOneCity")),
            "amount": amount,
        }
    return projected


def ours_goody_huts() -> dict[str, dict]:
    out = {}
    for category, rewards in load_ours("goody_huts").items():
        for subtype, spec in rewards.items():
            out[f"{category}/{subtype}"] = {
                "weight": spec.get("weight", 0),
                "min_turn": spec.get("min_turn", 0),
                "requires_city": spec.get("requires_city", False),
                "amount": max(spec.get("reward", {}).values(), default=0),
            }
    return out


# Per-object-type great work values (game.rs city yields and
# great_work_tourism) against the modal shipped GreatWorks rows. CIVVIS
# counts works per kind, which is exact while each type's works share
# values - the audit's job is to notice if a patch ever splits them.
ENGINE_GREAT_WORKS = {
    "writing": {"culture": 2, "tourism": 2},
    "sculpture": {"culture": 3, "tourism": 2},
    "portrait": {"culture": 3, "tourism": 2},
    "landscape": {"culture": 3, "tourism": 2},
    "religious": {"culture": 3, "tourism": 2},
    "artifact": {"culture": 3, "tourism": 3},
    "music": {"culture": 4, "tourism": 4},
    "relic": {"faith": 4, "tourism": 8},
}


def project_great_works(database: Database) -> dict[str, dict]:
    """Modal per-type values across all shipped works of that type."""
    from collections import Counter, defaultdict

    kinds = {
        row["GreatWorkType"]: slug(row.get("GreatWorkObjectType", ""), "GREATWORKOBJECT_")
        for row in database.rows("GreatWorks")
    }
    yields: dict[str, Counter] = defaultdict(Counter)
    tourisms: dict[str, Counter] = defaultdict(Counter)
    for row in database.rows("GreatWork_YieldChanges"):
        kind = kinds.get(row["GreatWorkType"])
        if kind:
            yields[kind][(slug(row["YieldType"], "YIELD_"), number(row.get("YieldChange")))] += 1
    for work, kind in kinds.items():
        tourisms[kind][
            number(
                next(
                    (r.get("Tourism") for r in database.rows("GreatWorks") if r["GreatWorkType"] == work),
                    0,
                )
            )
        ] += 1
    projected = {}
    for kind in yields:
        (yield_type, amount), _ = yields[kind].most_common(1)[0]
        tourism, _ = tourisms[kind].most_common(1)[0]
        projected[kind] = {yield_type: amount, "tourism": tourism}
    return projected


# Global parameters the engine implements, next to the value its code uses.
# Each mirrors a specific site in src/ — change one side, change the other.
# The ones a rules mod may change are data, in data/parameters.json, and are
# read from there.
ENGINE_PARAMETERS = {
    "CITY_FOOD_CONSUMPTION_PER_POPULATION": 2,  # game.rs process_city
    "CITY_GROWTH_THRESHOLD": 15,  # game.rs growth_threshold
    "CITY_GROWTH_MULTIPLIER": 8,
    "CITY_GROWTH_EXPONENT": 1.5,
    "CITY_HOUSING_LEFT_25PCT_GROWTH": 0,  # game.rs housing_growth_mult
    "CITY_HOUSING_LEFT_50PCT_GROWTH": 1,
    "CITY_HOUSING_LEFT_ZERO_GROWTH": -4,
    "CITY_POPULATION_RIVER_LAKE": 5,  # fresh-water Housing
    "CITY_POPULATION_COAST": 3,
    "CITY_POPULATION_NO_WATER": 2,
    "CITY_POP_PER_AMENITY": 2,  # game.rs city_amenities_required
    "CITY_MIN_RANGE": 3,  # game.rs can_found_city (wdist < 4)
    "COMBAT_CORPS_STRENGTH_MODIFIER": 10,  # game.rs unit_formation_bonus
    "COMBAT_ARMY_STRENGTH_MODIFIER": 17,
    "COMBAT_AMPHIBIOUS_ATTACK_PENALTY": -10,  # attacks while embarked
    "COMBAT_RIVER_DEFENSE": 5,  # melee and encampment river crossings
    "EXPERIENCE_MAX_BARB_LEVEL": 2,  # award_unit_combat_xp
    "EXPERIENCE_BARB_SOFT_CAP": 1,
    "CULTURE_COST_FIRST_PLOT": 10,  # border growth: 10 + (6 * grown)^1.3
    "CULTURE_COST_LATER_PLOT_MULTIPLIER": 6,
    "CULTURE_COST_LATER_PLOT_EXPONENT": 1.3,
    "GOVERNMENT_BASE_ANARCHY_TURNS": 2,  # game.rs do_government / process_anarchy
    "DIPLOMACY_ALLIANCE_TIME_LIMIT": 30,  # game.rs STANDARD_DEAL_TURNS
    "DIPLOMACY_DENOUNCE_TIME_LIMIT": 30,  # game.rs process_diplomacy
    "DIPLOMACY_DENOUNCE_WAR_DELAY": 5,
    "DIPLOMACY_WAR_MIN_TURNS": 10,  # game.rs WAR_MIN_TURNS
    "TRADE_ROUTE_BASE_RANGE": 15,  # game.rs can_establish_trade_route
    "TRADE_ROUTE_TURN_DURATION_BASE": 20,  # game.rs trade_route_duration
    "BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY": 4,  # game.rs spawn_camp
    "BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP": 7,
    # A third of what the world wants is seated before turn one, and one camp a
    # turn after it until the world has them all.
    # BARBARIAN_CAMP_ODDS_OF_NEW_CAMP_SPAWNING (2) is shipped and not here: the
    # game added a camp on every one of the 466 logged turns that was short of
    # one, so the engine does not roll for it.
    "BARBARIAN_CAMP_FIRST_TURN_PERCENT_OF_TARGET_TO_ADD": 33,  # game/new_game.rs
    "BARBARIAN_TECH_PERCENT": 50,  # game/barbarians.rs barbarians_learn
    "BARBARIAN_NUM_RANDOM_UNIT_CHOICES": 3,
    # Verified against the engine during the 2026-07-26 tournament-rules sweep.
    # Each one is a value the engine reads today; pinning them here turns a
    # one-off audit into a standing gate, which is what the entries above are
    # for. Several were divergent when the sweep began and are named in the
    # commits that fixed them.
    "RELIGION_SPREAD_ADJACENT_CITY_DISTANCE": 10,  # game.rs process_pressure
    "RELIGION_SPREAD_ADJACENT_PER_TURN_PRESSURE": 1,
    "RELIGION_SPREAD_HOLY_SITE_PRESSURE_MULTIPLIER": 2,
    "RELIGION_SPREAD_HOLY_CITY_PRESSURE_MULTIPLIER": 4,
    "RELIGION_SPREAD_HOLY_CITY_PRESSURE_PER_POP": 200,  # game.rs do_found_religion
    "RELIGION_SPREAD_ATHEISM_PRESSURE_PER_POP": 50,  # starting_atheist_pressure
    "RELIGION_SPREAD_COMBAT_VICTORY": 250,  # religious_combat_pressure
    "RELIGION_SPREAD_RANGE_COMBAT_VICTORY": 6,
    "RELIGION_SPREAD_RANGE_UNIT_CAPTURE": 6,
    "RELIGION_PANTHEON_MIN_FAITH": 25,
    "TRADE_ROUTE_BASE_RANGE": 15,  # validate_trade_route_destination
    "TRADE_ROUTE_TURN_DURATION_BASE": 20,  # trade_route_duration
    "MOVEMENT_EMBARK_COST": 2,  # unit_step_cost, on top of the terrain cost
    "MOVEMENT_RIVER_COST": 2,
    "MOVEMENT_WHILE_EMBARKED_BASE": 2,  # unit_base_max_moves_at
    "UPGRADE_BASE_COST": 10,  # unit_upgrade_price: (10 + 2*(new - old)).max(15)
    "UPGRADE_MINIMUM_COST": 15,
    "PILLAGE_MOVEMENT_COST": 3,  # do_pillage, 1 with the promotion
    "PILLAGE_ADVANCED_MOVEMENT_COST": 1,
    # The two bankruptcy penalties start on different lines: an Amenity the
    # moment the balance goes negative, a unit only ten Gold later.
    "GOLD_NEGATIVE_BALANCE_AMENITY_LOSS_LINE": 0,  # settle_gold_budget
    "GOLD_NEGATIVE_BALANCE_SUBSEQUENT_AMENITY_LOSS": -10,
    "GOLD_NEGATIVE_BALANCE_DISBAND_UNIT_LINE": -10,
    "GOLD_NEGATIVE_BALANCE_SUBSEQUENT_DISBAND_UNIT": -10,
    "ESPIONAGE_FABRICATE_SCANDAL_BASE_ENVOYS_REMOVED": 2,  # apply_spy_mission_effect
    "ESPIONAGE_FABRICATE_SCANDAL_LEVEL_ENVOYS_REMOVED": 1,
    "ESPIONAGE_NEUTRALIZE_GOVERNOR_BASE_TURNS": 6,  # flat: no _LEVEL_ row ships
    "ESPIONAGE_FOMENT_UNREST_BASE_LOYALTY_CHANGE": -15,
    "ESPIONAGE_FOMENT_UNREST_LEVEL_LOYALTY_CHANGE": -5,
    "ARCHAEOLOGY_SITES_PER_CIV_LAND": 6,  # mapgen.rs place_artifact_quotas
    "ARCHAEOLOGY_SITES_PER_CIV_SEA": 2,
    "BARBARIAN_CAMP_MAX_PER_MAJOR_CIV": 3,  # barbarian_camp_target
    "UNIT_MAX_STR_REDUCTION_INSUFFICIENT_RESOURCES": 20,  # strategic_shortage_penalty
    # Favor income. The two zeros matter as much as the ones: Civ VI pays
    # nothing for a bare turn and nothing for a trade partner, so a term for
    # either would be invention.
    "WORLD_CONGRESS_SUZERAIN_FAVOR_PER_TURN": 1,  # process_diplomacy
    "INFLUENCE_TOKENS_MINIMUM_FOR_SUZERAIN": 3,  # game.rs suzerain_of_uncached
    # game.rs HealingLocation::rate and the naval branch of unit_heal_rate.
    "COMBAT_HEAL_LAND_FRIENDLY": 15,
    "COMBAT_HEAL_LAND_NEUTRAL": 10,
    "COMBAT_HEAL_LAND_ENEMY": 5,
    "COMBAT_HEAL_NAVAL_FRIENDLY": 20,
    "COMBAT_HEAL_NAVAL_NEUTRAL": 0,
    "COMBAT_HEAL_NAVAL_ENEMY": 0,
    "COMBAT_HEAL_CITY_GARRISON": 20,
    # game.rs tourism_multiplier, domestic_tourists and tourism_components.
    "RELIGION_SPREAD_STRENGTH_MULTIPLIER": 200,  # religious_spread is 2x strength
    "RELIGION_INITIAL_BELIEFS": 2,  # game.rs do_found_religion
    "TOURISM_OPEN_BORDERS_BONUS": 25,
    "TOURISM_TRADE_ROUTE_BONUS": 25,
    "TOURISM_DIFFERENT_RELIGION_REDUCTION": 50,
    "TOURISM_CULTURE_PER_CITIZEN": 100,  # one domestic tourist per 100 Culture
    "TOURISM_TOURISM_TO_MOVE_CITIZEN": 200,  # rules/parameters.rs
    "TOURISM_BASE_FROM_WONDER": 2,
    "TOURISM_FROM_HOLY_CITY": 8,
    "COMBAT_MINIMUM_DAMAGE": 1,
    "COMBAT_MAX_HIT_POINTS": 100,
    "COMBAT_POWER_SCALING": 0.04,
    "COMBAT_FLANKING_BONUS_MODIFIER": 2,  # game.rs flanking_bonus
    "COMBAT_SUPPORT_BONUS_MODIFIER": 2,  # game.rs support_bonus
    # game.rs city_take_damage: the multiplier each attack puts on walls.
    "COMBAT_DEFENSE_DAMAGE_PERCENT_MELEE": 15,
    "COMBAT_DEFENSE_DAMAGE_PERCENT_RANGED": 50,
    "COMBAT_DEFENSE_DAMAGE_PERCENT_BOMBARD": 100,
    "CITY_POPULATION_LOSS_TO_CONQUEST_PERCENTAGE": 0.25,  # capture keeps 75%
    "LOYALTY_AFTER_TRANSFERRED_BY_COMBAT": 50,  # game.rs capture_city
    "LOYALTY_MAXIMUM": 100,
    "LOYALTY_START": 100,
    "DISTRICT_POPULATION_REQUIRED_PER": 3,  # one specialty per three Population
    "WAR_WEARINESS_PER_UNIT_KILLED": 3,  # game/war_log.rs record_war_unit_loss
    "WAR_WEARINESS_PER_COMBAT_IN_ALLIED_LANDS": 1,  # accrue_combat_weariness
    "WAR_WEARINESS_PER_COMBAT_IN_FOREIGN_LANDS": 2,
    "WAR_WEARINESS_PER_WMD_LAUNCHED": 10,  # game.rs Action::WmdStrike
    "UNIT_CORPS_COST_MODIFIER": 1.5,  # game.rs base_item_cost
    "UNIT_ARMY_COST_MODIFIER": 2.0,
    "SCIENCE_VICTORY_POINTS_REQUIRED": 50,  # game.rs EXOPLANET_DESTINATION
    "GRIEVANCES_FOR_DENOUNCEMENT": 25,  # game.rs do_denounce
    # Held as a decay offset rather than an addition, which comes to the same
    # thing: game.rs occupation_modifier in the grievance decay loop.
    "GRIEVANCES_POSSESS_CAPITAL_PER_TURN": 3,
    "GRIEVANCES_POSSESS_NON_CAPITAL_PER_TURN": 1,
    "WORLD_CONGRESS_ALLIANCE_FAVOR_PER_TURN": 1,  # per alliance level
    "WORLD_CONGRESS_BASELINE_FAVOR_PER_TURN": 0,
    "WORLD_CONGRESS_TRADE_PARTNER_FAVOR_PER_TURN": 0,
    "CITY_POPULATION_AQUEDUCT_BOOST": 2,  # city_housing: +2, or up to a floor of 6
    "CITY_POPULATION_AQUEDUCT_MIN": 6,
    # Left unpinned while buying a plot was not a modelled action at all -
    # asserting the range would have read green on a rule nothing implemented.
    # #246 shipped BuyPlot, and plot_purchase_cost refuses anything past ring 3,
    # so the parameter is honoured and worth guarding now.
    "CITY_MAX_BUY_PLOT_RANGE": 3,  # game.rs plot_purchase_cost
    "PLOT_BUY_BASE_COST": 50,  # its ring-one and ring-two base
}


def project_parameters(database: Database) -> dict[str, dict]:
    rows = {row["Name"]: row.get("Value") for row in database.rows("GlobalParameters")}
    return {
        name: {"value": number(rows[name])} for name in ours_parameters() if name in rows
    }


def ours_parameters() -> dict[str, dict]:
    ours = {name: {"value": value} for name, value in ENGINE_PARAMETERS.items()}
    for name, value in load_ours("parameters").items():
        tables = ("happiness", "world_congress", *RANDOM_EVENT_PARAMETERS.values())
        if name not in tables:
            ours[name.upper()] = {"value": value}
    return ours


# The engine's six stock map profiles (src/setup.rs) next to the shipped
# Maps rows. City-state and religion counts live in front-end config, not
# the gameplay database, so only these five columns are comparable.
ENGINE_MAP_SIZES = {
    "duel": {"width": 44, "height": 26, "players": 2, "natural_wonders": 2, "continents": 1},
    "tiny": {"width": 60, "height": 38, "players": 4, "natural_wonders": 3, "continents": 2},
    "small": {"width": 74, "height": 46, "players": 6, "natural_wonders": 4, "continents": 3},
    "standard": {"width": 84, "height": 54, "players": 8, "natural_wonders": 5, "continents": 4},
    "large": {"width": 96, "height": 60, "players": 10, "natural_wonders": 6, "continents": 5},
    "huge": {"width": 106, "height": 66, "players": 12, "natural_wonders": 7, "continents": 6},
}

def project_maps(database: Database) -> dict[str, dict]:
    projected = {}
    for row in database.rows("Maps"):
        projected[slug(row["MapSizeType"], "MAPSIZE_")] = {
            "width": number(row.get("GridWidth")),
            "height": number(row.get("GridHeight")),
            "players": number(row.get("DefaultPlayers")),
            "natural_wonders": number(row.get("NumNaturalWonders")),
            "continents": number(row.get("Continents")),
        }
    return projected


# The engine's per-tile route ladder (world.rs Tile::road levels 1-5;
# game.rs unit_step_cost / road_level_for / do_build_railroad) next to the
# shipped Routes rows. The Railroad's Steam Power gate and its 1 Iron +
# 1 Coal price live in Routes_XP2/Route_ResourceCosts and are enforced by
# can_build_railroad.
ENGINE_ROUTES = {
    "ancient_road": {"movement_cost": 1, "supports_bridges": False, "prereq_era": None},
    "medieval_road": {"movement_cost": 1, "supports_bridges": True, "prereq_era": "classical"},
    "industrial_road": {"movement_cost": 0.75, "supports_bridges": True, "prereq_era": "industrial"},
    "modern_road": {"movement_cost": 0.5, "supports_bridges": True, "prereq_era": "modern"},
    "railroad": {"movement_cost": 0.25, "supports_bridges": True, "prereq_era": None},
}


def project_routes(database: Database) -> dict[str, dict]:
    projected = {}
    for row in database.rows("Routes"):
        projected[slug(row["RouteType"], "ROUTE_")] = {
            "movement_cost": number(row.get("MovementCost")),
            "supports_bridges": truthy(row.get("SupportsBridges")),
            "prereq_era": slug(row["PrereqEra"], "ERA_") if row.get("PrereqEra") else None,
        }
    return projected


def ours_happiness() -> dict[str, dict]:
    bands = load_ours("parameters")["happiness"]
    return {name: {"from": None, **band} for name, band in bands.items()}


def project_happiness(database: Database) -> dict[str, dict]:
    loyalty = {
        row["HappinessType"]: number(row.get("IdentityPerTurnChange"))
        for row in database.rows("Happinesses_XP1")
    }
    projected = {}
    for row in database.rows("Happinesses"):
        floor = row.get("MinimumAmenityScore")
        projected[slug(row["HappinessType"], "HAPPINESS_")] = {
            "from": None if floor in (None, "") else number(floor),
            "loyalty": loyalty.get(row["HappinessType"], 0),
            "growth": number(row.get("GrowthModifier")),
            "yields": number(row.get("NonFoodYieldModifier")),
        }
    return projected


# Each Gathering Storm event a CIVVIS disaster class plays, at its severity
# (mildest first). Droughts pillage through their own path, so only their
# frequencies are compared.
RANDOM_EVENT_CLASSES = {
    "RANDOM_EVENT_VOLCANO_GENTLE": ("volcanic_eruption", 0),
    "RANDOM_EVENT_VOLCANO_CATASTROPHIC": ("volcanic_eruption", 1),
    "RANDOM_EVENT_VOLCANO_MEGACOLOSSAL": ("volcanic_eruption", 2),
    "RANDOM_EVENT_KILIMANJARO_GENTLE": ("volcanic_eruption@kilimanjaro", 0),
    "RANDOM_EVENT_KILIMANJARO_CATASTROPHIC": ("volcanic_eruption@kilimanjaro", 1),
    "RANDOM_EVENT_VESUVIUS_MEGACOLOSSAL": ("volcanic_eruption@vesuvius", 2),
    "RANDOM_EVENT_EYJAFJALLAJOKULL_CATASTROPHIC": ("volcanic_eruption@eyjafjallajokull", 1),
    "RANDOM_EVENT_EYJAFJALLAJOKULL_MEGACOLOSSAL": ("volcanic_eruption@eyjafjallajokull", 2),
    "RANDOM_EVENT_FLOOD_MODERATE": ("river_flood", 0),
    "RANDOM_EVENT_FLOOD_MAJOR": ("river_flood", 1),
    "RANDOM_EVENT_FLOOD_1000_YEAR": ("river_flood", 2),
    "RANDOM_EVENT_DROUGHT_MAJOR": ("drought", 0),
    "RANDOM_EVENT_DROUGHT_EXTREME": ("drought", 1),
    "RANDOM_EVENT_HURRICANE_CAT_4": ("hurricane", 0),
    "RANDOM_EVENT_HURRICANE_CAT_5": ("hurricane", 1),
    "RANDOM_EVENT_TORNADO_FAMILY": ("tornado", 0),
    "RANDOM_EVENT_TORNADO_OUTBREAK": ("tornado", 1),
    "RANDOM_EVENT_BLIZZARD_SIGNIFICANT": ("blizzard", 0),
    "RANDOM_EVENT_BLIZZARD_CRIPPLING": ("blizzard", 1),
    "RANDOM_EVENT_DUST_STORM_GRADIENT": ("dust_storm", 0),
    "RANDOM_EVENT_DUST_STORM_HABOOB": ("dust_storm", 1),
    "RANDOM_EVENT_FOREST_FIRE": ("forest_fire", 0),
    "RANDOM_EVENT_JUNGLE_FIRE": ("jungle_fire", 0),
    "RANDOM_EVENT_METEOR_SHOWER": ("meteor_shower", 0),
    "RANDOM_EVENT_NUCLEAR_ACCIDENT_MINOR": ("nuclear_accident", 0),
    "RANDOM_EVENT_NUCLEAR_ACCIDENT_MAJOR": ("nuclear_accident", 1),
    "RANDOM_EVENT_NUCLEAR_ACCIDENT_CATASTROPHIC": ("nuclear_accident", 2),
}
# What these do is written in the engine, so only how often they come is
# compared. The rows of the last two are in data/parameters.json.
RANDOM_EVENTS_BY_RATE = frozenset({"forest_fire", "jungle_fire", "meteor_shower", "nuclear_accident"})
RANDOM_EVENT_PARAMETERS = {
    "meteor_shower": "meteor_showers_per_game",
    "nuclear_accident": "reactor_accidents_per_game",
}
RANDOM_EVENT_KEYS = {f"{name}:{severity + 1}" for name, severity in RANDOM_EVENT_CLASSES.values()}
# `--disasters` settings 0..4 against the realism rows.
RANDOM_EVENT_SETTINGS = ("MINIMAL", "LIGHT", "MODERATE", "HEAVY", "HYPERREAL")
ERUPTION_YIELDS = {
    "YIELD_FOOD": "fertility_chance",
    "YIELD_PRODUCTION": "fertility_production_chance",
    "YIELD_SCIENCE": "fertility_science_chance",
    "YIELD_CULTURE": "fertility_culture_chance",
}
RANDOM_EVENT_DAMAGES = {
    "IMPROVEMENT_DESTROYED": "improvement_destroyed",
    "IMPROVEMENT_PILLAGED": "improvement_pillaged",
    "DISTRICT_PILLAGED": "district_pillaged",
    "BUILDING_PILLAGED": "building_pillaged",
    "UNIT_KILLED_CIVILIAN": "civilian_killed",
    "POPULATION_LOSS": "citizen_killed",
}
# Rows with a range of HP beside their chance.
RANDOM_EVENT_WOUNDS = {
    "UNIT_DAMAGE_LAND": "land_units",
    "UNIT_DAMAGE_NAVAL": "naval_units",
    "CITY_GARRISON": "city_garrison",
    "CITY_WALLS": "city_walls",
}


def random_event_key(event: str) -> str | None:
    entry = RANDOM_EVENT_CLASSES.get(event)
    return f"{entry[0]}:{entry[1] + 1}" if entry else None


def project_random_events(database: Database) -> dict[str, dict]:
    projected: dict[str, dict] = {}
    for row in database.rows("RandomEvent_Frequencies"):
        key = random_event_key(row.get("RandomEventType", ""))
        setting = row.get("RealismSettingType", "").removeprefix("REALISM_SETTING_")
        if key and setting in RANDOM_EVENT_SETTINGS:
            # An event without a row for a setting never comes at it.
            rates = {f"per_game_{name.lower()}": 0.0 for name in RANDOM_EVENT_SETTINGS}
            projected.setdefault(key, rates)[f"per_game_{setting.lower()}"] = number(
                row.get("OccurrencesPerGame")
            )
    damaged: dict[str, dict] = {}
    for row in database.rows("RandomEvent_Damages"):
        key = random_event_key(row.get("RandomEventType", ""))
        if key is None or key.partition(":")[0] in RANDOM_EVENTS_BY_RATE:
            continue
        fields = damaged.setdefault(
            key,
            {
                **{field: 0.0 for field in RANDOM_EVENT_DAMAGES.values()},
                "coastal_lowland_pillaged": 0.0,
                "outer_ring": 0.0,
                **{field: [0.0, 0.0, 0.0] for field in RANDOM_EVENT_WOUNDS.values()},
            },
        )
        fields["outer_ring"] = max(
            fields["outer_ring"], number(row.get("ExtraRangePercentage")) / 100
        )
        # A drought's rows name the improvements it harms one by one.
        kind = row.get("DamageType", "").removeprefix("SPECIFIC_")
        chance = number(row.get("Percentage")) / 100
        if kind in RANDOM_EVENT_DAMAGES:
            fields[RANDOM_EVENT_DAMAGES[kind]] = chance
        elif kind in RANDOM_EVENT_WOUNDS:
            fields[RANDOM_EVENT_WOUNDS[kind]] = [
                chance,
                float(number(row.get("MinHP"))),
                float(number(row.get("MaxHP"))),
            ]
        if kind in ("IMPROVEMENT_PILLAGED", "DISTRICT_PILLAGED"):
            lowland = number(row.get("CoastalLowlandPercentage")) / 100
            fields["coastal_lowland_pillaged"] = max(fields["coastal_lowland_pillaged"], lowland)
    for key, fields in damaged.items():
        projected.setdefault(key, {}).update(fields, improvements=set())
    for row in database.rows("RandomEvent_PillagedImprovements"):
        key = random_event_key(row.get("RandomEventType", ""))
        if key in projected:
            projected[key]["improvements"].add(slug(row["ImprovementType"], "IMPROVEMENT_"))
    # Volcanoes alone: every plot of theirs has the same row. A flood's and a
    # storm's differ by feature.
    volcanic = {key: fields for key, fields in projected.items() if "volcanic" in key}
    for fields in volcanic.values():
        fields.update({field: 0.0 for field in ERUPTION_YIELDS.values()})
    for row in database.rows("RandomEvent_Yields"):
        fields = volcanic.get(random_event_key(row.get("RandomEventType", "")))
        if fields is not None:
            fields[ERUPTION_YIELDS[row["YieldType"]]] = number(row.get("Percentage")) / 100
    return projected


def ours_random_events() -> dict[str, dict]:
    out: dict[str, dict] = {}
    classes = {entry[0] for entry in RANDOM_EVENT_CLASSES.values()}
    entries = dict(load_ours("disasters"))
    volcano = entries["volcanic_eruption"]
    for wonder, rows in volcano["wonder_rows"].items():
        entries[f"volcanic_eruption@{wonder}"] = {
            **rows,
            "severities": volcano["severities"],
            "per_intensity_tiers": volcano["natural_wonders"][wonder],
        }
    for name, parameter in RANDOM_EVENT_PARAMETERS.items():
        severities = sum(entry[0] == name for entry in RANDOM_EVENT_CLASSES.values())
        entries[name] = {
            "severities": severities,
            "per_intensity_tiers": [[rate] * severities for rate in load_ours("parameters")[parameter]],
        }
    at = lambda values, severity: values[min(severity, len(values) - 1)] if values else 0.0
    for name, entry in entries.items():
        if name not in classes:
            continue
        tiers = entry.get("per_intensity_tiers", [])
        for severity in range(entry.get("severities", 1)):
            if f"{name}:{severity + 1}" not in RANDOM_EVENT_KEYS:
                continue  # Vesuvius has no gentle eruption
            row: dict = {}
            if name not in RANDOM_EVENTS_BY_RATE:
                row["improvements"] = set(entry.get("improvements", []))
            for index, setting in enumerate(RANDOM_EVENT_SETTINGS):
                if index < len(tiers) and severity < len(tiers[index]):
                    row[f"per_game_{setting.lower()}"] = tiers[index][severity]
            damage = entry.get("damage", [])
            if severity < len(damage):
                row.update(
                    {field: damage[severity].get(field, 0.0) for field in RANDOM_EVENT_DAMAGES.values()}
                )
                row["coastal_lowland_pillaged"] = damage[severity].get("coastal_lowland_pillaged", 0.0)
                row["outer_ring"] = at(entry.get("outer_ring"), severity)
                for wounded in RANDOM_EVENT_WOUNDS.values():
                    row[wounded] = list(damage[severity].get(wounded, [0.0, 0.0, 0.0]))
            if "volcanic" in name:
                row.update(
                    {field: at(entry.get(field), severity) for field in ERUPTION_YIELDS.values()}
                )
            out[f"{name}:{severity + 1}"] = row
    return out


def project_wmds(database: Database) -> dict[str, dict]:
    projected = {}
    for row in database.rows("WMDs"):
        projected[slug(row["WeaponType"], "WMD_")] = {
            "blast_radius": number(row.get("BlastRadius")),
            "fallout_duration": number(row.get("FalloutDuration")),
            "icbm_strike_range": number(row.get("ICBMStrikeRange")),
            "maintenance": number(row.get("Maintenance")),
        }
    return projected


def ours_wmds() -> dict[str, dict]:
    return {
        name: {
            "blast_radius": entry.get("blast_radius", 0),
            "fallout_duration": entry.get("fallout_duration", 0),
            "icbm_strike_range": entry.get("icbm_strike_range", 0),
            "maintenance": entry.get("maintenance", 0),
        }
        for name, entry in load_ours("wmds").items()
    }


def project_eras(database: Database) -> dict[str, dict]:
    projected = {}
    for row in database.rows("Eras"):
        projected[slug(row["EraType"], "ERA_")] = {
            "great_person_base_cost": number(row.get("GreatPersonBaseCost")),
            "embarked_strength": number(row.get("EmbarkedUnitStrength")),
            "warmonger_points": number(row.get("WarmongerPoints")),
        }
    return projected


def ours_eras() -> dict[str, dict]:
    return {
        name: {
            "great_person_base_cost": entry.get("great_person_base_cost", 0),
            "embarked_strength": entry.get("embarked_strength", 0),
            "warmonger_points": entry.get("warmonger_points", 0),
        }
        for name, entry in load_ours("eras").items()
        # The future era has no shipped row; CIVVIS carries the Information
        # values forward for its extended tree.
        if name != "future"
    }


def project_great_people(database: Database) -> dict[str, dict]:
    era_costs = {
        slug(row["EraType"], "ERA_"): number(row.get("GreatPersonBaseCost"))
        for row in database.rows("Eras")
    }
    projected = {}
    for row in database.rows("GreatPersonIndividuals"):
        era = slug(row.get("EraType", ""), "ERA_")
        projected[slug(row["GreatPersonIndividualType"], "GREAT_PERSON_INDIVIDUAL_")] = {
            "kind": slug(row.get("GreatPersonClassType", ""), "GREAT_PERSON_CLASS_"),
            "era": ERAS.index("ERA_" + era.upper()) if "ERA_" + era.upper() in ERAS else -1,
            "cost": era_costs.get(era, 0),
            # Writers, artists, musicians and prophets carry ActionCharges 0:
            # their one activation creates works rather than a map action.
            # CIVVIS spells every activation as a charge.
            "charges": max(number(row.get("ActionCharges"), 1), 1),
        }
    return projected


def ours_great_people() -> dict[str, dict]:
    return {
        name: {
            "kind": entry.get("kind", "?"),
            "era": entry.get("era", -1),
            "cost": entry.get("cost", 0),
            "charges": entry.get("charges", 1),
        }
        for name, entry in load_ours("great_people").items()
    }


# CIVVIS names the adjacency source; the game names the column that matched.
ADJACENCY_FEATURES = {
    "jungle": "rainforest",
    **FEATURE_ALIASES,
}
ADJACENCY_DISTRICTS = {
    "government": "government_plaza",
    "theater": "theater_square",
    "water_entertainment_complex": "water_park",
    "water_street_carnival": "street_carnival",
}


def adjacency_source(rule: dict) -> str | None:
    """The CIVVIS adjacency key a game adjacency rule corresponds to."""
    if truthy(rule.get("Self")):
        return "self"
    if truthy(rule.get("OtherDistrictAdjacent")):
        return "district"
    if truthy(rule.get("AdjacentRiver")):
        return "river"
    if truthy(rule.get("AdjacentWonder")):
        return "wonder"
    if truthy(rule.get("AdjacentNaturalWonder")):
        return "natural_wonder"
    if truthy(rule.get("AdjacentSeaResource")):
        return "coast_resource"
    if truthy(rule.get("AdjacentResource")):
        return "resource"
    if terrain := rule.get("AdjacentTerrain"):
        # The game spells one rule per terrain family; CIVVIS keys the family.
        return "mountain" if terrain.endswith("_MOUNTAIN") else slug(terrain, "TERRAIN_")
    if feature := rule.get("AdjacentFeature"):
        name = slug(feature, "FEATURE_")
        return ADJACENCY_FEATURES.get(name, name)
    if district := rule.get("AdjacentDistrict"):
        name = slug(district, "DISTRICT_")
        return ADJACENCY_DISTRICTS.get(name, name)
    if improvement := rule.get("AdjacentImprovement"):
        return slug(improvement, "IMPROVEMENT_")
    if klass := rule.get("AdjacentResourceClass"):
        return f"{slug(klass, 'RESOURCECLASS_')}_resource"
    return None


def project_adjacency(database: Database) -> dict[str, dict]:
    rules = {row["ID"]: row for row in database.rows("Adjacency_YieldChanges")}
    projected: dict[str, dict] = {
        slug(row["DistrictType"], "DISTRICT_"): {} for row in database.rows("Districts")
    }
    for row in database.rows("District_Adjacencies"):
        rule = rules.get(row["YieldChangeId"])
        if rule is None:
            continue
        source = adjacency_source(rule)
        if source is None:
            continue
        district = slug(row["DistrictType"], "DISTRICT_")
        amount = number(rule.get("YieldChange")) / max(number(rule.get("TilesRequired"), 1), 1)
        field = f"{source}_{slug(rule['YieldType'], 'YIELD_')}"
        entry = projected.setdefault(district, {})
        # Several game rules can collapse onto one CIVVIS key (five mountain
        # terrains, two Mine rules). Same-value rules are one rule restated per
        # terrain; genuinely different values sum the way adjacency does.
        entry[field] = amount if entry.get(field) in (None, amount) else entry[field] + amount
    return projected


def ours_adjacency() -> dict[str, dict]:
    return {
        name: {
            f"{source}_{field}": amount
            for source, yields in (entry.get("adjacency") or {}).items()
            for field, amount in yields.items()
        }
        for name, entry in load_ours("districts").items()
    }


GREAT_WORK_SLOTS = {
    "GREATWORKSLOT_WRITING": "writing",
    "GREATWORKSLOT_ART": "art",
    "GREATWORKSLOT_MUSIC": "music",
    "GREATWORKSLOT_RELIC": "relic",
    "GREATWORKSLOT_ARTIFACT": "artifact",
    "GREATWORKSLOT_PALACE": "any",
    "GREATWORKSLOT_CATHEDRAL": "religious_art",
}


def building_extras(database: Database):
    yields = yield_map(database, "Building_YieldChanges", "BuildingType", "BUILDING_")
    gpp: dict[str, dict] = {}
    for row in database.rows("Building_GreatPersonPoints"):
        gpp.setdefault(slug(row["BuildingType"], "BUILDING_"), {})[
            slug(row["GreatPersonClassType"], "GREAT_PERSON_CLASS_")
        ] = number(row.get("PointsPerTurn"))
    works: dict[str, dict] = {}
    for row in database.rows("Building_GreatWorks"):
        slot = GREAT_WORK_SLOTS.get(row.get("GreatWorkSlotType"))
        if slot:
            entry = works.setdefault(slug(row["BuildingType"], "BUILDING_"), {})
            entry[slot] = entry.get(slot, 0) + number(row.get("NumSlots"), 1)
    return yields, gpp, works


def project_buildings(database: Database) -> dict[str, dict]:
    yields, gpp, works = building_extras(database)
    concerts = {
        slug(row["BuildingType"], "BUILDING_"): number(row.get("TourismBombValue"))
        for row in database.rows("Building_TourismBombs_XP2")
    }
    spared = {
        slug(row["BuildingType"], "BUILDING_")
        for row in database.rows("Buildings_XP2")
        if row.get("Pillage") is not None and not truthy(row["Pillage"])
    }
    projected = {}
    for row in database.rows("Buildings"):
        if truthy(row.get("IsWonder")):
            continue  # audited as Wonders, CIVVIS' spelling
        name = slug(row["BuildingType"], "BUILDING_")
        entry = {
            "cost": number(row.get("Cost")),
            "maintenance": number(row.get("Maintenance")),
            "housing": number(row.get("Housing")),
            "amenity": number(row.get("Entertainment")),
            # Every wall tier is 100; Georgia's Tsikhe is the one 200.
            "outer_defense": number(row.get("OuterDefenseHitPoints")),
            "citizen_slots": number(row.get("CitizenSlots")),
            "yields": yields.get(name, {}),
            "regional_range": number(row.get("RegionalRange")),
            "rock_concert_tourism": concerts.get(name, 0),
            "not_pillaged": name in spared,
        }
        if row.get("PrereqTech"):
            entry["tech"] = slug(row["PrereqTech"], "TECH_")
        if row.get("PrereqCivic"):
            entry["civic"] = slug(row["PrereqCivic"], "CIVIC_")
        if row.get("PrereqDistrict"):
            district = slug(row["PrereqDistrict"], "DISTRICT_")
            entry["district"] = DISTRICT_ALIASES.get(district, district)
        # "Tier1".."Tier3" on the Government Plaza's buildings; absent elsewhere.
        if tier := row.get("GovernmentTierRequirement"):
            entry["government_tier"] = number(tier.removeprefix("Tier"))
        if gpp.get(name):
            entry["great_person_points"] = gpp[name]
        if works.get(name):
            entry["great_work_slots"] = works[name]
        projected[BUILDING_ALIASES.get(name, name)] = entry
    return projected


def project_wonders(database: Database) -> dict[str, dict]:
    yields, gpp, works = building_extras(database)
    terrains: dict[str, list] = {}
    for row in database.rows("Building_ValidTerrains"):
        terrains.setdefault(slug(row["BuildingType"], "BUILDING_"), []).append(
            row["TerrainType"]
        )
    # CIVVIS wonder feature lists are placement requirements — the game's
    # ``Building_RequiredFeatures`` (Chichen Itza on Rainforest). The softer
    # ``Building_ValidFeatures`` merely widens placement (Petra also on its
    # Floodplains) and stays unaudited until CIVVIS models the distinction.
    features: dict[str, set] = {}
    for row in database.rows("Building_RequiredFeatures"):
        feature = slug(row["FeatureType"], "FEATURE_")
        features.setdefault(slug(row["BuildingType"], "BUILDING_"), set()).add(
            FEATURE_ALIASES.get(feature, feature)
        )
    civvis_features = set(load_ours("features"))
    projected = {}
    for row in database.rows("Buildings"):
        if not truthy(row.get("IsWonder")):
            continue
        name = slug(row["BuildingType"], "BUILDING_")
        bases, _, hills, _ = collapse_terrains(terrains.get(name, []))
        if bases == LAND_BASES:
            bases = set()
        coast = truthy(row.get("Coast"))
        if bases and bases <= {"coast", "ocean"}:
            # Valid-terrain rows on water terrain are the game's spelling of
            # "stands on a coastal water tile"; CIVVIS spells that coast.
            bases = set()
            coast = True
        if truthy(row.get("MustBeLake")):
            # Huey Teocalli: the lake tile is the placement, the redundant
            # Coast column is not the rule.
            bases = {"lake"}
            coast = False
        entry = {
            "cost": number(row.get("Cost")),
            "yields": yields.get(name, {}),
            "housing": number(row.get("Housing")),
            "amenity": number(row.get("Entertainment")),
            "regional_range": number(row.get("RegionalRange")),
            "coast": coast,
            "river": truthy(row.get("RequiresRiver"))
            or truthy(row.get("RequiresAdjacentRiver")),
            "adjacent_mountain": truthy(row.get("AdjacentToMountain")),
            "terrain": bases,
            "feature": features.get(name, set()) & civvis_features,
        }
        if hills is False and bases and "mountain" not in bases:
            # Wonders whose valid-terrain rows are flat variants only must be
            # placed on flat ground; CIVVIS spells that hills: false.
            entry["flat_only"] = True
        if row.get("PrereqTech"):
            entry["tech"] = slug(row["PrereqTech"], "TECH_")
        if row.get("PrereqCivic"):
            entry["civic"] = slug(row["PrereqCivic"], "CIVIC_")
        if row.get("AdjacentDistrict"):
            district = slug(row["AdjacentDistrict"], "DISTRICT_")
            entry["adjacent_district"] = DISTRICT_ALIASES.get(district, district)
        if row.get("AdjacentResource"):
            entry["adjacent_resource"] = slug(row["AdjacentResource"], "RESOURCE_")
        if row.get("AdjacentImprovement"):
            entry["adjacent_improvement"] = slug(row["AdjacentImprovement"], "IMPROVEMENT_")
        if gpp.get(name):
            entry["great_person_points"] = gpp[name]
        if works.get(name):
            entry["great_work_slots"] = works[name]
        projected[name] = entry
    return projected


POLICY_SLOTS = {
    "SLOT_MILITARY": "military",
    "SLOT_ECONOMIC": "economic",
    "SLOT_DIPLOMATIC": "diplomatic",
    "SLOT_WILDCARD": "wildcard",
    "SLOT_GREAT_PERSON": "wildcard",
    "SLOT_DARKAGE": "dark_age",
}


def project_policies(database: Database) -> dict[str, dict]:
    # ObsoletePolicies names the retiring card first. A successor may
    # retire several predecessors, including one from another slot type.
    # Rows keyed to Great Person availability have no successor.
    predecessors: dict[str, set[str]] = {}
    needs_class = {}
    for row in database.rows("ObsoletePolicies"):
        if successor := row.get("ObsoletePolicy"):
            predecessors.setdefault(successor, set()).add(slug(row["PolicyType"], "POLICY_"))
        if person := row.get("RequiresAvailableGreatPersonClass"):
            needs_class[row["PolicyType"]] = slug(person, "GREAT_PERSON_CLASS_")
    governments = {
        row["PolicyType"]: slug(row["GovernmentType"], "GOVERNMENT_")
        for row in database.rows("Policy_GovernmentExclusives_XP2")
    }
    projected = {}
    for row in database.rows("Policies"):
        entry = {
            "slot": POLICY_SLOTS.get(row.get("GovernmentSlotType"), "?"),
            "only_under": governments.get(row["PolicyType"], ""),
        }
        if row.get("PrereqCivic"):
            entry["civic"] = slug(row["PrereqCivic"], "CIVIC_")
        if "ObsoletePolicies" in database.tables:
            entry["replaces"] = sorted(predecessors.get(row["PolicyType"], ()))
            entry["requires_great_person"] = needs_class.get(row["PolicyType"])
        projected[slug(row["PolicyType"], "POLICY_")] = entry
    return projected


def project_governments(database: Database) -> dict[str, dict]:
    slots: dict[str, dict] = {}
    for row in database.rows("Government_SlotCounts"):
        slot = POLICY_SLOTS.get(row.get("GovernmentSlotType"))
        if slot:
            entry = slots.setdefault(slug(row["GovernmentType"], "GOVERNMENT_"), {})
            entry[slot] = entry.get(slot, 0) + number(row.get("NumSlots"))
    # Before Gathering Storm the game counted each point of this three times.
    times = next((
        number(row.get("Value")) for row in database.rows("GlobalParameters")
        if row["Name"] == "TOURISM_CONFLICTING_GOVERNMENT_MULTIPLIER"
    ), 1)
    projected = {}
    for row in database.rows("Governments"):
        name = slug(row["GovernmentType"], "GOVERNMENT_")
        entry = {
            "slots": slots.get(name, {}),
            "influence_per_turn": number(row.get("InfluencePointsPerTurn")),
            "influence_threshold": number(row.get("InfluencePointsThreshold")),
            "envoys_per_threshold": number(row.get("InfluenceTokensPerThreshold")),
            "tourism_intolerance": -times * number(row.get("OtherGovernmentIntolerance")),
        }
        if row.get("PrereqCivic"):
            entry["civic"] = slug(row["PrereqCivic"], "CIVIC_")
        projected[name] = entry
    return projected


def project_beliefs(database: Database) -> dict[str, dict]:
    projected = {}
    for row in database.rows("Beliefs"):
        projected[slug(row["BeliefType"], "BELIEF_")] = {
            "class": slug(row.get("BeliefClassType", ""), "BELIEF_CLASS_"),
        }
    return projected


PROMOTION_CLASSES = {
    "PROMOTION_CLASS_RECON": "recon",
    "PROMOTION_CLASS_MELEE": "melee",
    "PROMOTION_CLASS_RANGED": "ranged",
    "PROMOTION_CLASS_SIEGE": "siege",
    "PROMOTION_CLASS_LIGHT_CAVALRY": "light_cavalry",
    "PROMOTION_CLASS_HEAVY_CAVALRY": "heavy_cavalry",
    "PROMOTION_CLASS_ANTI_CAVALRY": "anti_cavalry",
    "PROMOTION_CLASS_NAVAL_MELEE": "naval_melee",
    "PROMOTION_CLASS_NAVAL_RANGED": "naval_ranged",
    "PROMOTION_CLASS_NAVAL_RAIDER": "naval_raider",
    "PROMOTION_CLASS_NAVAL_CARRIER": "naval_carrier",
    "PROMOTION_CLASS_AIR_FIGHTER": "air_fighter",
    "PROMOTION_CLASS_AIR_BOMBER": "air_bomber",
    "PROMOTION_CLASS_MONK": "warrior_monk",
    "PROMOTION_CLASS_APOSTLE": "religious_apostle",
    "PROMOTION_CLASS_ROCK_BAND": "rock_band",
    "PROMOTION_CLASS_GIANT_DEATH_ROBOT": "giant_death_robot",
    "PROMOTION_CLASS_SUPPORT": "support",
    # The Spy's tree is the one promotion class the off-map espionage engine
    # resolves rather than the map-unit XP path, and CIVVIS names the class
    # after the unit class it belongs to.
    "PROMOTION_CLASS_SPY": "espionage",
}


def project_promotions(database: Database) -> dict[str, dict]:
    prereqs: dict[str, set] = {}
    for row in database.rows("UnitPromotionPrereqs"):
        prereqs.setdefault(slug(row["UnitPromotion"], "PROMOTION_"), set()).add(
            slug(row["PrereqUnitPromotion"], "PROMOTION_")
        )
    projected = {}
    for row in database.rows("UnitPromotions"):
        name = slug(row["UnitPromotionType"], "PROMOTION_")
        projected[name] = {
            "class": PROMOTION_CLASSES.get(row.get("PromotionClass"), "?"),
            "tier": number(row.get("Level")),
            "requires": prereqs.get(name, set()),
        }
    return projected


def project_projects(database: Database) -> dict[str, dict]:
    gpp: dict[str, dict] = {}
    for row in database.rows("Project_GreatPersonPoints"):
        gpp.setdefault(slug(row["ProjectType"], "PROJECT_"), {})[
            slug(row["GreatPersonClassType"], "GREAT_PERSON_CLASS_")
        ] = number(row.get("Points"))
    conversions: dict[str, dict] = {}
    for row in database.rows("Project_YieldConversions"):
        yield_type = YIELDS.get(row.get("YieldType"))
        if yield_type:
            conversions.setdefault(slug(row["ProjectType"], "PROJECT_"), {})[
                yield_type
            ] = number(row.get("PercentOfProductionRate"))
    projected = {}
    for row in database.rows("Projects"):
        name = slug(row["ProjectType"], "PROJECT_")
        entry = {
            "cost": number(row.get("Cost")),
            "repeatable": number(row.get("MaxPlayerInstances"), 0) != 1,
        }
        if row.get("CostProgressionModel") == "COST_PROGRESSION_GAME_PROGRESS":
            entry["cost_progression_max_pct"] = number(row.get("CostProgressionParam1"))
        if row.get("PrereqDistrict"):
            entry["district"] = slug(row["PrereqDistrict"], "DISTRICT_")
        if row.get("PrereqTech"):
            entry["tech"] = slug(row["PrereqTech"], "TECH_")
        if gpp.get(name):
            entry["completion_gpp"] = gpp[name]
        if conversions.get(name):
            entry["ongoing_yields"] = conversions[name]
        # Two rows may be one project of ours, open in either of two districts.
        first = projected.get(name)
        if first:
            entry["alternate_districts"] = {entry["district"]}
            entry["district"] = first["district"]
        projected[name] = entry
    return projected


def project_districts(database: Database) -> dict[str, dict]:
    projected = {}
    for row in database.rows("Districts"):
        entry = {
            "cost": number(row.get("Cost")),
            "maintenance": number(row.get("Maintenance")),
            "appeal": number(row.get("Appeal")),
            "air_slots": number(row.get("AirSlots")),
            "plunder": plunder(row),
        }
        # MaxPerPlayer is -1 for "as many as you like"; CIVVIS leaves the field
        # off. Only the Government Plaza and the Diplomatic Quarter carry a 1.
        limit = number(row.get("MaxPerPlayer"))
        if limit > 0:
            entry["max_per_empire"] = limit
        projected[slug(row["DistrictType"], "DISTRICT_")] = entry
    return projected


# ---------------------------------------------------------------- civvis side


UNIT_DEFAULTS = {
    "major_civ_only": False,
    "cost": 0,
    "maintenance": 0,
    "moves": 0,
    "sight": 2,
    "strength": 0,
    "ranged_strength": 0,
    "bombard_strength": 0,
    "anti_air_strength": 0,
    "range": 0,
    "charges": 0,
    "zone_of_control": False,
    "wmd_capable": False,
    "upgrade_to": None,
    "requires_building": None,
    "obsolete_tech": None,
    "cost_per_copy": 0,
    "cost_progression_max_pct": 0,
    "requires_resource": "",
    "resource_cost": 0,
    "resource_maintenance": 0,
}

# Every column of the shipped `Units` table, and what this audit does with it.
# `project_units` read a chosen handful and ignored the rest, so a rule that
# lived in an unread column was invisible: `WMDCapable` is why no Bomber could
# carry a device for the whole life of the engine. A column the game adds now
# fails `--check` until it is projected above or given a reason here.
UNIT_COLUMNS_PROJECTED = {
    "UnitType", "Cost", "Maintenance", "BaseMoves", "BaseSightRange", "Combat",
    "RangedCombat", "Bombard", "AntiAirCombat", "Range", "BuildCharges", "SpreadCharges",
    "ReligiousHealCharges", "ParkCharges", "ZoneOfControl", "WMDCapable", "ReligiousStrength",
    "MandatoryObsoleteTech", "CostProgressionModel", "CostProgressionParam1",
    "PrereqTech", "PrereqCivic", "StrategicResource",
}
UNIT_COLUMNS_NOT_AUDITED = {
    # Presentation or AI tuning: no rule of play.
    "Name": "text key", "Description": "text key", "Flavor": "text key",
    "AdvisorType": "advisor text", "PseudoYieldType": "Firaxis AI weight",
    "FormationClass": "layer; CIVVIS derives it from domain",
    "ImmediatelyName": "naming prompt",
    # Carried in data/units.json under the name shown; not compared here.
    "Domain": "units.json domain", "PromotionClass": "units.json promotion_class",
    "PrereqDistrict": "units.json requires_district",
    "TraitType": "units.json unique_to",
    "ObsoleteTech": "soft obsolescence; the Mandatory column closes the menu",
    "ObsoleteCivic": "soft obsolescence; the Mandatory column closes the menu",
    "MandatoryObsoleteCivic": "no shipped unit sets it",
    "MustPurchase": "units.json buildable=false or class=religious",
    # Read by hand on 2026-12-25 and found alike; the note says what the rows
    # hold and where the engine has it.
    "PopulationCost": "Settler 1; the Janissary's comes from its trait",
    "PrereqPopulation": "Settler and Janissary 2: unit_needs_two_citizens",
    "FoundCity": "the Settler", "FoundReligion": "the Great Prophet",
    "MakeTradeRoute": "the Trader", "EvangelizeBelief": "the Apostle",
    "LaunchInquisition": "the Apostle", "RequiresInquisition": "the Inquisitor",
    "ReligionEvictPercent": "Missionary 10, Apostle 25, Inquisitor 75: religion.rs",
    "ExtractsArtifacts": "the Archaeologist", "Spy": "the Spy",
    "CanCapture": "false for civilians and most aircraft",
    "CanRetreatWhenCaptured": "unit_retreats_when_captured",
    "InitialLevel": "Apostle and Rock Band 2: a promotion at once",
    "NumRandomChoices": "Apostle, Spy and Rock Band 3: available_promotions",
    "AirSlots": "the Aircraft Carrier's 2",
    "PurchaseYield": "Gold, Faith for religious units, Naturalist and Rock Band",
    "CanTrain": "false for Great People and game-mode units",
    "Stackable": "aircraft", "IgnoreMoves": "Trader, Spy, aircraft",
    "TeamVisibility": "the Spy", "EnabledByReligion": "the Warrior Monk",
    "TrackReligion": "the religious units",
    "AllowBarbarians": "no shipped unit sets it", "LeaderType": "no shipped unit sets it",
    "DisasterCharges": "a game mode's unit", "UseMaxMeleeTrainedStrength": "a game mode's unit",
    # A known hole: what the flag changes is not written anywhere.
    "CanTargetAir": "not audited",
    "CanEarnExperience": "units.json earns_xp",
}


def unaccounted_unit_columns(rows: list[dict]) -> list[str]:
    """Columns any `Units` row sets that this audit has no answer for."""
    known = UNIT_COLUMNS_PROJECTED | set(UNIT_COLUMNS_NOT_AUDITED)
    return sorted({column for row in rows for column in row} - known)


# --- The difficulty ladder ---------------------------------------------------
#
# `Difficulties` is eight names. Everything a rung does is a modifier in
# `Leaders.xml` whose `Amount` is `LinearScaleFromDefaultHandicap` and whose
# owner requirement set names the rung it starts at; the free units are
# `MajorStartingUnits` rows with a `MinDifficulty` and a per-rung
# `DifficultyDelta`; the raid bands are `BarbarianAttackForces` windows. This
# projects all of it onto the flat fields `data/difficulties.json` carries.

DEFAULT_HANDICAP = "DIFFICULTY_PRINCE"
MAJOR_CIV_TRAIT = "TRAIT_LEADER_MAJOR_CIV"
HANDICAP_AT_OR_ABOVE = "REQUIREMENT_PLAYER_HANDICAP_AT_OR_ABOVE"

# Shipped modifier id -> CIVVIS field. The seat side (AI or human) is fixed by
# the modifier's own requirement set; only the rung part is evaluated here.
HANDICAP_MODIFIERS = {
    "HIGH_DIFFICULTY_SCIENCE_SCALING": "ai_science_pct",
    "HIGH_DIFFICULTY_CULTURE_SCALING": "ai_culture_pct",
    "HIGH_DIFFICULTY_PRODUCTION_SCALING": "ai_production_pct",
    "HIGH_DIFFICULTY_GOLD_SCALING": "ai_gold_pct",
    "HIGH_DIFFICULTY_FAITH_SCALING": "ai_faith_pct",
    "HIGH_DIFFICULTY_COMBAT_SCALING": "ai_combat_strength",
    "HIGH_DIFFICULTY_UNIT_XP_SCALING": "ai_xp_pct",
    "HIGH_DIFFICULTY_FREE_TECH_BOOSTS": "ai_era_tech_boosts",
    "HIGH_DIFFICULTY_FREE_CIVIC_BOOSTS": "ai_era_civic_boosts",
    "LOW_DIFFICULTY_COMBAT_SCALING": "human_combat_strength",
    "LOW_DIFFICULTY_UNIT_XP_SCALING": "human_xp_pct",
    "BARBARIAN_CAMP_GOLD_SCALING": "human_camp_gold",
    "LOW_DIFFICULTY_HUMAN_MARTIAL_LAW": "human_garrison_loyalty",
    "HIGH_DIFFICULTY_HUMAN_MARTIAL_LAW": "human_garrison_loyalty",
}
HANDICAP_YIELDS = ("science", "culture", "production", "gold", "faith")


def difficulty_ladder(database: Database) -> list[str]:
    """Rung types in table order, Settler first: the index the DLL scales by."""
    return [row["DifficultyType"] for row in database.rows("Difficulties")]


def handicap_amount(argument: dict, ladder: list[str], rung: str) -> float:
    """One `ModifierArguments` row evaluated at a rung.

    `LinearScaleFromDefaultHandicap` is `Value + Extra * distance`, the
    distance being the rung's steps above the origin: `SecondExtra` when the
    row names one, Prince otherwise. King's raw unit XP row gives 0 + 10 * 1 and
    Settler's +3 Combat Strength is 0 + (-1) * (0 - 3). The game pays one step
    more than this on the rows `projected_handicap_amount` calibrates.
    """
    value = number(argument.get("Value"))
    if argument.get("Type") != "LinearScaleFromDefaultHandicap":
        return value
    origin = argument.get("SecondExtra") or DEFAULT_HANDICAP
    return value + number(argument.get("Extra")) * (ladder.index(rung) - ladder.index(origin))


# The Combat Strength the native previews name "due to difficulty", which is
# also each rung's steps above Prince.
NATIVE_COMBAT_RUNGS = {"DIFFICULTY_PRINCE": 0, "DIFFICULTY_KING": 1, "DIFFICULTY_EMPEROR": 2,
                       "DIFFICULTY_IMMORTAL": 3, "DIFFICULTY_DEITY": 4}


# A step of each yield row, as shipped. A computer player's recorded yields
# read one step more than the row gives, from Prince (+8% and +20%) to Deity
# (+40% and +100%): docs/fidelity/native-difficulty-yields-2026-12-24.json.
NATIVE_YIELD_STEPS = {"HIGH_DIFFICULTY_SCIENCE_SCALING": 8, "HIGH_DIFFICULTY_CULTURE_SCALING": 8,
                      "HIGH_DIFFICULTY_FAITH_SCALING": 8, "HIGH_DIFFICULTY_PRODUCTION_SCALING": 20,
                      "HIGH_DIFFICULTY_GOLD_SCALING": 20}


# Combat tests separate 10% steps by holding the base award at ten.
# docs/fidelity/native-difficulty-xp-2026-12-25.json
NATIVE_EXTRA_STEPS = {**NATIVE_YIELD_STEPS, "HIGH_DIFFICULTY_UNIT_XP_SCALING": 10}


def projected_handicap_amount(modifier: str, argument: dict,
                              ladder: list[str], rung: str) -> float:
    """Keep raw scaling separate from a demonstrated native runtime result.

    Leaders.xml's combat row projects to -1, 0, 1, 2 and 3 from Prince to
    Deity, but the native previews name +0, +1, +2, +3 and +4. See
    docs/fidelity/native-deity-combat-2026-11-05.json for Deity and
    docs/fidelity/native-difficulty-combat-2026-12-23.json for the five.
    Each yield row and combat experience also pay one extra step
    (`NATIVE_EXTRA_STEPS`).
    Calibrate only those observed rungs and the unchanged source-row form.
    Other rungs, modifiers, explicit origins or changed arguments retain their
    raw projection; the readback does not establish their DLL interpretation.
    """
    raw = handicap_amount(argument, ladder, rung)
    if (modifier == "HIGH_DIFFICULTY_COMBAT_SCALING"
            and rung in NATIVE_COMBAT_RUNGS
            and argument.get("Type") == "LinearScaleFromDefaultHandicap"
            and number(argument.get("Value")) == -1
            and number(argument.get("Extra")) == 1
            and not argument.get("SecondExtra")
            and ladder.index(rung) - ladder.index(DEFAULT_HANDICAP)
            == NATIVE_COMBAT_RUNGS[rung]):
        return float(NATIVE_COMBAT_RUNGS[rung])
    if (modifier in NATIVE_EXTRA_STEPS
            and rung in NATIVE_COMBAT_RUNGS
            and argument.get("Type") == "LinearScaleFromDefaultHandicap"
            and number(argument.get("Value")) == 0
            and number(argument.get("Extra")) == NATIVE_EXTRA_STEPS[modifier]
            and not argument.get("SecondExtra")
            and ladder.index(rung) - ladder.index(DEFAULT_HANDICAP)
            == NATIVE_COMBAT_RUNGS[rung]):
        return raw + NATIVE_EXTRA_STEPS[modifier]
    return raw


def rung_satisfies(database: Database, requirement_set: str | None, ladder: list[str], rung: str) -> bool:
    """Whether a rung passes every handicap requirement in a set.

    Read literally: `REQUIRES_LOW_DIFFICULTY` is the *inverse* of "at or above
    Warlord", which is Settler and Chieftain and not Warlord. Requirements
    about the seat (`REQUIRES_PLAYER_IS_AI`) are the modifier's business, not
    the rung's, and pass here.
    """
    if not requirement_set:
        return True
    requirements = {row["RequirementId"]: row for row in database.rows("Requirements")}
    arguments = {
        (row["RequirementId"], row["Name"]): row.get("Value")
        for row in database.rows("RequirementArguments")
    }
    for member in database.rows("RequirementSetRequirements"):
        if member["RequirementSetId"] != requirement_set:
            continue
        requirement = requirements.get(member["RequirementId"], {})
        if requirement.get("RequirementType") != HANDICAP_AT_OR_ABOVE:
            continue
        floor = arguments.get((member["RequirementId"], "Handicap"))
        if floor not in ladder:
            continue
        passes = ladder.index(rung) >= ladder.index(floor)
        if truthy(requirement.get("Inverse")):
            passes = not passes
        if not passes:
            return False
    return True


def attack_force_band(force_type: str) -> str:
    if force_type.startswith("LowDifficulty"):
        return "low"
    if force_type.startswith("HighDifficulty"):
        return "high"
    return "standard"


def attack_force_units(row: dict) -> int:
    return sum(
        int(number(row.get(column)))
        for column in ("NumMeleeUnits", "NumRangeUnits", "NumSiegeUnits", "NumSupportUnits")
    )


def project_difficulties(database: Database) -> dict[str, dict]:
    ladder = difficulty_ladder(database)
    if not ladder:
        return {}
    modifiers = {row["ModifierId"]: row for row in database.rows("Modifiers")}
    amounts = {
        row["ModifierId"]: row
        for row in database.rows("ModifierArguments")
        if row.get("Name") == "Amount"
    }
    projected = {
        slug(rung, "DIFFICULTY_"): {"order": index, "starting_buildings": set()}
        for index, rung in enumerate(ladder)
    }
    # A definition is not a grant. Both expansions keep the rows of the two
    # free boost modifiers and delete the `TraitModifiers` rows that attach
    # them, so they reach no player. Until 2026-12-23 this read the
    # definitions alone and passed boosts Gathering Storm does not give.
    attached = {row["ModifierId"] for row in database.rows("TraitModifiers")
                if row.get("TraitType") == MAJOR_CIV_TRAIT}
    for modifier_id, field in HANDICAP_MODIFIERS.items():
        amount = amounts.get(modifier_id)
        if amount is None:
            continue
        if modifier_id not in attached:
            for entry in projected.values():
                entry.setdefault(field, 0)
            continue
        owner = modifiers.get(modifier_id, {})
        requirement_set = owner.get("OwnerRequirementSetId") or owner.get("SubjectRequirementSetId")
        for rung in ladder:
            applies = rung_satisfies(database, requirement_set, ladder, rung)
            entry = projected[slug(rung, "DIFFICULTY_")]
            # Two modifiers may share a field, each for its own rungs: the one
            # that does not apply here leaves the other's amount alone.
            entry.setdefault(field, 0)
            if applies:
                entry[field] = projected_handicap_amount(modifier_id, amount, ladder, rung)
    # The AI's extra start units: `Quantity` at `MinDifficulty`, plus
    # `DifficultyDelta` per rung above it, floored (Emperor's 1.5 Builders is
    # one Builder). Only the Ancient rows are a rung's grant; the later eras
    # are Advanced Start, keyed on the era.
    for row in database.rows("MajorStartingUnits"):
        floor = row.get("MinDifficulty")
        if row.get("Era") != "ERA_ANCIENT" or not truthy(row.get("AiOnly")) or floor not in ladder:
            continue
        field = f"ai_bonus_{slug(row['Unit'], 'UNIT_')}"
        for index, rung in enumerate(ladder):
            steps = index - ladder.index(floor)
            count = 0
            if steps >= 0:
                count = int(number(row.get("Quantity"), 1) + number(row.get("DifficultyDelta")) * steps)
            entry = projected[slug(rung, "DIFFICULTY_")]
            entry[field] = entry.get(field, 0) + count
    for row in database.rows("StartingBuildings"):
        floor = row.get("MinDifficulty")
        if floor not in ladder:
            continue
        tag = slug(row["Building"], "BUILDING_") + (":minor" if truthy(row.get("MinorOnly")) else "")
        for index, rung in enumerate(ladder):
            if index >= ladder.index(floor):
                projected[slug(rung, "DIFFICULTY_")]["starting_buildings"].add(tag)
    # The raid bands: which `BarbarianAttackForces` window a rung falls in,
    # its cadence and its party size. The land raid (melee-tagged, raiding)
    # is the row the engine's `barbarian_raid_force_size` bands were read from.
    for index, rung in enumerate(ladder):
        for row in database.rows("BarbarianAttackForces"):
            low, high = row.get("MinTargetDifficulty"), row.get("MaxTargetDifficulty")
            if low in ladder and index < ladder.index(low):
                continue
            if high in ladder and index > ladder.index(high):
                continue
            if row.get("MeleeTag") != "CLASS_MELEE":
                continue
            entry = projected[slug(rung, "DIFFICULTY_")]
            if truthy(row.get("RaidingForce")):
                entry["barb_band"] = attack_force_band(row["AttackForceType"])
                entry["barb_spawn_rate"] = int(number(row.get("SpawnRate"), 2))
                entry["barb_raid_units"] = attack_force_units(row)
            else:
                entry["barb_attack_units"] = attack_force_units(row)
    return projected


def ours_difficulties() -> dict[str, dict]:
    specs = load_ours("difficulties")
    bonus_units = sorted({unit for spec in specs.values() for unit in spec.get("ai_bonus_units") or {}})
    out = {}
    for name, spec in specs.items():
        entry = {"order": spec.get("order", 0)}
        yields = spec.get("ai_yield_pct") or {}
        for yield_name in HANDICAP_YIELDS:
            entry[f"ai_{yield_name}_pct"] = yields.get(yield_name, 0)
        for field in (
            "ai_combat_strength", "ai_xp_pct",
            "human_combat_strength", "human_xp_pct", "human_camp_gold",
            "human_garrison_loyalty",
        ):
            entry[field] = spec.get(field, 0)
        entry["ai_era_tech_boosts"] = entry["ai_era_civic_boosts"] = spec.get("ai_era_boosts", 0)
        for unit in bonus_units:
            entry[f"ai_bonus_{unit}"] = (spec.get("ai_bonus_units") or {}).get(unit, 0)
        entry["starting_buildings"] = {
            building["building"] + (":minor" if building.get("minor_only") else "")
            for building in spec.get("starting_buildings") or []
        }
        # The two scales are how `data/difficulties.json` spells the shipped
        # bands: game.rs `barbarian_raid_force_size` reads 0.5 / 1.0 / 1.5 as
        # one, three and five raiders, and `barbarian_phase` waits
        # `round(2 * barb_spawn_scale)` turns between spawns, which is the
        # table's `SpawnRate` of 2 through Emperor and 1 from Immortal.
        force = spec.get("barb_force_scale", 1.0)
        spawn = spec.get("barb_spawn_scale", 1.0)
        entry["barb_band"] = "low" if force <= 0.5 else "standard" if force <= 1.0 else "high"
        entry["barb_raid_units"] = 1 if force <= 0.5 else 3 if force <= 1.0 else 5
        entry["barb_spawn_rate"] = max(1, round(2 * spawn))
        out[name] = entry
    return out


# --- Engine constants named after GlobalParameters rows ----------------------
#
# `ENGINE_PARAMETERS` above is a hand-kept table. This half is discovered: a
# `const NAME: T = n;` in the engine whose NAME is a shipped `GlobalParameters`
# row is audited against that row without anyone copying it here, so a
# constant added under the shipped name (`BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY`,
# `BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP`) cannot drift from it in
# silence.
ENGINE_SOURCES = ("src/game.rs",)
ENGINE_CONSTANT = re.compile(
    r"^\s*(?:pub(?:\([a-z]+\))?\s+)?const\s+([A-Z][A-Z0-9_]+)\s*:\s*[a-z0-9]+\s*=\s*"
    r"(-?[0-9][0-9_]*(?:\.[0-9]+)?)\s*;",
    re.MULTILINE,
)


def ours_engine_constants(sources=ENGINE_SOURCES) -> dict[str, dict]:
    found = {}
    for relative in sources:
        text = (REPO / relative).read_text(encoding="utf-8")
        for name, raw in ENGINE_CONSTANT.findall(text):
            found[name] = {"value": number(raw.replace("_", ""))}
    return found


def project_engine_constants(database: Database) -> dict[str, dict]:
    return {row["Name"]: {"value": number(row.get("Value"))} for row in database.rows("GlobalParameters")}


def audit_engine_constants(database: Database) -> tuple[dict, dict]:
    """Both sides restricted to the names they share: the rest of the engine's
    constants are not claims about the database, and the rest of the database
    is not claims about the engine."""
    ours = ours_engine_constants()
    theirs = project_engine_constants(database)
    shared = set(ours) & set(theirs)
    return (
        {name: ours[name] for name in shared},
        {name: theirs[name] for name in shared},
    )


def load_ours(name: str) -> dict[str, dict]:
    return json.loads((REPO / "data" / f"{name}.json").read_text(encoding="utf-8"))


def ours_units() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("units").items():
        row = {field: entry.get(field, default) for field, default in UNIT_DEFAULTS.items()}
        # Air units carry their strike power in ``bombard_strength``; the game
        # database stores the same number in ``Bombard`` for bombers and in
        # ``RangedCombat`` for fighters, so both map onto the same fields.
        for gate in ("tech", "civic"):
            if entry.get(gate):
                row[gate] = entry[gate]
        out[name] = row
    return out


def ours_tree(name: str, key: str) -> dict[str, dict]:
    out = {}
    for entry_name, entry in load_ours(name).items():
        out[entry_name] = {
            "cost": entry.get("cost", 0),
            "era": entry.get("era", -1),
            "requires": set(entry.get("requires", [])),
            "random_prereqs": entry.get("random_prereqs", False),
            "random_costs": sorted(entry.get("random_costs", [])),
        }
        if name == "techs":
            out[entry_name]["barbarian_free"] = entry.get("barbarian_free", False)
    return out


# Rules CIVVIS hardcodes in the engine rather than in data. Each mirrors a
# specific site in src/: change one side, change the other.
ENGINE_HILLS = {"yield_delta": {"production": 1}, "move_cost": 2, "defense": 3}  # rules.rs tile_yields/move_cost, game.rs tile_defense_bonus


def ours_terrains() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("terrains").items():
        out[name] = {
            "yields": {k: v for k, v in entry.get("yields", {}).items() if v},
            "water": entry.get("water", False),
            "passable": entry.get("passable", True),
            "move_cost": entry.get("move_cost", 1),
        }
    out["hills"] = dict(ENGINE_HILLS)
    return out


def ours_features() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("features").items():
        row = {
            "yields": {k: v for k, v in entry.get("yields", {}).items() if v},
            "move_cost": entry.get("move_cost", 0),
            "impassable": entry.get("impassable", False),
            "natural_wonder": entry.get("natural_wonder", False),
            "volcano": entry.get("volcano", False),
            "stays_under_districts": entry.get("stays_under_districts", False),
            "blocks_district": entry.get("blocks_district", False),
            "defense": entry.get("defense", 0),
            "sight_through": entry.get("sight_through", 0),
            "chop": entry.get("chop", {}),
        }
        if entry.get("adjacent_yields"):
            row["adjacent_yields"] = entry["adjacent_yields"]
        out[name] = row
    return out


def lakes_are_coast(terrains: set) -> set:
    """CIVVIS spells lakes as their own terrain; the game's lake plots are
    coast-terrain rows, so a valid-terrain list treats the two as one."""
    return {"coast" if terrain == "lake" else terrain for terrain in terrains}


def ours_resources() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("resources").items():
        row = {
            "class": entry.get("class", "bonus"),
            "frequency": entry.get("frequency", 0),
            "sea_frequency": entry.get("sea_frequency", 0),
            "yields": {k: v for k, v in entry.get("yields", {}).items() if v},
            "terrain": lakes_are_coast(set(entry.get("terrain", []))),
            "feature": set(entry.get("feature", [])),
            "hills": entry.get("hills"),
        }
        for key in ("tech", "civic", "improvement"):
            if entry.get(key):
                row[key] = entry[key]
        row["harvest"] = entry.get("harvest")
        out[name] = row
    return out


def ours_improvements() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("improvements").items():
        row = {
            "yields": {k: v for k, v in entry.get("yields", {}).items() if v},
            "plunder": ours_plunder(entry),
            # The stock Resort has a site check even without a field in the base file.
            "min_appeal": entry.get("min_appeal", 4 if name == "seaside_resort" else -100),
            "tourism_from": next(
                (source for source, effect in TOURISM_EFFECTS.items() if entry.get("effects", {}).get(effect)), ""
            ),
            "housing": entry.get("housing", 0) * 2,
            "terrain": lakes_are_coast(set(entry.get("terrain", []))),
            # Civic-gated features (Lumber Mills on Rainforest behind
            # Mercantilism) are plain Improvement_ValidFeatures rows in the
            # shipped table; the gate itself is modifier-side.
            "feature": set(entry.get("feature", []))
            | set(entry.get("feature_after_civic", {})),
            "resources": set(entry.get("resources", [])),
            "builder_buildable": entry.get("builder_buildable", True)
            and not entry.get("unbuildable", False),
            "can_build_outside_territory": entry.get("can_build_outside_territory", False),
            "build_on_adjacent_plot": entry.get("build_on_adjacent_plot", False),
            "disaster_resistant": entry.get("disaster_resistant", False),
            "requires_flat": entry.get("requires_flat", False),
            "flat_terrain": set(entry.get("flat_terrain", [])),
            "requires_hills": entry.get("requires_hills", False),
            "hills_or_resource": entry.get("hills_or_resource", False),
            "hills_or_resource_or_feature": entry.get(
                "hills_or_resource_or_feature", False
            ),
            "hills_or_feature": entry.get("hills_or_feature", False),
        }
        for key in ("tech", "civic"):
            if entry.get(key):
                row[key] = entry[key]
        out[name] = row
    return out


def ours_buildings() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("buildings").items():
        row = {
            "cost": entry.get("cost", 0),
            "maintenance": entry.get("maintenance", 0),
            "housing": entry.get("housing", 0),
            "amenity": entry.get("amenity", 0),
            "citizen_slots": entry.get("citizen_slots", 0),
            "yields": {k: v for k, v in entry.get("yields", {}).items() if v},
            "regional_range": entry.get("regional_range", 0),
            "rock_concert_tourism": entry.get("effects", {}).get("rock_concert_tourism", 0),
            "not_pillaged": bool(entry.get("effects", {}).get("not_pillaged", 0)),
        }
        for key in (
            "tech",
            "civic",
            "district",
            "government_tier",
            "great_person_points",
            "great_work_slots",
        ):
            if entry.get(key):
                row[key] = entry[key]
        # The Palace is placed, never produced, and CIVVIS prices it
        # symbolically; the game's row carries a production cost no player
        # pays either.
        if name == "palace":
            del row["cost"]
        out[name] = row
    return out


# Effects that are not improvement yield grants live in the same file; the
# audit only claims the ones the game database can speak to.
def ours_improvement_upgrades() -> dict[str, dict]:
    known = set(load_ours("improvements"))
    tree = load_ours("tree_effects")
    out: dict[str, dict] = {}
    for node, effects in list(tree["techs"].items()) + list(tree["civics"].items()):
        kept = {
            effect: amount
            for effect, amount in effects.items()
            if any(
                effect == f"{improvement}_{yield_name}"
                for improvement in known
                for yield_name in YIELDS.values()
            )
        }
        if kept:
            out[node] = kept
    return out


def ours_wonders() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("wonders").items():
        effects = entry.get("effects", {})
        yields = {k: v for k, v in entry.get("yields", {}).items() if v}
        regional_range = entry.get("regional_range", 0)
        # Jebel Barkal's Faith is spelled as a regional effect pair; the game
        # spells the same rule as a building yield with a regional range.
        if effects.get("regional_faith"):
            yields["faith"] = yields.get("faith", 0) + effects["regional_faith"]
            regional_range = regional_range or effects.get("regional_faith_range", 0)
        row = {
            "cost": entry.get("cost", 0),
            "yields": yields,
            "housing": entry.get("housing", 0),
            "amenity": entry.get("amenity", 0),
            "regional_range": regional_range,
            "coast": entry.get("coast", False),
            "river": entry.get("river", False),
            "adjacent_mountain": entry.get("adjacent_mountain", False),
            "terrain": set(entry.get("terrain", [])),
            "feature": set(entry.get("feature", [])),
        }
        if entry.get("hills") is False:
            row["flat_only"] = True
        for key in (
            "tech",
            "civic",
            "adjacent_district",
            "adjacent_resource",
            "adjacent_improvement",
            "great_person_points",
            "great_work_slots",
        ):
            if entry.get(key):
                row[key] = entry[key]
        out[name] = row
    return out


def ours_policies() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("policies").items():
        replaces = entry.get("replaces", [])
        row = {
            "slot": entry.get("slot", "?"),
            "only_under": entry.get("only_under", ""),
            "replaces": [replaces] if isinstance(replaces, str) else sorted(replaces),
            "requires_great_person": entry.get("requires_great_person"),
        }
        if entry.get("civic"):
            row["civic"] = entry["civic"]
        out[name] = row
    return out


def ours_governments() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("governments").items():
        row = {
            "slots": entry.get("slots", {}),
            "influence_per_turn": entry.get("influence_per_turn", 0),
            "influence_threshold": entry.get("influence_threshold", 0),
            "envoys_per_threshold": entry.get("envoys_per_threshold", 0),
            "tourism_intolerance": entry.get("tourism_intolerance", 0),
        }
        if entry.get("civic"):
            row["civic"] = entry["civic"]
        out[name] = row
    return out


def ours_beliefs() -> dict[str, dict]:
    out = {}
    for belief_class, entries in load_ours("beliefs").items():
        for name in entries:
            out[name] = {"class": belief_class}
    return out


def ours_promotions() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("promotions").items():
        out[name] = {
            "class": entry.get("class", "?"),
            "tier": entry.get("tier", 0),
            "requires": set(entry.get("requires", [])),
        }
    return out


def ours_projects() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("projects").items():
        row = {
            "cost": entry.get("cost", 0),
            "repeatable": entry.get("repeatable", False),
        }
        if entry.get("cost_progression_max_pct"):
            row["cost_progression_max_pct"] = entry["cost_progression_max_pct"]
        for key in ("district", "tech", "completion_gpp", "ongoing_yields"):
            if entry.get(key):
                row[key] = entry[key]
        if entry.get("alternate_districts"):
            row["alternate_districts"] = set(entry["alternate_districts"])
        out[name] = row
    return out


def ours_districts() -> dict[str, dict]:
    out = {}
    for name, entry in load_ours("districts").items():
        row = {key: entry.get(key, 0) for key in ("cost", "maintenance", "appeal", "air_slots")}
        row["plunder"] = ours_plunder(entry)
        if entry.get("max_per_empire"):
            row["max_per_empire"] = entry["max_per_empire"]
        out[name] = row
    return out


# -------------------------------------------------------------------- auditing

# Entries CIVVIS deliberately does not model, or models under different rules.
# Anything listed here is excluded from the "missing" count so the report keeps
# measuring real gaps rather than known scope decisions.
IGNORED_PREFIXES = (
    "unit_",  # unresolved slugs (unit types that never lost their prefix)
)


def load_waivers() -> set[tuple[str, str, str]]:
    path = Path(__file__).resolve().parent / "fidelity_waivers.json"
    if not path.exists():
        return set()
    entries = json.loads(path.read_text(encoding="utf-8"))["waivers"]
    return {(entry["table"], entry["entry"], entry["field"]) for entry in entries}


WAIVERS = load_waivers()


def waived(table: str, entry: str, field: str) -> bool:
    return (
        (table, entry, field) in WAIVERS
        or (table, entry, "*") in WAIVERS
        or (table, "*", field) in WAIVERS
    )


# Tables whose rows are grants: a field on our side with no row on theirs is a
# grant the game does not make, and is reported rather than skipped.
STRICT_TABLES = {"ImprovementUpgrades"}

# CIVVIS intentionally scopes many tables to the content it models, so an
# unmatched row cannot be universally treated as a defect. Policies are
# different: a CIVVIS-only card is a selectable rules change that Gathering
# Storm does not offer. Treat its absence from the resolved source roster as a
# divergence instead of merely printing an easy-to-miss count in the report.
STRICT_ROW_TABLES = {"Policies"}
ROW_PRESENCE_FIELD = "row"


def compare(table: str, ours: dict[str, dict], theirs: dict[str, dict]) -> dict:
    divergences = []
    waived_count = 0
    for name in sorted(set(ours) & set(theirs)):
        for field, value in sorted(ours[name].items()):
            reference = theirs[name].get(field)
            if isinstance(value, set):
                if value == reference:
                    continue
                divergence = {
                    "table": table,
                    "entry": name,
                    "field": field,
                    "ours": sorted(value),
                    "theirs": sorted(reference or ()),
                }
            elif reference is None and table in STRICT_TABLES:
                # For a grant table the absence IS the reference: an effect
                # CIVVIS pays that the game never grants (Robotics paying
                # Pasture Production, which the game reserves for Replaceable
                # Parts) is a divergence, not an unmeasured field.
                divergence = {
                    "table": table,
                    "entry": name,
                    "field": field,
                    "ours": value,
                    "theirs": 0,
                }
            elif reference is None or value == reference:
                # A field the game database does not carry for this entry (or
                # that CIVVIS deliberately measures differently) is not
                # evidence either way.
                continue
            else:
                divergence = {
                    "table": table,
                    "entry": name,
                    "field": field,
                    "ours": value,
                    "theirs": reference,
                }
            if waived(table, name, field):
                waived_count += 1
            else:
                divergences.append(divergence)
    only_ours = sorted(set(ours) - set(theirs))
    if table in STRICT_ROW_TABLES:
        for name in only_ours:
            divergence = {
                "table": table,
                "entry": name,
                "field": ROW_PRESENCE_FIELD,
                "ours": "present",
                "theirs": "absent",
            }
            if waived(table, name, ROW_PRESENCE_FIELD):
                waived_count += 1
            else:
                divergences.append(divergence)
    return {
        "table": table,
        "compared": len(set(ours) & set(theirs)),
        "waived": waived_count,
        "only_ours": only_ours,
        "only_theirs": sorted(
            name for name in set(theirs) - set(ours) if not name.startswith(IGNORED_PREFIXES)
        ),
        "divergences": divergences,
    }


def tables_that_compared_nothing(results: list[dict]) -> list[str]:
    """Tables CIVVIS has rows for, none of which met a shipped one."""
    return [
        result["table"]
        for result in results
        if result["only_ours"] and not result["compared"]
    ]


def report(results: list[dict], install: Path) -> str:
    lines = ["# Rules-data fidelity audit", ""]
    # Verified rather than asserted: `refuse_a_reference_from_another_ruleset`
    # has already rejected anything that is not Gathering Storm, so by the time
    # a report exists this line is a statement about the reference in hand.
    lines.append(
        f"Reference: `{install}`{written(install)} (Gathering Storm load order, checked against "
        f"{len(GATHERING_STORM_SENTINELS)} expansion sentinels)."
    )
    lines.append("")
    if any(result["table"] == "Difficulties" for result in results):
        lines.append(
            "Difficulty projection: the unchanged combat scaling row uses the "
            "native readbacks of +0 to +4 from Prince to Deity in "
            "`docs/fidelity/native-difficulty-combat-2026-12-23.json` and "
            "`docs/fidelity/native-deity-combat-2026-11-05.json`; its raw XML "
            "projection is one lower at each. The unchanged yield rows use the "
            "step more a computer player's recorded yields show "
            "(`docs/fidelity/native-difficulty-yields-2026-12-24.json`). "
            "Combat experience has the same extra step, measured with ten-point awards "
            "(`docs/fidelity/native-difficulty-xp-2026-12-25.json`)."
        )
        lines.append("")
    lines.append("| Table | Compared | Divergent | Waived | Only in CIVVIS | Only in Civ VI |")
    lines.append("|---|---:|---:|---:|---:|---:|")
    for result in results:
        lines.append(
            "| {table} | {compared} | {divergent} | {waived} | {ours} | {theirs} |".format(
                table=result["table"],
                compared=result["compared"],
                divergent=len(result["divergences"]),
                waived=result["waived"],
                ours=len(result["only_ours"]),
                theirs=len(result["only_theirs"]),
            )
        )
    lines.append("")
    for result in results:
        if not result["divergences"]:
            continue
        lines.append(f"## {result['table']}")
        lines.append("")
        lines.append("| Entry | Field | CIVVIS | Civ VI |")
        lines.append("|---|---|---|---|")
        for divergence in result["divergences"]:
            lines.append(
                "| {entry} | {field} | {ours} | {theirs} |".format(
                    entry=divergence["entry"],
                    field=divergence["field"],
                    ours=divergence["ours"],
                    theirs=divergence["theirs"],
                )
            )
        lines.append("")
    return "\n".join(lines)


SKIP_NOTICE = "civ6_fidelity: SKIPPED, no Civilization VI gameplay database on this machine"


def skip_notice() -> str:
    """What `--check` says when it cannot check.

    Named, so a run that skipped cannot be read as a run that passed: the
    GitHub annotation form puts it in the job summary, and the plain line
    is what a terminal shows. A hosted runner has no install and no cache;
    the ratchet is a real number only on a fleet Mac.
    """
    looked = ", ".join(CACHE_DATABASE_PATHS)
    return f"::notice title=civ6_fidelity skipped::{SKIP_NOTICE} (looked in {looked})\n{SKIP_NOTICE}"


def audits(database: Database) -> list[tuple[str, dict, dict]]:
    """Every audited table: its name, CIVVIS's rows and the reference's."""
    return [
        ("Units", ours_units(), project_units(database)),
        ("Technologies", ours_tree("techs", "tech"), project_techs(database)),
        ("Civics", ours_tree("civics", "civic"), project_civics(database)),
        ("Buildings", ours_buildings(), project_buildings(database)),
        ("Districts", ours_districts(), project_districts(database)),
        ("Adjacency", ours_adjacency(), project_adjacency(database)),
        ("Boosts", ours_boosts(), project_boosts(database)),
        ("GoodyHuts", ours_goody_huts(), project_goody_huts(database)),
        ("Eras", ours_eras(), project_eras(database)),
        ("GreatPeople", ours_great_people(), project_great_people(database)),
        ("GlobalParameters", ours_parameters(), project_parameters(database)),
        ("EngineConstants", *audit_engine_constants(database)),
        ("Difficulties", ours_difficulties(), project_difficulties(database)),
        ("Maps", dict(ENGINE_MAP_SIZES), project_maps(database)),
        ("GreatWorkValues", dict(ENGINE_GREAT_WORKS), project_great_works(database)),
        ("Happinesses", ours_happiness(), project_happiness(database)),
        (
            "WorldCongress",
            congress.ours(load_ours("parameters")["world_congress"]),
            congress.project(database.tables),
        ),
        ("Routes", dict(ENGINE_ROUTES), project_routes(database)),
        ("WMDs", ours_wmds(), project_wmds(database)),
        ("RandomEvents", ours_random_events(), project_random_events(database)),
        ("Terrains", ours_terrains(), project_terrains(database)),
        ("Features", ours_features(), project_features(database)),
        ("Resources", ours_resources(), project_resources(database)),
        ("Improvements", ours_improvements(), project_improvements(database)),
        (
            "ImprovementUpgrades",
            ours_improvement_upgrades(),
            project_improvement_upgrades(database),
        ),
        ("Wonders", ours_wonders(), project_wonders(database)),
        ("Policies", ours_policies(), project_policies(database)),
        ("Governments", ours_governments(), project_governments(database)),
        ("Beliefs", ours_beliefs(), project_beliefs(database)),
        ("Promotions", ours_promotions(), project_promotions(database)),
        ("Projects", ours_projects(), project_projects(database)),
        (
            "Abilities",
            ability_values.ours_abilities(load_ours),
            ability_values.project_abilities(database.tables, ERAS, load_ours),
        ),
        (
            "UnitProductionCards",
            ability_values.ours_unit_production(load_ours),
            ability_values.project_unit_production(database.tables, ERAS),
        ),
    ]


def check_tree_effects(
    data_dir: Path = REPO / "data",
    modifiers: object | None = None,
) -> list[str]:
    """Audit ``data/tree_effects.json`` structurally and, when loaded, against Civ VI."""
    import civ6_modifiers

    if modifiers is None:
        return civ6_modifiers.check_tree_effects_structural(data_dir)
    return civ6_modifiers.check_tree_effects_database(modifiers, data_dir)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--civ6", help="path to the Civilization VI install")
    parser.add_argument(
        "--cache",
        nargs="?",
        const="",
        help=(
            "read the compiled gameplay database the game leaves in its Cache "
            "directory instead of an install; give a path or let it be found"
        ),
    )
    parser.add_argument("--json", help="write the full result set here")
    parser.add_argument("--out", help="write the markdown report here instead of stdout")
    parser.add_argument(
        "--check",
        action="store_true",
        help=(
            "the CI form: audit the compiled cache when this machine has one, "
            "otherwise print a named skip notice and pass"
        ),
    )
    parser.add_argument(
        "--max-divergences",
        "--max",
        dest="max_divergences",
        type=int,
        default=None,
        help="exit 1 when the divergence count exceeds this ratchet",
    )
    parser.add_argument("--table", action="append", help="limit the audit to these tables")
    args = parser.parse_args()

    audit_tree_effects = not args.table or "treeeffects" in {
        name.lower() for name in args.table
    }
    if audit_tree_effects and (problems := check_tree_effects(REPO / "data")):
        for problem in problems:
            print(f"FAIL: {problem}", file=sys.stderr)
        return 1

    if args.check and find_cache_database(args.cache or None) is None:
        print(skip_notice(), file=sys.stderr)
        return 0
    if args.cache is not None or args.check:
        cache = find_cache_database(args.cache or None)
        if cache is None:
            print(
                "no compiled gameplay database found; pass --cache <path>",
                file=sys.stderr,
            )
            return 2
        install = cache
        # The refusal is inside `load_cache_database` now, so this path gets it
        # for free and so does every other caller. `SystemExit` carries the
        # same exit code the explicit call used to return.
        database = load_cache_database(cache)
    else:
        install = find_install(args.civ6)
        database = load_database(install)
        # An install can be missing the expansion too — the DLC directories are
        # separate, and the load order simply has less to resolve.
        if (code := refuse_a_reference_from_another_ruleset(database, install)) != 0:
            return code

    pairs = audits(database)
    unaccounted = unaccounted_unit_columns(database.rows("Units"))
    if unaccounted:
        print(f"Units columns with no recorded answer: {unaccounted}", file=sys.stderr)
        return 1

    if audit_tree_effects:
        import civ6_modifiers

        loaded_modifiers = (
            civ6_modifiers.load_cache(install)
            if (args.cache is not None or args.check)
            else civ6_modifiers.load(install)
        )
        if problems := check_tree_effects(REPO / "data", loaded_modifiers):
            for problem in problems:
                print(f"FAIL: {problem}", file=sys.stderr)
            return 1

    if args.table:
        wanted = {name.lower() for name in args.table}
        pairs = [pair for pair in pairs if pair[0].lower() in wanted]

    results = [compare(*pair) for pair in pairs]
    total = sum(len(result["divergences"]) for result in results)

    text = report(results, install)
    if args.out:
        Path(args.out).write_text(text + "\n", encoding="utf-8")
    else:
        print(text)
    if args.json:
        Path(args.json).write_text(json.dumps(results, indent=2, default=list), encoding="utf-8")

    print(f"\n{total} divergent fields across {len(results)} tables", file=sys.stderr)
    # A table that compared nothing reports no divergences either. RandomEvents
    # did so for as long as its file was missing from FILE_PATTERN.
    if empty := tables_that_compared_nothing(results):
        print(f"FAIL: no row in common for: {', '.join(empty)}", file=sys.stderr)
        return 1
    if args.max_divergences is not None and total > args.max_divergences:
        print(
            f"FAIL: {total} divergences exceeds the ratchet of {args.max_divergences}",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
