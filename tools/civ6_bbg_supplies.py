"""League strategic supplies paid by completed buildings."""

import civ6_ability_values as ability_values
import civ6_fidelity as fidelity

IMPORT = "MODIFIER_PLAYER_ADJUST_FREE_RESOURCE_IMPORT_EXTRACTION"
EXTRACT = "MODIFIER_SINGLE_CITY_ADJUST_FREE_RESOURCE_EXTRACTION"
SUPPLIES = {
    "BARRACKS": {"IRON": 2},
    "BASILIKOI_PAIDES": {"IRON": 2},
    "STABLE": {"HORSES": 2},
    "ORDU": {"HORSES": 2},
    "ARMORY": {"NITER": 2},
    "MILITARY_ACADEMY": {"OIL": 2},
    "SHIPYARD": {"COAL": 1},
    "SEAPORT": {"COAL": 1, "OIL": 1},
    "HANGAR": {"ALUMINUM": 1},
    "AIRPORT": {"ALUMINUM": 1, "URANIUM": 1},
    "GOV_CONQUEST": {name: 2 for name in ("HORSES", "IRON", "NITER", "COAL", "OIL", "ALUMINUM", "URANIUM")},
}


# ``Game::league_base_income``: one of each a turn, for all the major leaders.
EVERY_PLAYER = ("ALUMINUM", "COAL", "NITER", "OIL", "URANIUM")


def everybody(tables):
    """Fail unless every major leader has these grants and no other of their kind."""
    shared = {key for trait, key in tables["TraitModifiers"] if trait == "TRAIT_LEADER_MAJOR_CIV"}
    found = {}
    for key in sorted(shared):
        details = ability_values.circumstances(tables, key, set())
        if details["type"] in (IMPORT, EXTRACT):
            found[key] = details
    expected = {
        f"{resource}_BASE_AMOUNT_MODIFIER": {
            "type": IMPORT, "once": ("0", "0"), "for whom": None,
            "to what": (None, (("REQUIREMENT_PLAYER_HAS_RESOURCE_VISIBILITY", "0",
                                (("ResourceType", "RESOURCE_" + resource),), None),)),
            "arguments": [("Amount", "1"), ("ResourceType", "RESOURCE_" + resource)],
        }
        for resource in EVERY_PLAYER
    }
    if found != expected:
        differ = sorted(key for key in found.keys() | expected.keys() if found.get(key) != expected.get(key))
        raise ValueError(f"Different resources for every player: {differ}")
    return len(found)


def apply(tables, buildings):
    expected = {}
    for building, resources in SUPPLIES.items():
        for resource, amount in resources.items():
            kind = EXTRACT if building in ("AIRPORT", "HANGAR") else IMPORT
            visible = ("REQUIREMENT_PLAYER_HAS_RESOURCE_VISIBILITY", "0",
                       (("ResourceType", "RESOURCE_" + resource),), None)
            unconditional = building == "AIRPORT" and resource == "ALUMINUM"
            expected["BUILDING_" + building, "RESOURCE_" + resource] = {
                "type": kind, "once": ("0", "0"), "for whom": None,
                "to what": None if unconditional else (None, (visible,)),
                "arguments": [("Amount", str(amount)), ("ResourceType", "RESOURCE_" + resource)],
            }
    found = {}
    for host, key in tables["BuildingModifiers"]:
        if host == "BUILDING_JEBEL_BARKAL":  # a wonder with its own Iron grant
            continue
        if tables["Modifiers"].get((key,), {}).get("ModifierType") not in (IMPORT, EXTRACT):
            continue
        details = ability_values.circumstances(tables, key, set())
        row = (host, dict(details["arguments"]).get("ResourceType"))
        if row in found or details != expected.get(row):
            raise ValueError(f"Different strategic supply from {key} on {host}")
        found[row] = details
    if missing := expected.keys() - found.keys():
        raise ValueError(f"Missing league building supplies: {sorted(missing)}")
    for (host, resource), row in found.items():
        name = fidelity.slug(host, "BUILDING_")
        effect = resource.removeprefix("RESOURCE_").lower() + "_per_turn"
        if row["to what"] is None:
            effect = "free_" + effect
        buildings[name].setdefault("effects", {})[effect] = int(dict(row["arguments"])["Amount"])
    return len(found)
