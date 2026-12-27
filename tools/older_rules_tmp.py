"""TEMPORARY, for the runs of this draft: recorded live games as the older rule sets would report them, and games
changed as other mods or bad luck would change them. Taken out before the pull request is ready."""
from __future__ import annotations

from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
import gzip
import json
from pathlib import Path
import random
import re
import resource
import select
import subprocess
import tempfile
import threading
import time
from typing import Any

from live_decisions import LAST_TURN, why_it_ended

MISSING = {
    "EXPANSION_1": (
        "BELIEF_GODDESS_OF_FIRE BELIEF_HOLY_WATERS BELIEF_SACRED_PLACES BUILDING_COAL_POWER_PLANT "
        "BUILDING_FLOOD_BARRIER BUILDING_FOSSIL_FUEL_POWER_PLANT BUILDING_GOLDEN_GATE_BRIDGE "
        "BUILDING_GRAND_BAZAAR BUILDING_GREAT_BATH BUILDING_HYDROELECTRIC_DAM BUILDING_MACHU_PICCHU "
        "BUILDING_MARAE BUILDING_MEENAKSHI_TEMPLE BUILDING_ORSZAGHAZ BUILDING_PANAMA_CANAL "
        "BUILDING_QUEENS_BIBLIOTHEQUE BUILDING_THERMAL_BATH BUILDING_UNIVERSITY_SANKORE "
        "CIVIC_CORPORATE_LIBERTARIANISM CIVIC_CULTURAL_HEGEMONY CIVIC_DIGITAL_DEMOCRACY "
        "CIVIC_ENVIRONMENTALISM CIVIC_EXODUS_IMPERATIVE CIVIC_GLOBAL_WARMING_MITIGATION "
        "CIVIC_INFORMATION_WARFARE CIVIC_NEAR_FUTURE_GOVERNANCE CIVIC_SMART_POWER_DOCTRINE "
        "CIVIC_SYNTHETIC_TECHNOCRACY CIVILIZATION_AKKAD CIVILIZATION_BOLOGNA CIVILIZATION_CAHOKIA "
        "CIVILIZATION_CANADA CIVILIZATION_CARDIFF CIVILIZATION_FEZ CIVILIZATION_HUNGARY CIVILIZATION_INCA "
        "CIVILIZATION_MALI CIVILIZATION_MAORI CIVILIZATION_MEXICO_CITY CIVILIZATION_NAZCA "
        "CIVILIZATION_NGAZARGAMU CIVILIZATION_OTTOMAN CIVILIZATION_PHOENICIA CIVILIZATION_RAPA_NUI "
        "CIVILIZATION_SWEDEN COMMEMORATION_AUTOMATON DISTRICT_CANAL DISTRICT_COTHON DISTRICT_DAM "
        "DISTRICT_SUGUBA FEATURE_BURNING_FOREST FEATURE_BURNING_JUNGLE FEATURE_BURNT_FOREST "
        "FEATURE_BURNT_JUNGLE FEATURE_CHOCOLATEHILLS FEATURE_DEVILSTOWER FEATURE_FLOODPLAINS_GRASSLAND "
        "FEATURE_FLOODPLAINS_PLAINS FEATURE_GEOTHERMAL_FISSURE FEATURE_GOBUSTAN FEATURE_IKKIL "
        "FEATURE_PAMUKKALE FEATURE_VESUVIUS FEATURE_VOLCANIC_SOIL FEATURE_VOLCANO FEATURE_WHITEDESERT "
        "GOVERNMENT_CORPORATE_LIBERTARIANISM GOVERNMENT_DIGITAL_DEMOCRACY GOVERNMENT_SYNTHETIC_TECHNOCRACY "
        "GOVERNOR_IBRAHIM GOVERNOR_PROMOTION_AMBASSADOR_FOREIGN_INVESTOR GOVERNOR_PROMOTION_CAPOU_AGHA "
        "GOVERNOR_PROMOTION_GRAND_VISIER GOVERNOR_PROMOTION_HEAD_FALCONER GOVERNOR_PROMOTION_KHASS_ODA_BASHI "
        "GOVERNOR_PROMOTION_LOCAL_INFORMANTS GOVERNOR_PROMOTION_MERCHANT_FORESTRY_MANAGEMENT "
        "GOVERNOR_PROMOTION_MERCHANT_RENEWABLE_ENERGY GOVERNOR_PROMOTION_PASHA "
        "GOVERNOR_PROMOTION_REINFORCED_INFRASTRUCTURE GOVERNOR_PROMOTION_SERASKER "
        "GOVERNOR_PROMOTION_WATER_WORKS IMPROVEMENT_GEOTHERMAL_PLANT IMPROVEMENT_ICE_HOCKEY_RINK "
        "IMPROVEMENT_MAORI_PA IMPROVEMENT_METEOR_GOODY IMPROVEMENT_MOAI IMPROVEMENT_MOUND "
        "IMPROVEMENT_MOUNTAIN_ROAD IMPROVEMENT_MOUNTAIN_TUNNEL IMPROVEMENT_NAZCA_LINE "
        "IMPROVEMENT_OFFSHORE_WIND_FARM IMPROVEMENT_OPEN_AIR_MUSEUM IMPROVEMENT_SEASTEAD "
        "IMPROVEMENT_SKI_RESORT IMPROVEMENT_SOLAR_FARM IMPROVEMENT_TERRACE_FARM IMPROVEMENT_WIND_FARM "
        "LEADER_DIDO LEADER_ELEANOR_ENGLAND LEADER_ELEANOR_FRANCE LEADER_KRISTINA LEADER_KUPE LEADER_LAURIER "
        "LEADER_MANSA_MUSA LEADER_MATTHIAS_CORVINUS LEADER_MINOR_CIV_AKKAD LEADER_MINOR_CIV_BOLOGNA "
        "LEADER_MINOR_CIV_CAHOKIA LEADER_MINOR_CIV_CARDIFF LEADER_MINOR_CIV_FEZ LEADER_MINOR_CIV_MEXICO_CITY "
        "LEADER_MINOR_CIV_NAZCA LEADER_MINOR_CIV_NGAZARGAMU LEADER_MINOR_CIV_RAPA_NUI LEADER_PACHACUTI "
        "LEADER_SULEIMAN LEADER_SULEIMAN_ALT LEADER_SUNDIATA_KEITA POLICY_AUTOMATED_WORKFORCE "
        "POLICY_CYBER_WARFARE POLICY_DISINFORMATION_CAMPAIGN POLICY_DRILL_MANUALS POLICY_EQUESTRIAN_ORDERS "
        "POLICY_FLOWER_POWER POLICY_FORCE_MODERNIZATION POLICY_FUTURE_COUNTER_CULTURE "
        "POLICY_FUTURE_COUNTER_DIPLOMATIC POLICY_FUTURE_COUNTER_DOMINATION POLICY_FUTURE_COUNTER_SCIENCE "
        "POLICY_FUTURE_VICTORY_CULTURE POLICY_FUTURE_VICTORY_DIPLOMATIC POLICY_FUTURE_VICTORY_DOMINATION "
        "POLICY_FUTURE_VICTORY_SCIENCE POLICY_MUSIC_CENSORSHIP POLICY_RETINUES PROJECT_CARBON_RECAPTURE "
        "PROJECT_CONVERT_REACTOR_TO_COAL PROJECT_CONVERT_REACTOR_TO_OIL PROJECT_CONVERT_REACTOR_TO_URANIUM "
        "PROJECT_COTHON_CAPITAL_MOVE PROJECT_DECOMMISSION_COAL_POWER_PLANT "
        "PROJECT_DECOMMISSION_NUCLEAR_POWER_PLANT PROJECT_DECOMMISSION_OIL_POWER_PLANT "
        "PROJECT_LAUNCH_EXOPLANET_EXPEDITION PROJECT_LAUNCH_MARS_BASE PROJECT_ORBITAL_LASER "
        "PROJECT_RECOMMISSION_REACTOR PROJECT_SEND_AID PROJECT_TERRESTRIAL_LASER PROJECT_TRAIN_ASTRONAUTS "
        "PROJECT_TRAIN_ATHLETES PROMOTION_ALBUM_COVER_ART PROMOTION_ARENA_ROCK "
        "PROMOTION_CLASS_GIANT_DEATH_ROBOT PROMOTION_CLASS_ROCK_BAND PROMOTION_GDR_AA_DEFENSE "
        "PROMOTION_GDR_ARMOR_UPGRADE PROMOTION_GDR_BONUS_MOVEMENT PROMOTION_GDR_SIEGE_LASER "
        "PROMOTION_GLAM_ROCK PROMOTION_GOES_TO PROMOTION_INDIE PROMOTION_MUSIC_FESTIVAL PROMOTION_POP "
        "PROMOTION_REGGAE_ROCK PROMOTION_RELIGIOUS_ROCK PROMOTION_ROADIES PROMOTION_SPACE_ROCK "
        "PROMOTION_SPY_POLYGRAPH PROMOTION_SPY_SATCHEL_CHARGES PROMOTION_SPY_SURVEILLANCE PROMOTION_SURF_ROCK "
        "TECH_ADVANCED_AI TECH_ADVANCED_POWER_CELLS TECH_BUTTRESS TECH_CYBERNETICS TECH_OFFWORLD_MISSION "
        "TECH_PREDICTIVE_SYSTEMS TECH_REFINING TECH_SEASTEADS TECH_SMART_MATERIALS UNIT_CANADA_MOUNTIE "
        "UNIT_COURSER UNIT_CUIRASSIER UNIT_GIANT_DEATH_ROBOT UNIT_HUNGARY_BLACK_ARMY UNIT_HUNGARY_HUSZAR "
        "UNIT_INCA_WARAKAQ UNIT_MALI_MANDEKALU_CAVALRY UNIT_MAORI_TOA UNIT_OTTOMAN_BARBARY_CORSAIR "
        "UNIT_PHOENICIA_BIREME UNIT_ROCK_BAND UNIT_SKIRMISHER UNIT_SULEIMAN_JANISSARY UNIT_SWEDEN_CAROLEAN "
    ).split(),
    "STANDARD": (
        "BELIEF_GODDESS_OF_FIRE BELIEF_HOLY_WATERS BELIEF_SACRED_PLACES "
        "BUILDING_AMUNDSEN_SCOTT_RESEARCH_STATION BUILDING_AQUARIUM BUILDING_AQUATICS_CENTER "
        "BUILDING_CASA_DE_CONTRATACION BUILDING_COAL_POWER_PLANT BUILDING_FERRIS_WHEEL BUILDING_FLOOD_BARRIER "
        "BUILDING_FOOD_MARKET BUILDING_FOSSIL_FUEL_POWER_PLANT BUILDING_GOLDEN_GATE_BRIDGE "
        "BUILDING_GOV_CITYSTATES BUILDING_GOV_CONQUEST BUILDING_GOV_CULTURE BUILDING_GOV_FAITH "
        "BUILDING_GOV_MILITARY BUILDING_GOV_SCIENCE BUILDING_GOV_SPIES BUILDING_GOV_TALL BUILDING_GOV_WIDE "
        "BUILDING_GRAND_BAZAAR BUILDING_GREAT_BATH BUILDING_HYDROELECTRIC_DAM BUILDING_KILWA_KISIWANI "
        "BUILDING_KOTOKU_IN BUILDING_MACHU_PICCHU BUILDING_MARAE BUILDING_MEENAKSHI_TEMPLE BUILDING_ORDU "
        "BUILDING_ORSZAGHAZ BUILDING_PANAMA_CANAL BUILDING_QUEENS_BIBLIOTHEQUE BUILDING_SHOPPING_MALL "
        "BUILDING_STATUE_LIBERTY BUILDING_ST_BASILS_CATHEDRAL BUILDING_TAJ_MAHAL BUILDING_TEMPLE_ARTEMIS "
        "BUILDING_THERMAL_BATH BUILDING_TSIKHE BUILDING_UNIVERSITY_SANKORE CIVIC_CORPORATE_LIBERTARIANISM "
        "CIVIC_CULTURAL_HEGEMONY CIVIC_DIGITAL_DEMOCRACY CIVIC_ENVIRONMENTALISM CIVIC_EXODUS_IMPERATIVE "
        "CIVIC_GLOBAL_WARMING_MITIGATION CIVIC_INFORMATION_WARFARE CIVIC_NEAR_FUTURE_GOVERNANCE "
        "CIVIC_SMART_POWER_DOCTRINE CIVIC_SYNTHETIC_TECHNOCRACY CIVILIZATION_AKKAD CIVILIZATION_ANTIOCH "
        "CIVILIZATION_BABYLON CIVILIZATION_BOLOGNA CIVILIZATION_CAHOKIA CIVILIZATION_CANADA "
        "CIVILIZATION_CARDIFF CIVILIZATION_CREE CIVILIZATION_FEZ CIVILIZATION_FREE_CITIES "
        "CIVILIZATION_GEORGIA CIVILIZATION_HUNGARY CIVILIZATION_INCA CIVILIZATION_KOREA CIVILIZATION_MALI "
        "CIVILIZATION_MAORI CIVILIZATION_MAPUCHE CIVILIZATION_MEXICO_CITY CIVILIZATION_MONGOLIA "
        "CIVILIZATION_NAZCA CIVILIZATION_NETHERLANDS CIVILIZATION_NGAZARGAMU CIVILIZATION_OTTOMAN "
        "CIVILIZATION_PHOENICIA CIVILIZATION_RAPA_NUI CIVILIZATION_SCOTLAND CIVILIZATION_SWEDEN "
        "CIVILIZATION_ZULU COMMEMORATION_AERONAUTICAL COMMEMORATION_AUTOMATON COMMEMORATION_CULTURAL "
        "COMMEMORATION_ECONOMIC COMMEMORATION_ESPIONAGE COMMEMORATION_EXPLORATION COMMEMORATION_INDUSTRIAL "
        "COMMEMORATION_INFRASTRUCTURE COMMEMORATION_MILITARY COMMEMORATION_RELIGIOUS COMMEMORATION_SCIENTIFIC "
        "COMMEMORATION_TOURISM DISTRICT_CANAL DISTRICT_COTHON DISTRICT_DAM DISTRICT_GOVERNMENT "
        "DISTRICT_IKANDA DISTRICT_SEOWON DISTRICT_SUGUBA DISTRICT_WATER_ENTERTAINMENT_COMPLEX "
        "DISTRICT_WATER_STREET_CARNIVAL FEATURE_BURNING_FOREST FEATURE_BURNING_JUNGLE FEATURE_BURNT_FOREST "
        "FEATURE_BURNT_JUNGLE FEATURE_CHOCOLATEHILLS FEATURE_DELICATE_ARCH FEATURE_DEVILSTOWER "
        "FEATURE_EYE_OF_THE_SAHARA FEATURE_FLOODPLAINS_GRASSLAND FEATURE_FLOODPLAINS_PLAINS "
        "FEATURE_GEOTHERMAL_FISSURE FEATURE_GOBUSTAN FEATURE_IKKIL FEATURE_LAKE_RETBA FEATURE_MATTERHORN "
        "FEATURE_PAMUKKALE FEATURE_REEF FEATURE_RORAIMA FEATURE_UBSUNUR_HOLLOW FEATURE_VESUVIUS "
        "FEATURE_VOLCANIC_SOIL FEATURE_VOLCANO FEATURE_WHITEDESERT FEATURE_ZHANGYE_DANXIA "
        "GOVERNMENT_CORPORATE_LIBERTARIANISM GOVERNMENT_DIGITAL_DEMOCRACY GOVERNMENT_SYNTHETIC_TECHNOCRACY "
        "GOVERNOR_IBRAHIM GOVERNOR_PROMOTION_AIR_DEFENSE_INITIATIVE GOVERNOR_PROMOTION_AMBASSADOR_AFFLUENCE "
        "GOVERNOR_PROMOTION_AMBASSADOR_EMISSARY GOVERNOR_PROMOTION_AMBASSADOR_FOREIGN_INVESTOR "
        "GOVERNOR_PROMOTION_AMBASSADOR_MESSENGER GOVERNOR_PROMOTION_AMBASSADOR_PUPPETEER "
        "GOVERNOR_PROMOTION_AQUACULTURE GOVERNOR_PROMOTION_BUILDER_GUILDMASTER GOVERNOR_PROMOTION_CAPOU_AGHA "
        "GOVERNOR_PROMOTION_CARDINAL_BISHOP GOVERNOR_PROMOTION_CARDINAL_CITADEL_OF_GOD "
        "GOVERNOR_PROMOTION_CARDINAL_DIVINE_ARCHITECT GOVERNOR_PROMOTION_CARDINAL_GRAND_INQUISITOR "
        "GOVERNOR_PROMOTION_CARDINAL_LAYING_ON_OF_HANDS GOVERNOR_PROMOTION_CARDINAL_PATRON_SAINT "
        "GOVERNOR_PROMOTION_DEFENSE_LOGISTICS GOVERNOR_PROMOTION_EDUCATOR_ARMS_RACE_PROPONENT "
        "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR GOVERNOR_PROMOTION_EDUCATOR_GRANTS "
        "GOVERNOR_PROMOTION_EDUCATOR_LIBRARIAN GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER "
        "GOVERNOR_PROMOTION_EDUCATOR_SPACE_INITIATIVE GOVERNOR_PROMOTION_EMBRASURE "
        "GOVERNOR_PROMOTION_GARRISON_COMMANDER GOVERNOR_PROMOTION_GRAND_VISIER "
        "GOVERNOR_PROMOTION_HEAD_FALCONER GOVERNOR_PROMOTION_KHASS_ODA_BASHI "
        "GOVERNOR_PROMOTION_LOCAL_INFORMANTS GOVERNOR_PROMOTION_MERCHANT_CONTRACTOR "
        "GOVERNOR_PROMOTION_MERCHANT_CURATOR GOVERNOR_PROMOTION_MERCHANT_FORESTRY_MANAGEMENT "
        "GOVERNOR_PROMOTION_MERCHANT_HARBORMASTER GOVERNOR_PROMOTION_MERCHANT_LAND_ACQUISITION "
        "GOVERNOR_PROMOTION_MERCHANT_RENEWABLE_ENERGY GOVERNOR_PROMOTION_MERCHANT_TAX_COLLECTOR "
        "GOVERNOR_PROMOTION_PARKS_RECREATION GOVERNOR_PROMOTION_PASHA GOVERNOR_PROMOTION_REDOUBT "
        "GOVERNOR_PROMOTION_REINFORCED_INFRASTRUCTURE GOVERNOR_PROMOTION_RESOURCE_MANAGER_BLACK_MARKETEER "
        "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION GOVERNOR_PROMOTION_RESOURCE_MANAGER_GROUNDBREAKER "
        "GOVERNOR_PROMOTION_RESOURCE_MANAGER_INDUSTRIALIST "
        "GOVERNOR_PROMOTION_RESOURCE_MANAGER_SURPLUS_LOGISTICS "
        "GOVERNOR_PROMOTION_RESOURCE_MANAGER_VERTICAL_INTEGRATION GOVERNOR_PROMOTION_SERASKER "
        "GOVERNOR_PROMOTION_WATER_WORKS GOVERNOR_PROMOTION_ZONING_COMMISSIONER GOVERNOR_THE_AMBASSADOR "
        "GOVERNOR_THE_BUILDER GOVERNOR_THE_CARDINAL GOVERNOR_THE_DEFENDER GOVERNOR_THE_EDUCATOR "
        "GOVERNOR_THE_MERCHANT GOVERNOR_THE_RESOURCE_MANAGER GREAT_PERSON_INDIVIDUAL_FERDINAND_MAGELLAN "
        "GREAT_PERSON_INDIVIDUAL_TIMUR IMPROVEMENT_CHEMAMULL IMPROVEMENT_CITY_PARK IMPROVEMENT_FISHERY "
        "IMPROVEMENT_GEOTHERMAL_PLANT IMPROVEMENT_GOLF_COURSE IMPROVEMENT_ICE_HOCKEY_RINK "
        "IMPROVEMENT_MAORI_PA IMPROVEMENT_MEKEWAP IMPROVEMENT_METEOR_GOODY IMPROVEMENT_MOAI IMPROVEMENT_MOUND "
        "IMPROVEMENT_MOUNTAIN_ROAD IMPROVEMENT_MOUNTAIN_TUNNEL IMPROVEMENT_NAZCA_LINE "
        "IMPROVEMENT_OFFSHORE_WIND_FARM IMPROVEMENT_OPEN_AIR_MUSEUM IMPROVEMENT_POLDER IMPROVEMENT_SEASTEAD "
        "IMPROVEMENT_SKI_RESORT IMPROVEMENT_SOLAR_FARM IMPROVEMENT_TERRACE_FARM IMPROVEMENT_WIND_FARM "
        "LEADER_CHANDRAGUPTA LEADER_DIDO LEADER_ELEANOR_ENGLAND LEADER_ELEANOR_FRANCE LEADER_FREE_CITIES "
        "LEADER_GENGHIS_KHAN LEADER_KRISTINA LEADER_KUBLAI_KHAN_MONGOLIA LEADER_KUPE LEADER_LAURIER "
        "LEADER_LAUTARO LEADER_MANSA_MUSA LEADER_MATTHIAS_CORVINUS LEADER_MINOR_CIV_AKKAD "
        "LEADER_MINOR_CIV_ANTIOCH LEADER_MINOR_CIV_BABYLON LEADER_MINOR_CIV_BOLOGNA LEADER_MINOR_CIV_CAHOKIA "
        "LEADER_MINOR_CIV_CARDIFF LEADER_MINOR_CIV_FEZ LEADER_MINOR_CIV_MEXICO_CITY LEADER_MINOR_CIV_NAZCA "
        "LEADER_MINOR_CIV_NGAZARGAMU LEADER_MINOR_CIV_RAPA_NUI LEADER_PACHACUTI LEADER_POUNDMAKER "
        "LEADER_ROBERT_THE_BRUCE LEADER_SEJONG LEADER_SEONDEOK LEADER_SHAKA LEADER_SULEIMAN "
        "LEADER_SULEIMAN_ALT LEADER_SUNDIATA_KEITA LEADER_TAMAR LEADER_WILHELMINA POLICY_AFTER_ACTION_REPORTS "
        "POLICY_AUTOMATED_WORKFORCE POLICY_CIVIL_PRESTIGE POLICY_COLLECTIVISM POLICY_COMMUNICATIONS_OFFICE "
        "POLICY_CYBER_WARFARE POLICY_DISINFORMATION_CAMPAIGN POLICY_DRILL_MANUALS POLICY_ELITE_FORCES "
        "POLICY_EQUESTRIAN_ORDERS POLICY_FLOWER_POWER POLICY_FORCE_MODERNIZATION "
        "POLICY_FUTURE_COUNTER_CULTURE POLICY_FUTURE_COUNTER_DIPLOMATIC POLICY_FUTURE_COUNTER_DOMINATION "
        "POLICY_FUTURE_COUNTER_SCIENCE POLICY_FUTURE_VICTORY_CULTURE POLICY_FUTURE_VICTORY_DIPLOMATIC "
        "POLICY_FUTURE_VICTORY_DOMINATION POLICY_FUTURE_VICTORY_SCIENCE POLICY_GOV_AUTOCRACY "
        "POLICY_GOV_CLASSICAL_REPUBLIC POLICY_GOV_COMMUNISM POLICY_GOV_DEMOCRACY POLICY_GOV_FASCISM "
        "POLICY_GOV_MERCHANT_REPUBLIC POLICY_GOV_MONARCHY POLICY_GOV_OLIGARCHY POLICY_GOV_THEOCRACY "
        "POLICY_INQUISITION POLICY_ISOLATIONISM POLICY_LETTERS_OF_MARQUE POLICY_LIMITANEI POLICY_MONASTICISM "
        "POLICY_MUSIC_CENSORSHIP POLICY_PRAETORIUM POLICY_RAID_EXPANSION1 POLICY_RETINUES "
        "POLICY_ROBBER_BARONS POLICY_ROGUE_STATE POLICY_SECOND_STRIKE_CAPABILITY POLICY_TWILIGHT_VALOR "
        "POLICY_WISSELBANKEN PROJECT_BREAD_AND_CIRCUSES PROJECT_CARBON_RECAPTURE "
        "PROJECT_CONVERT_REACTOR_TO_COAL PROJECT_CONVERT_REACTOR_TO_OIL PROJECT_CONVERT_REACTOR_TO_URANIUM "
        "PROJECT_COTHON_CAPITAL_MOVE PROJECT_DECOMMISSION_COAL_POWER_PLANT "
        "PROJECT_DECOMMISSION_NUCLEAR_POWER_PLANT PROJECT_DECOMMISSION_OIL_POWER_PLANT "
        "PROJECT_LAUNCH_EXOPLANET_EXPEDITION PROJECT_LAUNCH_MARS_BASE PROJECT_ORBITAL_LASER "
        "PROJECT_RECOMMISSION_REACTOR PROJECT_SEND_AID PROJECT_TERRESTRIAL_LASER PROJECT_TRAIN_ASTRONAUTS "
        "PROJECT_TRAIN_ATHLETES PROJECT_WATER_BREAD_AND_CIRCUSES PROJECT_WATER_CARNIVAL "
        "PROMOTION_ALBUM_COVER_ART PROMOTION_ARENA_ROCK PROMOTION_CLASS_GIANT_DEATH_ROBOT "
        "PROMOTION_CLASS_ROCK_BAND PROMOTION_GDR_AA_DEFENSE PROMOTION_GDR_ARMOR_UPGRADE "
        "PROMOTION_GDR_BONUS_MOVEMENT PROMOTION_GDR_SIEGE_LASER PROMOTION_GLAM_ROCK PROMOTION_GOES_TO "
        "PROMOTION_INDIE PROMOTION_MUSIC_FESTIVAL PROMOTION_POP PROMOTION_REGGAE_ROCK "
        "PROMOTION_RELIGIOUS_ROCK PROMOTION_ROADIES PROMOTION_SPACE_ROCK PROMOTION_SPY_COVERT_ACTION "
        "PROMOTION_SPY_LICENSE_TO_KILL PROMOTION_SPY_POLYGRAPH PROMOTION_SPY_SATCHEL_CHARGES "
        "PROMOTION_SPY_SMEAR_CAMPAIGN PROMOTION_SPY_SURVEILLANCE PROMOTION_SURF_ROCK RESOURCE_AMBER "
        "RESOURCE_OLIVES RESOURCE_TURTLES TECH_ADVANCED_AI TECH_ADVANCED_POWER_CELLS TECH_BUTTRESS "
        "TECH_CYBERNETICS TECH_OFFWORLD_MISSION TECH_PREDICTIVE_SYSTEMS TECH_REFINING TECH_SEASTEADS "
        "TECH_SMART_MATERIALS UNIT_CANADA_MOUNTIE UNIT_COURSER UNIT_CREE_OKIHTCITAW UNIT_CUIRASSIER "
        "UNIT_DE_ZEVEN_PROVINCIEN UNIT_DRONE UNIT_GEORGIAN_KHEVSURETI UNIT_GIANT_DEATH_ROBOT "
        "UNIT_HUNGARY_BLACK_ARMY UNIT_HUNGARY_HUSZAR UNIT_INCA_WARAKAQ UNIT_KOREAN_HWACHA "
        "UNIT_MALI_MANDEKALU_CAVALRY UNIT_MAORI_TOA UNIT_MAPUCHE_MALON_RAIDER UNIT_MONGOLIAN_KESHIG "
        "UNIT_OTTOMAN_BARBARY_CORSAIR UNIT_PHOENICIA_BIREME UNIT_PIKE_AND_SHOT UNIT_ROCK_BAND "
        "UNIT_SCOTTISH_HIGHLANDER UNIT_SKIRMISHER UNIT_SPEC_OPS UNIT_SULEIMAN_JANISSARY UNIT_SUPPLY_CONVOY "
        "UNIT_SWEDEN_CAROLEAN UNIT_ZULU_IMPI "
    ).split(),
}
PLANS = ("holy", "siege", "tourist", "moonshot", "swing", "foundry", "jack")
PLANS_PER_GAME = 3
NAME = re.compile(r"\b(?:UNIT|BUILDING|DISTRICT|PROJECT|TECH|CIVIC|POLICY|GOVERNMENT|IMPROVEMENT|GOVERNOR|BELIEF|"
                  r"RESOURCE|PROMOTION|COMMEMORATION|GREAT_PERSON_INDIVIDUAL|FEATURE)_[A-Z0-9_]+")
