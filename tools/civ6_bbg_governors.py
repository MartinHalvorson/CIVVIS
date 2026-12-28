"""Resolve the BBG governor trees whose promotions have engine implementations.

Keep the identifiers of the original Firaxis rows. BBG can change the effect
under an existing name, move its position or transfer it to another Governor.
"""

from contextlib import closing
from pathlib import Path
import sqlite3

<<<<<<< HEAD
import civ6_bbg_amani as amani
||||||| d807c327d0
=======
import civ6_bbg_ibrahim as ibrahim
>>>>>>> origin/main
import civ6_bbg_liang as liang
import civ6_bbg_moksha as moksha
import civ6_bbg_reyna as reyna


def titles(prefix, *names):
    return {"GOVERNOR_PROMOTION_" + prefix + key: name for key, name in names}


TREES = {
    "amani": ("GOVERNOR_THE_AMBASSADOR", amani.TITLES),
    "moksha": ("GOVERNOR_THE_CARDINAL", titles(
        "", ("CARDINAL_BISHOP", None), ("CARDINAL_CITADEL_OF_GOD", "citadel_of_god"),
        ("CARDINAL_PATRON_SAINT", "patron_saint"), ("CARDINAL_DIVINE_ARCHITECT", "divine_architect"),
        ("EDUCATOR_CONNOISSEUR", "connoisseur"), ("MERCHANT_CURATOR", "curator"),
    )),
    "ibrahim": (ibrahim.VIZIER, ibrahim.TITLES),
    "magnus": ("GOVERNOR_THE_RESOURCE_MANAGER", titles(
        "RESOURCE_MANAGER_", ("GROUNDBREAKER", None), ("EXPEDITION", "provision"),
        ("INDUSTRIALIST", "industrialist"), ("SURPLUS_LOGISTICS", "surplus_logistics"),
        ("BLACK_MARKETEER", "black_marketeer"), ("VERTICAL_INTEGRATION", "vertical_integration"),
    )),
    "reyna": ("GOVERNOR_THE_MERCHANT", {
        **titles("MERCHANT_", ("LAND_ACQUISITION", None), ("HARBORMASTER", "harbormaster"),
                 ("FORESTRY_MANAGEMENT", "forestry_management"), ("TAX_COLLECTOR", "tax_collector"),
                 ("CONTRACTOR", "contractor")),
        "BBG_GOVERNOR_PROMOTION_MANAGER": "foreign_exchange",
    }),
    "pingala": ("GOVERNOR_THE_EDUCATOR", {
        **titles("EDUCATOR_", ("LIBRARIAN", None), ("GRANTS", "grants"),
                 ("RESEARCHER", "researcher"), ("SPACE_INITIATIVE", "space_initiative")),
        "BBG_GOVERNOR_PROMOTION_EDUCATOR_CAMPUS_BUILDING_YIELDS": "campus_buildings",
        "BBG_GOVERNOR_PROMOTION_EDUCATOR_TRADE": "domestic_trade",
    }),
    "victor": ("GOVERNOR_THE_DEFENDER", titles(
        "", ("REDOUBT", None), ("GARRISON_COMMANDER", "garrison_commander"),
        ("DEFENSE_LOGISTICS", "defense_logistics"), ("EMBRASURE", "embrasure"),
        ("EDUCATOR_ARMS_RACE_PROPONENT", "arms_race_proponent"),
        ("AIR_DEFENSE_INITIATIVE", "air_defense_initiative"),
    )),
    "liang": ("GOVERNOR_THE_BUILDER", {
        **titles("", ("BUILDER_GUILDMASTER", None),
                 ("REINFORCED_INFRASTRUCTURE", "reinforced_materials"),
                 ("PARKS_RECREATION", "parks_and_recreation"),
                 ("ZONING_COMMISSIONER", "zoning_commissioner"),
                 ("WATER_WORKS", "water_works")),
        "BBG_AGRICULTURE_PROMOTION": "agriculture",
    }),
}

# A matching amount does not suffice. Match who receives it, the type of
# modifier, and every remaining argument, including the domestic route flag.
def effect(kind, **args):
    return "MODIFIER_" + kind, tuple(sorted(args.items()))


