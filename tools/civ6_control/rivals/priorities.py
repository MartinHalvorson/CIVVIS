"""Compile the playbooks into Civ VI's native, additive AI lists.

Keys are also the Lua decisions. Values use the units of each native system:
Yields and PseudoYields adjust valuation, while a named tech, district, etc.
is a preference (Favored=1, Value=0). No change to a yield, cost or bonus.
"""

from __future__ import annotations

# Only attach a list while its narrow objective is active. In particular a
# contested Prophet, an established religion and an emergency at home should
# never all ask the same city for different kinds of religious investment.
PRIORITIES = {
    "FOUND": {
        "Yields": {"FAITH": 35},
        "PseudoYields": {"GPP_PROPHET": 90, "DISTRICT": 12},
        "Technologies": ("ASTROLOGY",),
        "Districts": ("HOLY_SITE",),
        "Buildings": ("SHRINE",),
        "Projects": ("ENHANCE_DISTRICT_HOLY_SITE",),
    },
    "TEMPLE": {
        "Yields": {"FAITH": 35, "CULTURE": 15},
        "Civics": ("THEOLOGY",),
        "Districts": ("HOLY_SITE",),
        "Buildings": ("SHRINE", "TEMPLE", "MAHABODHI_TEMPLE"),
        "PseudoYields": {"GPP_PROPHET": -75, "UNIT_RELIGIOUS": 25},
    },
    "SPREAD": {
        "Yields": {"FAITH": 50},
        "PseudoYields": {"UNIT_RELIGIOUS": 65, "RELIGIOUS_CONVERT_EMPIRE": 85},
        "Units": {"APOSTLE": 1, "MISSIONARY": 1},
        "Civics": ("REFORMED_CHURCH",),
        "Buildings": ("TEMPLE",),
    },
    "STAGE": {
        "Yields": {"CULTURE": 25},
        "PseudoYields": {"GPP_WRITER": 45, "GREATWORK_WRITING": 35},
        "Civics": ("DRAMA_POETRY",),
        "Districts": ("THEATER",),
        "Buildings": ("MONUMENT", "AMPHITHEATER"),
    },
    "TOUR": {
        "Yields": {"CULTURE": 25, "FAITH": 15},
        "PseudoYields": {"TOURISM": 65, "GPP_ARTIST": 35, "GPP_MUSICIAN": 35,
                         "UNIT_ARCHAEOLOGIST": 30, "GREATWORK_MUSIC": 35, "GREATWORK_ARTIFACT": 35},
        "Technologies": ("PRINTING", "FLIGHT", "RADIO", "COMPUTERS"),
        "Civics": ("HUMANISM", "NATURAL_HISTORY", "CONSERVATION", "CULTURAL_HERITAGE", "SOCIAL_MEDIA"),
        "Buildings": ("MUSEUM_ART", "MUSEUM_ARTIFACT", "BROADCAST_CENTER"),
        "Units": {"NATURALIST": 1, "ROCK_BAND": 1},
    },
    "CAMPUS": {
        "Yields": {"SCIENCE": 30, "PRODUCTION": 10},
        "PseudoYields": {"GPP_SCIENTIST": 40, "TECHNOLOGY": 15},
        "Technologies": ("WRITING", "EDUCATION", "SCIENTIFIC_THEORY"),
        "Districts": ("CAMPUS",),
        "Buildings": ("LIBRARY", "UNIVERSITY", "RESEARCH_LAB"),
    },
    "INDUSTRY": {
        "Yields": {"PRODUCTION": 25, "SCIENCE": 25},
        "PseudoYields": {"GPP_ENGINEER": 35, "GPP_SCIENTIST": 25},
        "Districts": ("INDUSTRIAL_ZONE", "CAMPUS"),
        "Buildings": ("WORKSHOP", "FACTORY", "UNIVERSITY", "RESEARCH_LAB"),
        "Technologies": ("APPRENTICESHIP", "INDUSTRIALIZATION", "CHEMISTRY", "ROCKETRY"),
    },
    "LAUNCH": {
        "Yields": {"PRODUCTION": 35, "SCIENCE": 20},
        "PseudoYields": {"SPACE_RACE": 90, "GPP_ENGINEER": 25, "WONDER": -30},
        "Technologies": ("SATELLITES", "NANOTECHNOLOGY", "SMART_MATERIALS", "OFFWORLD_MISSION"),
        "Projects": ("LAUNCH_EARTH_SATELLITE", "LAUNCH_MOON_LANDING", "LAUNCH_MARS_BASE",
                     "LAUNCH_MARS_REACTOR", "LAUNCH_MARS_HABITATION", "LAUNCH_MARS_HYDROPONICS",
                     "LAUNCH_EXOPLANET_EXPEDITION"),
    },
    "ENVOYS": {
        "Yields": {"CULTURE": 20, "GOLD": 15},
        "PseudoYields": {"INFLUENCE": 45, "UNIT_EXPLORER": 25, "DIPLOMATIC_BONUS": 15},
        "Civics": ("POLITICAL_PHILOSOPHY", "DIPLOMATIC_SERVICE"),
        "Districts": ("DIPLOMATIC_QUARTER",),
        "Buildings": ("CONSULATE", "CHANCERY", "APADANA"),
    },
    "CONGRESS": {
        "Yields": {"CULTURE": 20, "GOLD": 15},
        "PseudoYields": {"INFLUENCE": 40, "DIPLOMATIC_FAVOR": 65, "DIPLOMATIC_VICTORY_POINT": 80},
        # The Quarter and its buildings often unlock after the ENVOYS phase.
        "Districts": ("HARBOR", "DIPLOMATIC_QUARTER"),
        "Buildings": ("POTALA_PALACE", "MAHABODHI_TEMPLE", "CONSULATE", "CHANCERY"),
        "Civics": ("CIVIL_ENGINEERING", "GLOBAL_WARMING_MITIGATION"),
        "Technologies": ("ASTRONOMY", "SEASTEADS"),
        "Projects": ("SEND_AID", "CARBON_RECAPTURE"),
    },
    "STATUE": {
        "Yields": {"PRODUCTION": 30, "CULTURE": 15},
        "PseudoYields": {"DIPLOMATIC_VICTORY_POINT": 85, "DIPLOMATIC_FAVOR": 55},
        "Buildings": ("STATUE_LIBERTY",),
    },
    "MUSTER": {
        "Yields": {"PRODUCTION": 25, "SCIENCE": 10},
        "PseudoYields": {"UNIT_COMBAT": 35, "GPP_GENERAL": 25, "STANDING_ARMY_NUMBER": 25},
        "Technologies": ("ARCHERY", "BRONZE_WORKING", "IRON_WORKING", "MASONRY"),
        "UnitPromotionClasses": {"RANGED": 25, "MELEE": 15},
        "Units": {"BATTERING_RAM": 1},
    },
    "SIEGE": {
        "Yields": {"PRODUCTION": 20, "GOLD": 10},
        "PseudoYields": {"CITY_ORIGINAL_CAPITAL": 75, "CITY_BASE": 20, "GPP_GENERAL": 25,
                         "UNIT_COMBAT": 20, "UNIT_AIR_COMBAT": 30},
        "AiOperationTypes": {"CITY_ASSAULT": 1},
        "UnitPromotionClasses": {"SIEGE": 40, "HEAVY_CAVALRY": 20},
        "Technologies": ("ENGINEERING", "METAL_CASTING", "STEEL", "ADVANCED_FLIGHT"),
    },
    "AIR": {
        "Yields": {"PRODUCTION": 25},
        "PseudoYields": {"UNIT_AIR_COMBAT": 70, "CITY_ORIGINAL_CAPITAL": 75},
        "Districts": ("AERODROME",),
        "Buildings": ("HANGAR", "AIRPORT"),
        "Units": {"BOMBER": 1, "JET_BOMBER": 1},
        "Technologies": ("ADVANCED_FLIGHT", "STEALTH_TECHNOLOGY"),
    },
    "SCORE": {
        "Yields": {"CULTURE": 20, "PRODUCTION": 15, "SCIENCE": 15},
        "PseudoYields": {"WONDER": 25, "DISTRICT": 25, "GPP_WRITER": 20, "HAPPINESS": 20},
        "Districts": ("THEATER", "CAMPUS"),
    },
    # Shared responses. These are selected separately from the long-term plan.
    "EXPAND": {
        "Yields": {"FOOD": 15, "PRODUCTION": 10},
        "PseudoYields": {"UNIT_SETTLER": 55, "IMPROVEMENT": 20, "WONDER": -25},
        "Units": {"SETTLER": 1},
    },
    # On the defensive (28 to 43% of all turns after turn 60) soldiers and walls took up to a third of all Production, and few
    # wars end with a city taken.
    "GUARD": {
        "Yields": {"PRODUCTION": 30},
        "PseudoYields": {"UNIT_COMBAT": 30, "STANDING_ARMY_VALUE": 15, "UNIT_SETTLER": -65, "WONDER": -70},
        "Buildings": ("WALLS", "CASTLE", "STAR_FORT"),
        "Technologies": ("ARCHERY", "MASONRY", "MACHINERY"),
        "UnitPromotionClasses": {"RANGED": 35},
    },
    "TRADE": {
        "Yields": {"GOLD": 15},
        "PseudoYields": {"UNIT_TRADE": 60},
        "Units": {"TRADER": 1},
    },
    "CREDIT": {
        "Yields": {"GOLD": 35},
        "PseudoYields": {"UNIT_TRADE": 40, "IMPROVEMENT": 15},
        "Districts": ("COMMERCIAL_HUB", "HARBOR"),
        "Buildings": ("MARKET", "LIGHTHOUSE"),
    },
    "FLEET": {
        "PseudoYields": {"UNIT_NAVAL_COMBAT": 55, "GPP_ADMIRAL": 25},
        "Technologies": ("SAILING", "SHIPBUILDING", "CARTOGRAPHY", "SQUARE_RIGGING"),
        "Districts": ("HARBOR",),
        "UnitPromotionClasses": {"NAVAL_RANGED": 25},
    },
    "DENY_SPACE": {
        "PseudoYields": {"UNIT_SPY": 65, "TECHNOLOGY": 20},
        "Civics": ("DIPLOMATIC_SERVICE", "COLD_WAR"),
        "Units": {"SPY": 1},
    },
    "DENY_FAITH": {
        "Yields": {"FAITH": 30},
        # As much as SPREAD: Apostles and Missionaries win cities back and fight
        # the ones that come. Asking for less of that (CONVERT_EMPIRE -100) to get
        # Inquisitors instead got nothing in a trial game: a founder with 96 Faith a
        # turn bought no unit from turn 106 on, saved 1,070 Faith and lost on turn 119.
        "PseudoYields": {"UNIT_RELIGIOUS": 65, "RELIGIOUS_CONVERT_EMPIRE": 85},
        "Units": {"INQUISITOR": 1, "APOSTLE": 1, "MISSIONARY": 1},
        "Buildings": ("TEMPLE",),
    },
    "DENY_VOTE": {
        "PseudoYields": {"DIPLOMATIC_FAVOR": 75, "INFLUENCE": 35},
        "Buildings": ("STATUE_LIBERTY", "POTALA_PALACE"),
        "Projects": ("SEND_AID", "CARBON_RECAPTURE"),
    },
    "DENY_TOUR": {
        "Yields": {"CULTURE": 30},
        "PseudoYields": {"GPP_WRITER": 20, "GPP_ARTIST": 20},
        "Districts": ("THEATER",),
        "Buildings": ("MONUMENT", "AMPHITHEATER"),
    },
    # Append new conditions to preserve the numbers in older saves.
    "SCREEN": {
        "PseudoYields": {"UNIT_COMBAT": 20, "STANDING_ARMY_VALUE": 15},
        "UnitPromotionClasses": {"RANGED": 20},
        "Buildings": ("WALLS",),
        "Technologies": ("ARCHERY", "MASONRY"),
        "Projects": ("REPAIR_OUTER_DEFENSES",),
    },
    "PORT": {
        "Yields": {"PRODUCTION": 35, "SCIENCE": 15},
        "PseudoYields": {"DISTRICT": 25, "SPACE_RACE": 75, "WONDER": -45},
        "Districts": ("SPACEPORT",),
        "Technologies": ("SATELLITES",),
    },
    "RESEARCH": {
        "Yields": {"SCIENCE": 45, "PRODUCTION": 15},
        "PseudoYields": {"TECHNOLOGY": 35, "GPP_SCIENTIST": 35, "WONDER": -35},
        "Technologies": ("SATELLITES", "NANOTECHNOLOGY", "SMART_MATERIALS", "OFFWORLD_MISSION"),
        "Buildings": ("UNIVERSITY", "RESEARCH_LAB"),
        "Projects": ("ENHANCE_DISTRICT_CAMPUS",),
    },
    "LASER": {
        "Yields": {"PRODUCTION": 45},
        "PseudoYields": {"SPACE_RACE": 100, "WONDER": -60, "UNIT_SETTLER": -65},
        "Projects": ("TERRESTRIAL_LASER", "ORBITAL_LASER"),
    },
    # Wanting a Settler (EXPAND) is not enough. Civ VI runs one settling party
    # at a time (`OP_SETTLE` 1) and asks more of a site for every city owned
    # (from 30, up 3 a city). These are the numbers its own expansionist leaders
    # and its rapid expansion strategy relax, by about as much. It runs beside
    # the plan and its response, so a Settler on the road keeps its site when
    # the city that built it turns to something else.
    "SETTLE": {
        "SettlementPreferences": {"MIN_VALUE_NEEDED": -20, "ADDITIONAL_VALUE_PER_CITY": -2,
                                  "DECAY_TURNS": -3, "CITY_MINIMUM_VALUE": 50, "CITY_VALUE_MULTIPLIER": 1},
        "AiOperationTypes": {"OP_SETTLE": 1},
    },
    # Whatever the plan, from the first turn to the last. Of twelve such levers
    # dealt to random computer seats in 14 real games (`levers.py`, lever e, this
    # dose) it did the most: 27% more science (95% interval 5 to 54%) and 17%
    # more cities at turn 100 than the other seats of the same game.
    #
    # And whoever founds a religion defends it. Rivals lost two of four watched
    # games to the religion in the human seat, and in the three with a log ten
    # of them bought up to 20 Apostles each and never an Inquisitor. Firaxis has
    # an Inquisition launched at once only under two agendas (Philip II's), and
    # otherwise for a city already lost, while the seat plans a religious win.
    "WORKS": {
        "Yields": {"PRODUCTION": 60},
        "TriggeredTrees": ("RELIGION_FOUNDED", "RELIGIOUS_CITY_CONVERTED"),
        "Units": {"INQUISITOR": 1},
    },
    # Somebody else is on the way to a win: do not offer a friendship or alliance,
    # which would keep everybody from attacking. Firaxis' own leaders carry lists
    # like it. Whether an offer is taken depends on the opinion (FEARS below).
    "WARY": {
        "DiplomaticActions": dict.fromkeys(
            ("DECLARE_FRIENDSHIP", "ALLIANCE", "RENEW_ALLIANCE", "ALLIANCE_RESEARCH", "ALLIANCE_MILITARY",
             "ALLIANCE_ECONOMIC", "ALLIANCE_CULTURAL", "ALLIANCE_RELIGIOUS"), False),
    },
}