MARS = tuple(f"PROJECT_LAUNCH_MARS_{part}" for part in ("REACTOR", "HABITATION", "HYDROPONICS"))
SPARE = (("SPAIN", "PHILIP_II"), ("SUMERIA", "GILGAMESH"), ("EGYPT", "CLEOPATRA"), ("GREECE", "PERICLES"),
         ("NORWAY", "HARDRADA"), ("KONGO", "MVEMBA"), ("BRAZIL", "PEDRO"), ("GERMANY", "BARBAROSSA"),
         ("JAPAN", "HOJO"), ("FRANCE", "CATHERINE_DE_MEDICI"))
#: What only Gathering Storm reports, and what only it and Rise and Fall do.
NEWEST = {
    "state": ("favor", "favor_per_turn", "favor_sources", "congress", "congress_dvp", "climate", "power",
              "diplomatic_victory_points", "strategic_resource_income", "emergencies", "competitions",
              "congress_turns_left"),
    "city": ("power",),
    "rival": ("grievance_change_per_turn", "grievances_against_us", "our_grievances_against_them", "favor"),
}
NEWER = {
    "state": ("dark_age", "dedication_choices", "dedications", "era_countdown", "era_score", "era_score_baseline",
              "golden_age", "golden_age_threshold", "governor_points", "governor_points_spent", "governors",
              "heroic_golden_age", "historic_moments", "normal_age_threshold"),
    "city": ("loyalty", "loyalty_per_turn"),
    "rival": ("dark_age", "era_score", "golden_age", "heroic_golden_age"),
}