EFFECTS = {
    effect("SINGLE_CITY_RELIGION_PRESSURE"): "religious_pressure_pct",
    effect("CITY_ADJUST_CITY_YIELD_PER_DISTRICT", YieldType="YIELD_FAITH"): "specialty_district_faith",
    effect("SINGLE_CITY_ADJUST_CITY_YIELD_MODIFIER", YieldType="YIELD_CULTURE"): "culture_pct",
    effect("SINGLE_CITY_ADJUST_CITY_YIELD_PER_POPULATION", YieldType="YIELD_CULTURE"): "culture_per_pop",
    effect("SINGLE_CITY_ADJUST_ALL_DISTRICTS_PURCHASE_COST"): "district_purchase_discount_pct",
    effect("GOVERNOR_ADJUST_CAN_FAITH_PURCHASE_DISTRICTS", CanPurchase="1"): "faith_purchase_districts",
    **{
        ("BBG_MODIFIER_SINGLE_CITY_ADJUST_YIELD_MODIFIER_FROM_FAITH", (("YieldType", "YIELD_" + kind),)):
            kind.lower() + "_from_faith_pct" for kind in ("SCIENCE", "CULTURE")
    },
    effect("CITY_ADJUST_RESOURCE_HARVEST_BONUS"): "harvest_pct",
    effect("SINGLE_CITY_ADJUST_CITY_GROWTH"): "growth_pct",
    effect("CITY_ADJUST_SETTLER_CONSUME_POPULATION", Enabled="0"): "settler_no_population",
    effect("SINGLE_CITY_ADJUST_BUILDING_PRODUCTION", DistrictType="DISTRICT_INDUSTRIAL_ZONE"):
        "industrial_zone_building_production_pct",
    effect("SINGLE_CITY_ADJUST_BUILDING_PRODUCTION_MODIFIER", IsWonder="0"): "building_production_pct",
    effect("SINGLE_CITY_ADJUST_DISTRICT_PRODUCTION_MODIFIER"): "all_district_production_pct",
    effect("SINGLE_CITY_ADJUST_UNIT_PRODUCTION_MODIFIER"): "unit_production_pct",
    effect("GOVERNOR_ADJUST_RESOURCE_POWER_PROVIDED_GOVERNOR"): "power_per_resource_bonus",
    effect("CITY_ADJUST_ALLOWED_INCOMING_REGIONAL_STACKING", YieldType="YIELD_PRODUCTION"):
        "regional_industry_all",
    effect("CITY_INCREASE_GREAT_PERSON_POINT_BONUS"): "great_people_pct",
    effect("CITY_DISTRICTS_ADJUST_DISTRICT_HOUSING"): "district_housing",
    effect("CITY_DISTRICTS_ADJUST_DISTRICT_AMENITY"): "district_amenity",
    effect("CITY_ADJUST_ALLOWED_IMPROVEMENT", ImprovementType="IMPROVEMENT_CITY_PARK"): "city_park",
    effect("GOVERNOR_ADJUST_PREVENET_STRUCTURAL_DAMAGE", Prevent="1"): "disaster_immunity",
    effect("SINGLE_CITY_ADJUST_CITY_YIELD_MODIFIER", YieldType="YIELD_SCIENCE"): "science_pct",
    effect("SINGLE_CITY_ADJUST_CITY_YIELD_PER_POPULATION", YieldType="YIELD_SCIENCE"): "science_per_pop",
    effect("SINGLE_CITY_ADJUST_SPACE_RACE_PROJECTS_PRODUCTION"): "space_project_production_pct",
    **{
        effect("SINGLE_CITY_ADJUST_TRADE_ROUTE_YIELD_TO_OTHERS", Domestic="1", YieldType="YIELD_" + kind):
            "incoming_trade_" + kind.lower() for kind in ("FOOD", "PRODUCTION", "SCIENCE", "CULTURE")
    },
    **{
        effect("BUILDING_YIELD_CHANGE", BuildingType="BUILDING_" + building, YieldType="YIELD_SCIENCE"):
            building.lower() + "_science" for building in ("LIBRARY", "UNIVERSITY", "RESEARCH_LAB")
    },
    **{
        effect("BUILDING_YIELD_CHANGE", BuildingType="BUILDING_" + building, YieldType="YIELD_PRODUCTION"):
            building.lower() + "_production" for building in ("FACTORY", "WORKSHOP")
    },
    effect("PLAYER_CITIES_ADJUST_INNER_DEFENSE"): "garrison_strength",
    effect("CITY_ADJUST_CITY_COMBAT_BONUS"): "city_unit_defense",
    effect("GOVERNOR_ADJUST_GOVERNOR_IDENTITY_PRESSURE", DomesticCities="1"): "nearby_city_loyalty",
    effect("CITY_ADJUST_ATTACKS_PER_TURN"): "city_extra_strike",
    effect("CITY_ADJUST_SIEGE_PROTECTION", Protected="1"): "city_siege_immunity",
    effect("CITY_ADJUST_AIR_DEFENSE_BONUS"): "air_defense",
    effect("CITY_TRAINED_UNITS_ADJUST_GRANT_EXPERIENCE"): "military_free_promotion",
    effect("CITY_ADJUST_STRATEGIC_RESOURCE_REQUIREMENT_MODIFIER"): "strategic_resource_discount_pct",
}
PROJECTS = {
    effect("SINGLE_CITY_ADJUST_PROJECT_PRODUCTION", ProjectType="PROJECT_" + key)
    for key in ("MANHATTAN_PROJECT", "OPERATION_IVY", "BUILD_NUCLEAR_DEVICE", "BUILD_THERMONUCLEAR_DEVICE")
}
PLANTS = {
    effect("BUILDING_YIELD_CHANGE", BuildingType="BUILDING_" + plant, YieldType="YIELD_PRODUCTION")
    for plant in ("POWER_PLANT", "FOSSIL_FUEL_POWER_PLANT", "COAL_POWER_PLANT")
}