# What a rival dedicates itself to when an era begins. In our Deity test games nine rivals of ten entered the Classical Era in
# a Golden Age and nearly all of them took Exodus of the Evangelists, which is no use without a religion; Monumentality, a
# discount on Settlers and Builders bought with Gold or Faith, came next. For Science: Free Inquiry (a boost pays half of a
# technology instead of two fifths, and counts for the next Golden Age), later Heartbeat of Steam (what the neighbors of a
# Campus add in Science comes as Production too). For Culture: Pen, Brush and Voice, later Wish You Were Here. A rival on the
# way of a religion keeps Civ VI's own choice, and so does every rival where neither is on offer.
UNWANTED = {"RELIGIOUS": False, "INFRASTRUCTURE": False, "EXPLORATION": False}
for _job in ("CAMPUS", "INDUSTRY", "PORT", "RESEARCH", "LAUNCH", "LASER", "ENVOYS", "CONGRESS", "STATUE", "MUSTER", "SIEGE", "AIR", "SCORE"):
    PRIORITIES[_job]["Commemorations"] = {"SCIENTIFIC": 0, "INDUSTRIAL": 0, **UNWANTED}
for _job in ("STAGE", "TOUR"):
    PRIORITIES[_job]["Commemorations"] = {"CULTURAL": 0, "TOURISM": 0, **UNWANTED}