def as_reported_by(base: str, log: Path, last_turn: int) -> list[tuple[int, str]]:
    """The log's events under `base`: (the turn of a board or 0, the line)."""
    missing = set(MISSING[base])
    with gzip.open(log, "rt", encoding="utf-8") as recorded:
        text = recorded.read()
    used = set(re.findall(r"CIVILIZATION_([A-Z_]+)", text))
    spare = [pair for pair in SPARE if pair[0] not in used]
    for name in sorted(name for name in missing if name.startswith("CIVILIZATION_")):
        if f'"{name}"' not in text:
            continue
        row = re.search(rf'"civ":"{name}"[^{{}}]*?"leader":"(LEADER_(?!MINOR)[A-Z0-9_]+)"', text)
        if row and spare:
            civ, leader = spare.pop()
            text = text.replace(f'"{name}"', f'"CIVILIZATION_{civ}"').replace(f'"{row[1]}"', f'"LEADER_{leader}"')

    def gone(value: Any) -> bool:
        return isinstance(value, str) and value in missing

    def clean(value: Any) -> Any:
        if isinstance(value, list):
            return [clean(one) for one in value if not gone(one) and not (isinstance(one, dict) and any(
                gone(one.get(key)) for key in ("t", "type", "kind", "unit", "district", "building", "name")))]
        if isinstance(value, dict):
            return {key: clean(one) for key, one in value.items() if key not in missing and not gone(one)}
        return value

    out = []
    for line in text.splitlines():
        event = json.loads(line)
        kind, turn = event.get("kind"), 0
        if kind == "seat":
            event["ruleset"] = f"RULESET_{base}"
        elif kind == "state":
            turn = event["turn"]
            if turn > last_turn:
                break
            for city in event.get("cities") or []:
                menu = city.get("buildable")
                colony = [row for row in menu if row.get("t") == "PROJECT_LAUNCH_MARS_BASE"] if menu else []
                if colony:
                    menu += [dict(colony[0], t=part) for part in MARS]
            event = clean(event)
            event["kind"] = "state"
            if base == "STANDARD":
                event["world_era"] = -1
            for fields in (NEWEST, NEWER)[: 2 if base == "STANDARD" else 1]:
                for part, rows in (("state", [event]), ("city", event.get("cities")), ("rival", event.get("rivals"))):
                    for row in rows or []:
                        for field in fields[part]:
                            row.pop(field, None)
            stock = event.get("strategic_resources")
            if stock:
                event["strategic_resources"] = {
                    name: 0 if not held else 2 if held < 40 else 3 for name, held in stock.items()}
        else:
            event = dict(clean(event), kind=kind)
        out.append((turn, json.dumps(event, separators=(",", ":"), ensure_ascii=False)))
    return out