def effects(db, title, *, expanded):
<<<<<<< HEAD
    diplomat = [] if title in amani.TITLES else None
||||||| d807c327d0
=======
    merchant = reyna.expected(db, title) if title in TREES["reyna"][1] else None
>>>>>>> origin/main
    cardinal = {}
    result, plants, projects = {}, {}, {}
    plots = {}
    vizier = [] if title in ibrahim.TITLES else None
    for modifier, kind, owner, subject in db.execute("""
            SELECT m.ModifierId, ModifierType, OwnerRequirementSetId, SubjectRequirementSetId
            FROM GovernorPromotionModifiers AS a JOIN Modifiers AS m USING (ModifierId)
            WHERE GovernorPromotionType = ?""", (title,)):
        # The Expanded leader and RHAI layers have their own checks. Neither
        # of these conditional grants is a general ability of a Governor.
        if expanded and ((modifier.startswith("RH_GOV_") and subject == "RH_AI_ANCIENT_ONLY_REQ_S")
                         or (modifier.startswith("BBG_AUSTRIA_GOV_")
                             and owner == "BBG_PLAYER_IS_LEADER_MER_MARIA_THERESA_REQSET")):
            continue
        args = dict(db.execute("SELECT Name, Value FROM ModifierArguments WHERE ModifierId = ?",
                               (modifier,)))
        # The reconstructed stock database can retain XML booleans.
        args = {key: {"true": "1", "false": "0"}.get(str(val), str(val))
                for key, val in args.items()}
<<<<<<< HEAD
        if diplomat is not None:
            if owner:
                raise ValueError(f"unexpected owner condition for {modifier}")
            diplomat.append((kind, subject, tuple(sorted(args.items()))))
||||||| d807c327d0
=======
        if vizier is not None:
            if owner:
                raise ValueError(f"unexpected owner condition for {modifier}")
            vizier.append((kind, subject, tuple(sorted(args.items()))))
>>>>>>> origin/main
            continue
        if not owner and liang.collect(db, title, kind, subject, args, plots):
            continue
        if not owner and moksha.collect(db, title, kind, subject, args, cardinal):
            continue
        if merchant is not None:
            reyna.collect(merchant, result, kind, owner, subject, args)
            continue
        raw = args.pop("Amount", None)
        key = kind, tuple(sorted(args.items()))
        if owner or subject or (key not in EFFECTS and key not in PLANTS and key not in PROJECTS):
            raise ValueError(f"{title}: unsupported {modifier} {key} {owner} {subject}")
        switch = EFFECTS.get(key) in {
            "settler_no_population", "regional_industry_all", "faith_purchase_districts",
            "city_park", "disaster_immunity", "city_siege_immunity",
        }
        if switch != (raw is None):
            raise ValueError(f"{title}: unexpected or missing Amount for {modifier}")
        amount = 1 if switch else int(raw)
        if key in PROJECTS:
            if key in projects:
                raise ValueError(f"{title}: duplicate project")
            projects[key] = amount
            continue
        if key in PLANTS:
            if key in plants:
                raise ValueError(f"{title}: duplicate power plant")
            plants[key] = amount
            continue
        name = EFFECTS[key]
        if name == "military_free_promotion":
            if amount != -1:
                raise ValueError(f"{title}: expected a full promotion")
            amount = 1
        if name in result:
            raise ValueError(f"{title}: duplicate {name}")
        result[name] = amount
