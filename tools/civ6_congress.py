"""The World Congress of the game's database beside ours.

``data/parameters.json`` has when each resolution can be proposed and the amounts a
ruleset we play changes. What else a side does is in the engine, and ``IN_CODE`` says
it in the database's words: the audit holds it to the game, and a rules mod that
changes it stops the overlay.
"""

from __future__ import annotations

TABLES = {
    "Resolutions": "ResolutionType",
    "ResolutionEffects": "ResolutionEffectId",
    "DynamicModifiers": "ModifierType",
}

# `WC_RES_…`, where our name is not the rest of it.
NAMES = {
    "BORDER_CONTROL": "border_control_treaty",
    "DIPLOVICTORY": "world_leader",
    "HERITAGE_ORG": "heritage_organization",
    "LUXURY": "luxury_policy",
    "PUBLIC_WORKS": "public_works_program",
    "TRADE_TREATY": "trade_policy",
    "URBAN_DEVELOPMENT": "urban_development_treaty",
}
ERAS = (
    "ANCIENT", "CLASSICAL", "MEDIEVAL", "RENAISSANCE", "INDUSTRIAL", "MODERN", "ATOMIC",
    "INFORMATION", "FUTURE",
)
OPEN = "open"

# What a side's field is called, by the effect it is the amount of.
AMOUNTS = {
    "EFFECT_ADJUST_PLAYER_STRENGTH_MODIFIER": ("combat_strength", 1),
    # What is taken off the cost.
    "EFFECT_ADJUST_PLAYER_BUFF_UNIT_PRODUCTION_YIELD": ("soldier_cost_pct", -1),
    "EFFECT_ADJUST_GREAT_WORK_OBJECT_TOURISM_MODIFIER": ("work_tourism_pct", 1),
    "EFFECT_ADJUST_DISTRICT_BUILDING_PRODUCTION": ("district_building_production_pct", 1),
    "EFFECT_ADJUST_PLOT_PURCHASE_COST": ("tile_price_pct", 1),
}
# The three of Trade Policy, which pay Gold.
ROUTE_GOLD = {
    "EFFECT_ADJUST_TRADE_ROUTE_YIELD_FROM_OTHERS": "host_route_gold",
    "EFFECT_ADJUST_TRADE_ROUTE_YIELD_TO_OTHERS": "guest_route_gold",
    "EFFECT_ADJUST_TRADE_ROUTE_YIELD_FOR_INTERNATIONAL": "own_route_gold",
}
# Without an amount: these arguments, and the field that is true for them.
FLAGS = {
    ("EFFECT_ADJUST_GREAT_WORK_OBJECT_NO_TOURISM", "NoTourism=1"): "no_work_tourism",
    ("EFFECT_ADJUST_PLAYER_BAN_CITY_PRODUCTION", "BanDistrictBuildings=1"):
        "bans_district_buildings",
    ("EFFECT_ADJUST_ALL_DISTRICTS_CULTURE_BOMB", ""): "culture_bombs",
    ("EFFECT_TRADE_ROUTE_DISABLE", "Domestic=0 InternationalMajors=1 InternationalMinors=0"):
        "embargo",
}
IN_CODE = {
    "arms_control/a": ["ADJUST_GLOBAL_WMD_STOCKPILE"],
    "arms_control/b": ["ADJUST_GLOBAL_WMD_STOCKPILE Amount=0 TargetOnly=1"],
    "border_control_treaty/b": ["ADJUST_CITY_NO_CULTURE_BORDER_EXPANSION"],
    "deforestation_treaty/a": ["ADJUST_PLAYER_BAN_CHOP NoRemove=1"],
    "deforestation_treaty/b": ["ADJUST_PLAYER_ADD_CHOP_YIELD Amount=100 YieldType=YIELD_GOLD"],
    "espionage_pact/a": ["ADJUST_UNIT_SPY_OPERATION_CHANCE Amount=2"],
    "espionage_pact/b": ["CHANGE_UNIT_OPERATION_AVAILABILITY"],
    "global_energy_treaty/a": ["ADJUST_PLAYER_BAN_CITY_PRODUCTION"],
    "global_energy_treaty/b": ["ADJUST_BUILDING_PRODUCTION Amount=100"],
    "luxury_policy/a": ["ADJUST_PLAYER_NO_CAP_RESOURCE"],
    "luxury_policy/b": ["ADJUST_PLAYER_BAN_RESOURCE"],
    "migration_treaty/a": [
        "ADJUST_CITY_GROWTH Amount=20", "ADJUST_CITY_IDENTITY_PER_TURN Amount=-5",
    ],
    "migration_treaty/b": [
        "ADJUST_CITY_GROWTH Amount=-20", "ADJUST_CITY_IDENTITY_PER_TURN Amount=5",
    ],
    "patronage/a": ["ADJUST_GREAT_PERSON_POINTS_PERCENT Amount=100"],
    "patronage/b": ["ADJUST_NO_GREAT_PERSON_POINTS"],
    "public_relations/a": ["ADJUST_PLAYER_GRIEVANCE_GENERATION Amount=100"],
    "public_relations/b": ["ADJUST_PLAYER_GRIEVANCE_GENERATION Amount=-50"],
    "public_works_program/a": ["ADJUST_PROJECT_PRODUCTION Amount=100"],
    "public_works_program/b": ["ADJUST_PROJECT_PRODUCTION Amount=-50"],
    "sovereignty/a": ["ADJUST_PLAYER_TRADE_ROUTE_BY_CITY_STATE_BONUS_TYPE_MODIFIER Amount=100"],
    "sovereignty/b": ["ADJUST_PLAYER_SUZERAIN_BONUS_DISABLED"],
    "trade_policy/a": ["ADJUST_TRADE_ROUTE_CAPACITY Amount=1"],
    "world_ideology/a": ["ADJUST_GOVERNMENT_SLOTS Amount=1 GovernmentSlotType=SLOT_WILDCARD"],
    "world_ideology/b": ["ADJUST_GOVERNMENT_SLOTS Amount=-1 GovernmentSlotType=SLOT_WILDCARD"],
    "world_leader/a": ["ADJUST_PLAYER_DIPLOMATIC_VICTORY_POINTS Amount=2 VictoryResolution=1"],
    "world_leader/b": ["ADJUST_PLAYER_DIPLOMATIC_VICTORY_POINTS Amount=-2 VictoryResolution=1"],
    "world_religion/a": ["ADJUST_UNITS_RELIGIOUS_STRENGTH_BY_RELIGION_TYPE Amount=10"],
    "world_religion/b": ["ADJUST_RELIGION_ANYONE_CONDEMNS_FAVOR Amount=25"],
}
# What a player's panel says, not what happens.
WORDS = ("Tooltip",)