def play_older(binary: Path, lines: list[tuple[int, str]], plan: str) -> dict[str, Any]:
    kinds: Counter = Counter()
    names: Counter = Counter()
    first: dict[tuple[str, str], int] = {}
    boards, trouble = 0, ""
    with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile("w+") as said:
        command = [str(binary), "--mirror", folder, "--serve", "--fresh-board", "--workshop-agent", plan]
        with open(Path(folder) / "events.jsonl", "w", encoding="utf-8") as events, \
                subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=said, text=True) as decider:
            for turn, line in lines:
                events.write(line + "\n")
                if not turn:
                    continue
                events.flush()
                try:
                    decider.stdin.write(f"{turn}\n")
                    decider.stdin.flush()
                    answer = json.loads(decider.stdout.readline())
                except (BrokenPipeError, ValueError):
                    trouble = f"no answer on turn {turn}"
                    break
                boards += 1
                for order in answer.get("orders") or []:
                    kinds[str(order.get("kind"))] += 1
                    for name in NAME.findall(json.dumps(order)):
                        names[(str(order.get("kind")), name)] += 1
                        first.setdefault((str(order.get("kind")), name), turn)
            try:
                decider.stdin.close()
            except BrokenPipeError:
                pass
        if decider.returncode or trouble:
            said.seek(0)
            trouble = "; ".join(filter(None, [trouble, f"exit {decider.returncode}", why_it_ended(said.read())]))[:600]
    return {"boards": boards, "kinds": kinds, "names": names, "first": first, "trouble": trouble}