<<<<<<< HEAD
    if diplomat is not None:
        return amani.check(db, title, diplomat)
||||||| d807c327d0
=======
    if vizier is not None:
        return ibrahim.check(db, title, vizier)
    if merchant:
        raise ValueError(f"{title}: missing Reyna modifiers {merchant}")
>>>>>>> origin/main
    result.update(moksha.combine(title, cardinal))
    if projects or title == "GOVERNOR_PROMOTION_EDUCATOR_ARMS_RACE_PROPONENT":
        if projects.keys() != PROJECTS or len(set(projects.values())) != 1:
            raise ValueError(f"{title}: nuclear projects differ")
        result["nuclear_armament_production_pct"] = next(iter(projects.values()))
    if plants:
        if plants.keys() != PLANTS or len(set(plants.values())) != 1:
            raise ValueError(f"{title}: power plants differ")
        result["power_plant_production"] = next(iter(plants.values()))
    result.update(liang.combine(title, plots))
    if not result:
        raise ValueError(f"{title}: missing modifiers")
    return result


def project(db, *, expanded=False):
    base, = db.execute("SELECT Value FROM GlobalParameters WHERE Name = 'GOVERNOR_BASE_TURNS_TO_ESTABLISH'").fetchone()
    rows = {}
    for name, (kind, ids) in TREES.items():
        loyalty, strength = db.execute(
            "SELECT IdentityPressure, TransitionStrength FROM Governors WHERE GovernorType = ?", (kind,)
        ).fetchone()
        row = {"establish_turns": int(base) * 100 // strength, "promotions": {}}
        nodes = db.execute("""
            SELECT GovernorPromotion, Level, BaseAbility FROM GovernorPromotionSets
            JOIN GovernorPromotions ON GovernorPromotionType = GovernorPromotion
            WHERE GovernorType = ?""", (kind,)).fetchall()
        if {key for key, _, _ in nodes} != ids.keys():
            raise ValueError(f"{kind}: changed promotion list")
        for key, level, own in nodes:
            awards = effects(db, key, expanded=expanded)
            if bool(own) != (ids[key] is None):
                raise ValueError(f"{key}: base promotion changed")
            if own:
                row["effects"] = {"loyalty": loyalty, **awards}
                continue
            # Firaxis treats the prerequisites as alternatives. Grants also
            # lists two other titles, but Librarian alone unlocks it.
            needed = {pre for pre, in db.execute("""
                SELECT PrereqGovernorPromotion FROM GovernorPromotionPrereqs
                WHERE GovernorPromotionType = ?""", (key,))}
            # The cache has no deletion cascades. BBG deletes Aquaculture
            # itself, and the resolved game removes this old edge as well.
            if not expanded and key == "GOVERNOR_PROMOTION_WATER_WORKS":
                if not db.execute("""SELECT 1 FROM GovernorPromotions
                        WHERE GovernorPromotionType='GOVERNOR_PROMOTION_AQUACULTURE'""").fetchone():
                    needed.discard("GOVERNOR_PROMOTION_AQUACULTURE")
            item = {"tier": level, "effects": awards}
            # Grants still includes an obsolete reference to a title
            # transferred to Moksha. A direct path from the base title
            # takes precedence over any of these redundant alternatives.
            if any(ids.get(pre, "") is None for pre in needed):
                needed.clear()
            if missing := needed - ids.keys():
                raise ValueError(f"{key}: unknown prerequisites {missing}")
            if needed:
                item["requires"] = sorted(ids[pre] for pre in needed)
            row["promotions"][ids[key]] = item
        rows[name] = row
    return rows


def apply(path: Path, governors: dict):
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        for name, row in project(db).items():
            governors[name].update(row)