# With no free place left Civ VI's AI still opens settling parties, and each of them orders a Settler.
PRIORITIES["FULL"] = {"AiOperationTypes": {"OP_SETTLE": -1}, "PseudoYields": {"UNIT_SETTLER": -100}}

# Soldiers, ships and walls took a quarter of what our rivals made from turn 30 to turn 110 in our Deity test games. With no
# enemy near, a soldier for every city and no neighbor much stronger they are worth less. Of twelve levers dealt to random computer
# seats the smaller army won 11 games of 14, and made easy prey of whoever had it: so only while it is safe (`calm` in Plan.lua).
PRIORITIES["CALM"] = {"PseudoYields": {"UNIT_COMBAT": -50, "STANDING_ARMY_NUMBER": -50, "STANDING_ARMY_VALUE": -50}}

# CivvisVotes.sql keeps these districts from every rival; a plan that needs one of them takes it back.
PRIORITIES["STAGES"] = {"Districts": ["THEATER"]}

# What a rival thinks of a leader who is about to win. Civ VI has the reason ("We
# are winning. They fear us.", STANDARD_DIPLOMATIC_CLOSE_TO_VICTORY) but gives it
# to nobody. One opinion for each leader, so a rival fears the right one; the game
# script hands it out (`fear` in Coalition.lua) and it fades by a point a turn.
# Opinion decides who accepts a friendship, denounces and goes to war.
FEARS = """CREATE TEMP TABLE CivvisMajorLeaders AS
SELECT DISTINCT LeaderType FROM Leaders
WHERE InheritFrom = 'LEADER_DEFAULT'
   OR (
       (InheritFrom IS NULL OR InheritFrom NOT LIKE 'LEADER_MINOR_CIV%')
       AND LeaderType NOT IN ('LEADER_DEFAULT', 'LEADER_BARBARIAN', 'LEADER_FREE_CITIES', 'LEADER_SPECTATOR')
       AND LeaderType NOT LIKE 'LEADER_MINOR_CIV%'
   );
INSERT OR IGNORE INTO Requirements (RequirementId, RequirementType)
SELECT 'CIVVIS_IS_' || LeaderType, 'REQUIREMENT_PLAYER_LEADER_TYPE_MATCHES' FROM CivvisMajorLeaders;
INSERT OR IGNORE INTO RequirementArguments (RequirementId, Name, Value)
SELECT 'CIVVIS_IS_' || LeaderType, 'LeaderType', LeaderType FROM CivvisMajorLeaders;
INSERT OR IGNORE INTO RequirementSets (RequirementSetId, RequirementSetType)
SELECT 'CIVVIS_IS_' || LeaderType, 'REQUIREMENTSET_TEST_ALL' FROM CivvisMajorLeaders;
INSERT OR IGNORE INTO RequirementSetRequirements (RequirementSetId, RequirementId)
SELECT 'CIVVIS_IS_' || LeaderType, 'CIVVIS_IS_' || LeaderType FROM CivvisMajorLeaders;
INSERT OR IGNORE INTO Modifiers (ModifierId, ModifierType, SubjectRequirementSetId)
SELECT 'CIVVIS_FEARS_' || LeaderType, 'MODIFIER_PLAYER_DIPLOMACY_SIMPLE_MODIFIER', 'CIVVIS_IS_' || LeaderType
FROM CivvisMajorLeaders;
CREATE TEMP TABLE CivvisFear (Argument TEXT, Amount TEXT);
INSERT INTO CivvisFear VALUES ('InitialValue', '-30'), ('ReductionValue', '-1'), ('ReductionTurns', '1'),
('SimpleModifierDescription', 'LOC_DIPLO_MODIFIER_CLOSE_TO_VICTORY');
INSERT OR IGNORE INTO ModifierArguments (ModifierId, Name, Value)
SELECT 'CIVVIS_FEARS_' || LeaderType, Argument, Amount FROM CivvisMajorLeaders, CivvisFear;
DROP TABLE CivvisFear;
DROP TABLE CivvisMajorLeaders;"""