def blank() -> dict:
    """The sides of a resolution that does nothing."""
    amounts = [field for field, _ in AMOUNTS.values()] + list(ROUTE_GOLD.values())
    return {
        f"{side}/{field}": value
        for side in "ab"
        for field, value in (
            *((field, 0) for field in amounts),
            *((field, False) for field in FLAGS.values()),
            ("in_code", ""),
        )
    }


def ours(resolutions: dict[str, dict]) -> dict[str, dict]:
    """``world_congress`` of ``data/parameters.json``, a field for each amount."""
    rows = {}
    for name, entry in resolutions.items():
        row = blank() | {
            "from_era": entry.get("from_era", OPEN), "to_era": entry.get("to_era", OPEN),
        }
        for side in "ab":
            row |= {f"{side}/{field}": value for field, value in entry.get(side, {}).items()}
            row[f"{side}/in_code"] = "; ".join(IN_CODE.get(f"{name}/{side}", ()))
        rows[name] = row
    return rows


def project(tables: dict) -> dict[str, dict]:
    """The same rows from the game's database."""
    arguments: dict[str, dict[str, str]] = {}
    for (modifier, name), row in tables["ModifierArguments"].items():
        value = str(row.get("Value"))
        # The compiled database has 1 and 0 where the shipped files say true and false.
        value = {"true": "1", "false": "0"}.get(value.lower(), value)
        arguments.setdefault(modifier, {})[name] = value
    names, rows = {}, {}
    for (kind,), row in tables["Resolutions"].items():
        name = kind.removeprefix("WC_RES_")
        names[kind] = name = NAMES.get(name, name.lower())
        rows[name] = blank() | {
            field: ERAS.index(row[column].removeprefix("ERA_")) if row.get(column) else OPEN
            for field, column in (("from_era", "EarliestEra"), ("to_era", "LatestEra"))
        }
    in_code: dict[tuple[str, str], list[str]] = {}
    for effect in tables["ResolutionEffects"].values():
        name = names.get(effect["ResolutionType"])
        if name is None:
            continue
        side = "ab"[int(effect["WhichEffect"]) - 1]
        modifier = effect["ModifierId"]
        # One that hands another to the target.
        for argument in ("ModifierId", "Amount"):
            given = arguments.get(modifier, {}).get(argument)
            if (given,) in tables["Modifiers"]:
                modifier = given
                break
        kind = tables["Modifiers"][(modifier,)]["ModifierType"]
        what = tables["DynamicModifiers"][(kind,)]["EffectType"]
        given = {
            key: value for key, value in arguments.get(modifier, {}).items() if key not in WORDS
        }
        put(rows[name], side, what, given, in_code.setdefault((name, side), []))
    for (name, side), said in in_code.items():
        rows[name][f"{side}/in_code"] = "; ".join(sorted(said))
    return rows


def put(row: dict, side: str, what: str, given: dict[str, str], in_code: list[str]) -> None:
    said = " ".join(f"{key}={value}" for key, value in sorted(given.items()))
    if what in AMOUNTS and set(given) == {"Amount"}:
        field, scale = AMOUNTS[what]
        row[f"{side}/{field}"] += scale * int(given["Amount"])
    elif what in ROUTE_GOLD and given.get("YieldType") == "YIELD_GOLD":
        row[f"{side}/{ROUTE_GOLD[what]}"] += int(given["Amount"])
    elif (what, said) in FLAGS:
        row[f"{side}/{FLAGS[what, said]}"] = True
    else:
        in_code.append(f"{what.removeprefix('EFFECT_')} {said}".strip())


def write(entry: dict, path: str, value) -> bool:
    """Put one changed field into our row. False when only the engine has it."""
    side, _, field = path.rpartition("/")
    if field == "in_code":
        return False
    at = entry.setdefault(side, {}) if side else entry
    if value in (OPEN, 0, False):
        at.pop(field, None)
    else:
        at[field] = value
    if side and not at:
        del entry[side]
    return True