def older_rules(binary: Path, games: Path, jobs: int, last_turn: int = LAST_TURN) -> None:
    logs = sorted(games.glob("*--*.gz"))
    with ThreadPoolExecutor(jobs) as pool:
        for base in MISSING:
            began = time.time()
            asked = [(log, PLANS[(at + 3 * more) % len(PLANS)])
                     for at, log in enumerate(logs) for more in range(PLANS_PER_GAME)]
            made = {log: pool.submit(as_reported_by, base, log, last_turn) for log in logs}
            runs = list(pool.map(lambda pair: play_older(binary, made[pair[0]].result(), pair[1]), asked))
            kinds, names = Counter(), Counter()
            print(f"OLDER {base}: {len(runs)} runs, {sum(run['boards'] for run in runs)} boards, "
                  f"{time.time() - began:.0f} s")
            missing = set(MISSING[base])
            for (log, plan), run in zip(asked, runs):
                kinds += run["kinds"]
                names += run["names"]
                bad = {key: count for key, count in run["names"].items() if key[1] in missing}
                if run["trouble"] or bad:
                    print(f"OLDER {base} {log.name[:44]} {plan} {run['boards']} boards: {run['trouble']} " + ", ".join(
                        f"{kind} {name} x{count} from T{run['first'][(kind, name)]}"
                        for (kind, name), count in sorted(bad.items())))
            print(f"OLDER {base} kinds: " + ", ".join(f"{kind} {count}" for kind, count in kinds.most_common()))
            for kind in ("produce", "research", "civic", "purchase", "government", "policy_deck", "pantheon", "belief"):
                listed = [(name, count) for (of, name), count in names.most_common() if of == kind]
                print(f"OLDER {base} {kind}: " + ", ".join(f"{name} {count}" for name, count in listed))