PREFIXES = {
    "Yields": "YIELD_", "PseudoYields": "PSEUDOYIELD_", "UnitPromotionClasses": "PROMOTION_CLASS_",
    "Units": "UNIT_", "Buildings": "BUILDING_", "Districts": "DISTRICT_", "Technologies": "TECH_",
    "Civics": "CIVIC_", "Projects": "PROJECT_", "AiOperationTypes": "",
    "SettlementPreferences": "SETTLEMENT_", "TriggeredTrees": "TRIGGER_",
    "DiplomaticActions": "DIPLOACTION_",
    "Commemorations": "COMMEMORATION_",
}


# What a person is told of a rival that comes close to winning (Warn.lua). The icons are borrowed from other notices:
# ICON_NOTIFICATION_VICTORY_RELIGIOUS and _SCIENCE (Icons_Notifications.xml:112-113) are blank pictures in the game.
NOTICES = """
INSERT INTO Types (Type, Kind) VALUES
('CIVVIS_NOTICE_RELIGION', 'KIND_NOTIFICATION'),
('CIVVIS_NOTICE_SPACE', 'KIND_NOTIFICATION'),
('CIVVIS_NOTICE_VOTES', 'KIND_NOTIFICATION');
INSERT INTO Notifications (NotificationType, SeverityType, Icon) VALUES
('CIVVIS_NOTICE_RELIGION', 'HIGH', 'ICON_NOTIFICATION_CHOOSE_RELIGION'),
('CIVVIS_NOTICE_SPACE', 'HIGH', 'ICON_NOTIFICATION_SPY_DISRUPTED_ROCKETRY'),
('CIVVIS_NOTICE_VOTES', 'HIGH', 'ICON_NOTIFICATION_WORLD_CONGRESS');
""".strip()


def sql() -> str:
    """Each native condition passes its row number to the same game event.

    The game's Types table filters unavailable expansion content. Operation,
    settlement and trigger names have no Types rows, so require the native
    default, or the trigger itself, instead.
    """
    rows = {key: [] for key in ("Types", "Strategies", "StrategyConditions",
                                "AiListTypes", "AiLists", "Strategy_Priorities")}
    items = []
    for index, (plan, lists) in enumerate(PRIORITIES.items(), 1):
        strategy = f"CIVVIS_{plan}"
        rows["Types"].append((strategy, "KIND_VICTORY_STRATEGY"))
        rows["Strategies"].append((strategy, 1))
        rows["StrategyConditions"].append((strategy, "Call Lua Function", "CivvisRivalsActive", index))
        for system, entries in lists.items():
            name = f"{strategy}_{system}"
            rows["AiListTypes"].append((name,))
            rows["AiLists"].append((name, system))
            rows["Strategy_Priorities"].append((strategy, name))
            values = entries if isinstance(entries, dict) else dict.fromkeys(entries, 0)
            for item, value in values.items():
                items.append((name, system, PREFIXES[system] + item, int(value), 0 if value is False else 1))

    def tuples(records):
        return ",\n".join("(" + ", ".join(map(repr, record)) + ")" for record in records)

    columns = {
        "Types": "Type, Kind", "Strategies": "StrategyType, NumConditionsNeeded",
        "StrategyConditions": "StrategyType, ConditionFunction, StringValue, ThresholdValue",
        "AiListTypes": "ListType", "AiLists": "ListType, System",
        "Strategy_Priorities": "StrategyType, ListType",
    }
    parts = [f"INSERT INTO {table} ({columns[table]}) VALUES\n{tuples(records)};"
             for table, records in rows.items()]
    parts.append(f"""CREATE TEMP TABLE CivvisItems (ListType TEXT, System TEXT, Item TEXT, Value INTEGER, Favored INTEGER);
INSERT INTO CivvisItems VALUES
{tuples(items)};
INSERT INTO AiFavoredItems (ListType, Item, Value, Favored)
SELECT ListType, Item, Value, Favored FROM CivvisItems
WHERE (System = 'Yields' AND Item IN (SELECT YieldType FROM Yields))
   OR (System = 'PseudoYields' AND Item IN (SELECT PseudoYieldType FROM PseudoYields))
   OR (System = 'UnitPromotionClasses' AND Item IN (SELECT PromotionClassType FROM UnitPromotionClasses))
   OR (System = 'Units' AND Item IN (SELECT UnitType FROM Units))
   OR (System = 'Buildings' AND Item IN (SELECT BuildingType FROM Buildings))
   OR (System = 'Districts' AND Item IN (SELECT DistrictType FROM Districts))
   OR (System = 'Technologies' AND Item IN (SELECT TechnologyType FROM Technologies))
   OR (System = 'Civics' AND Item IN (SELECT CivicType FROM Civics))
   OR (System = 'Projects' AND Item IN (SELECT ProjectType FROM Projects))
   OR (System = 'DiplomaticActions' AND Item IN (SELECT DiplomaticActionType FROM DiplomaticActions))
   OR (System = 'AiOperationTypes' AND Item IN (SELECT OperationType FROM AiOperationTypes))
   OR (System = 'SettlementPreferences' AND Item IN (SELECT Item FROM AiFavoredItems
                                                     WHERE ListType = 'DefaultCitySettlement'))
   OR (System = 'TriggeredTrees' AND Item IN (SELECT TriggerType FROM TriggeredBehaviorTrees))
   OR (System = 'Commemorations' AND Item IN (SELECT Type FROM Types));
INSERT OR IGNORE INTO AiFavoredItems (ListType, Item, Value)
SELECT ListType, CivUniqueDistrictType, Value FROM CivvisItems
JOIN DistrictReplaces ON System = 'Districts' AND Item = ReplacesDistrictType
WHERE CivUniqueDistrictType IN (SELECT DistrictType FROM Districts)
  AND NOT EXISTS (SELECT 1 FROM AiFavoredItems existing
                  WHERE existing.ListType = CivvisItems.ListType
                    AND existing.Item = CivUniqueDistrictType)
UNION
SELECT ListType, CivUniqueBuildingType, Value FROM CivvisItems
JOIN BuildingReplaces ON System = 'Buildings' AND Item = ReplacesBuildingType
WHERE CivUniqueBuildingType IN (SELECT BuildingType FROM Buildings)
  AND NOT EXISTS (SELECT 1 FROM AiFavoredItems existing
                  WHERE existing.ListType = CivvisItems.ListType
                    AND existing.Item = CivUniqueBuildingType)
UNION
SELECT ListType, CivUniqueUnitType, Value FROM CivvisItems
JOIN UnitReplaces ON System = 'Units' AND Item = ReplacesUnitType
WHERE CivUniqueUnitType IN (SELECT UnitType FROM Units)
  AND NOT EXISTS (SELECT 1 FROM AiFavoredItems existing
                  WHERE existing.ListType = CivvisItems.ListType
                    AND existing.Item = CivUniqueUnitType);
DROP TABLE CivvisItems;""")
    # Leave no playbook list behind whose every item the ruleset lacks.
    parts += [f"DELETE FROM {table} WHERE ListType GLOB 'CIVVIS_*' "
              "AND ListType NOT GLOB 'CIVVIS_ENGINE_SEAT_*' "
              "AND ListType NOT IN (SELECT ListType FROM AiFavoredItems);"
              for table in ("Strategy_Priorities", "AiLists", "AiListTypes")]
    # Sweep any AiOperationTypes / PerWarOperationTypes added by late-loading
    # mods (e.g. RomanHoliday's AI Rework) after CivvisSolo.sql ran at LoadOrder 950.
    # Guard with NOT EXISTS because Civ VI's real AiFavoredItems PK includes
    # nullable StringVal, where SQLite treats NULL != NULL under INSERT OR IGNORE.
    parts.append("""INSERT OR IGNORE INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT 'CIVVIS_ENGINE_SEAT_PLANS', OperationType, 1, -100 FROM AiOperationTypes
WHERE EXISTS (SELECT 1 FROM AiLists WHERE ListType = 'CIVVIS_ENGINE_SEAT_PLANS')
  AND NOT EXISTS (SELECT 1 FROM AiFavoredItems existing
                  WHERE existing.ListType = 'CIVVIS_ENGINE_SEAT_PLANS'
                    AND existing.Item = AiOperationTypes.OperationType);
INSERT OR IGNORE INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_WARS', Item, 1, -100 FROM AiFavoredItems
WHERE ListType IN (SELECT ListType FROM AiLists WHERE System = 'PerWarOperationTypes')
  AND Item IN (SELECT OperationType FROM AiOperationTypes)
  AND EXISTS (SELECT 1 FROM AiLists WHERE ListType = 'CIVVIS_ENGINE_SEAT_WARS')
  AND NOT EXISTS (SELECT 1 FROM AiFavoredItems existing
                  WHERE existing.ListType = 'CIVVIS_ENGINE_SEAT_WARS'
                    AND existing.Item = AiFavoredItems.Item);""")
    parts.append(FEARS)
    parts.append(NOTICES)
    return "\n\n".join(parts) + "\n"