# ---- changed games
KINDS = ("UNIT|BUILDING|DISTRICT|IMPROVEMENT|RESOURCE|TERRAIN|FEATURE|TECH|CIVIC|POLICY|GOVERNMENT|BELIEF|CIVILIZATION|"
         "LEADER|GREAT_PERSON|PROJECT|PROMOTION|ERA|CONTINENT|GOVERNOR|EMERGENCY|GAMESPEED|MAPSIZE|RULESET|RELIGION|"
         "ROUTE|VICTORY|WC|COMMEMORATION|GREATWORK|YIELD|OPERATION|UNITOPERATION|UNITCOMMAND|WMD|ALLIANCE|DIPLOACTION|"
         "HISTORIC|AGENDA|RESOLUTION")
TYPE = re.compile(rf"^(?:{KINDS})[A-Z0-9_]*_[A-Z0-9_]+$")
WILD = re.compile(r"-?[0-9]+|[A-Z][A-Z0-9_]+")
FIXED = ("kind", "turn", "frame", "ctx", "run", "t")


def field(path: str, key: str) -> str:
    return f"{path}.{'*' if WILD.fullmatch(key) else key}"


def thin(log: Path) -> list[dict]:
    """The first look of every third turn, and all other rows."""
    rows = []
    with gzip.open(log, "rt", encoding="utf-8") as recorded:
        for line in recorded:
            event = json.loads(line)
            if event.get("kind") == "state":
                if event["turn"] > LAST_TURN:
                    break
                if (event.get("frame") or 0) > 0 or event["turn"] % 3:
                    continue
            rows.append(event)
    return rows


def shapes(rows: list[dict]) -> tuple[dict, list[str]]:
    fields: dict[str, Counter] = defaultdict(Counter)
    names: set[str] = set()

    def walk(value: Any, path: str) -> None:
        if isinstance(value, dict):
            for key, one in value.items():
                at = field(path, key)
                fields[at][type(one).__name__] += 1
                if TYPE.match(key):
                    names.add(key)
                walk(one, at)
        elif isinstance(value, list):
            for one in value:
                walk(one, path + "[]")
        elif isinstance(value, str) and TYPE.match(value):
            names.add(value)

    for row in rows:
        walk(row, row.get("kind", "?"))
    return dict(fields), sorted(names)


def planned(seed: int, games: list[tuple[str, list[dict], dict, list[str]]]) -> tuple[dict, random.Random, list[dict]]:
    r = random.Random(seed)
    tag, rows, fields, names = games[r.randrange(len(games))]
    m: dict[str, Any] = {"game": tag, "plan": r.choice(PLANS), "rename": {}, "drop": [], "null": [], "num": {},
                         "thin": {}, "off": 0.0, "text": False, "ruleset": r.choice([None, None, *MISSING])}
    free = sorted(p for p in fields if p.count(".") > 1 or p.split(".")[1] not in FIXED)
    state = [p for p in free if p.startswith(("state.", "tiles.", "seat."))]
    for op in r.sample(["mod", "swap", "gone", "drop", "null", "num", "thin", "off", "text"], r.choice([1, 1, 2, 3])):
        k = r.choice([1, 2, 5, 15, 60])
        if op == "mod":
            for name in r.sample(names, min(k * 2, len(names))):
                m["rename"][name] = f"{name.split('_')[0]}_MOD_{r.randrange(999)}_{r.choice(['GREAT_THING', 'X'])}"
        elif op == "swap":
            by = defaultdict(list)
            for name in names:
                by[name.split("_")[0]].append(name)
            for name in r.sample(names, min(k, len(names))):
                m["rename"][name] = r.choice(by[name.split("_")[0]])
        elif op == "gone":
            m["rename"].update({name: "" for name in r.sample(names, min(k, len(names)))})
        elif op in ("drop", "null"):
            m[op] += r.sample(state, min(k, len(state)))
        elif op == "num":
            numbers = [p for p in state if set(fields[p]) & {"int", "float"} and p not in ("tiles.width", "tiles.height")]
            for p in r.sample(numbers, min(k, len(numbers))):
                m["num"][p] = (r.choice([0, -1, 1, 2, 7, 40, 255, 1000, 100000, 2000000000, -1000]), r.choice([1.0, 0.2, 0.02]))
        elif op == "thin":
            lists = [p for p in state if "list" in fields[p] and not p.startswith("tiles.")]
            m["thin"].update({p: r.choice([0.1, 0.5, 1.0]) for p in r.sample(lists, min(k, len(lists)))})
        elif op == "off":
            m["off"] = r.choice([0.003, 0.03])
        else:
            m["text"] = True
    return m, r, rows


def changed(m: dict, r: random.Random, rows: list[dict]) -> list[tuple[int, str]]:
    drop, null, num, thinned, rename, off = set(m["drop"]), set(m["null"]), m["num"], m["thin"], m["rename"], m["off"]

    def go(value: Any, path: str) -> Any:
        if isinstance(value, dict):
            new = {}
            for key, one in value.items():
                at = field(path, key)
                if at in drop:
                    continue
                if at in null:
                    new[key] = None
                    continue
                if at in num and isinstance(one, (int, float)) and not isinstance(one, bool) and r.random() < num[at][1]:
                    one = num[at][0]
                if off and key in ("x", "y") and isinstance(one, int) and not path.startswith("tiles") and r.random() < off:
                    one = r.choice([-1, -9999, 0, 500])
                if m["text"] and key in ("name", "city_name") and isinstance(one, str):
                    one = f'\u00dcn\u00ef "{one}"\\ \u65e5\u672c %d\t'
                key = rename.get(key, key)
                if key:
                    new[key] = go(one, at)
            return new
        if isinstance(value, list):
            part = thinned.get(path, 0)
            return [go(one, path + "[]") for one in value if not part or r.random() >= part]
        return rename.get(value, value) if isinstance(value, str) else value

    out = []
    for row in rows:
        event = go(row, row.get("kind", "?"))
        event.update({key: row[key] for key in FIXED if key in row})
        if row.get("kind") == "seat" and m["ruleset"]:
            event["ruleset"] = f"RULESET_{m['ruleset']}"
        out.append((row["turn"] if row.get("kind") == "state" else 0,
                    json.dumps(event, separators=(",", ":"), ensure_ascii=False)))
    return out


def fed(binary: Path, lines: list[tuple[int, str]], plan: str) -> tuple[str, int, int, float, str]:
    why, boards, orders, slowest = "", 0, 0, 0.0
    with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile("w+") as said:
        command = [str(binary), "--mirror", folder, "--serve", "--fresh-board", "--workshop-agent", plan]
        with open(Path(folder) / "events.jsonl", "w", encoding="utf-8") as events, \
                subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=said,
                                 preexec_fn=lambda: resource.setrlimit(resource.RLIMIT_AS, (4 << 30, 4 << 30))) as decider:
            for turn, line in lines:
                events.write(line + "\n")
                if not turn:
                    continue
                events.flush()
                began = time.time()
                try:
                    decider.stdin.write(f"{turn}\n".encode())
                    decider.stdin.flush()
                    if not select.select([decider.stdout], [], [], 90)[0]:
                        why = f"HANG at turn {turn}"
                        decider.kill()
                        break
                    answer = json.loads(decider.stdout.readline())
                except (BrokenPipeError, ValueError):
                    why = f"no answer at turn {turn}"
                    break
                slowest = max(slowest, time.time() - began)
                boards += 1
                orders += len(answer.get("orders") or [])
            try:
                decider.stdin.close()
            except BrokenPipeError:
                pass
        said.seek(0)
        text = said.read()
        if "panicked at" in text or why or decider.returncode:
            why = "; ".join(filter(None, [why, f"exit {decider.returncode}", why_it_ended(text)]))[:500]
    return why, boards, orders, slowest, text[-300:]


def fuzz(binary: Path, games: Path, jobs: int, first: int, seconds: float) -> None:
    loaded = []
    for log in sorted(games.glob("*--*.gz"))[::2]:
        rows = thin(log)
        loaded.append((log.name[:44], rows, *shapes(rows)))
    ends, lock, seeds = time.time() + seconds, threading.Lock(), iter(range(first, first + 100000))
    done: Counter = Counter()

    def work() -> None:
        while time.time() < ends:
            with lock:
                seed = next(seeds)
            m, r, rows = planned(seed, loaded)
            why, boards, orders, slowest, _ = fed(binary, changed(m, r, rows), m["plan"])
            brief = {key: (len(value) if isinstance(value, (dict, list)) and len(value) > 3 else value)
                     for key, value in m.items() if value}
            with lock:
                done["seeds"] += 1
                done["boards"] += boards
                done["orders"] += orders
                if why or slowest > 20:
                    done["found"] += 1
                    print(f"FUZZ {seed}: {why} | {boards} boards, slowest {slowest:.1f} s | {json.dumps(brief)[:700]}", flush=True)

    with ThreadPoolExecutor(jobs) as pool:
        for worker in [pool.submit(work) for _ in range(jobs)]:
            worker.result()
    print(f"FUZZ {dict(done)}, seeds {first} to {next(seeds) - 1}", flush=True)
