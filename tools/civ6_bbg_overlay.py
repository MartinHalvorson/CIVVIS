#!/usr/bin/env python3
"""Write Better Balanced Game's numbers as a CIVVIS rules overlay.

The Civilization Players League plays on Better Balanced Game (BBG), a rules
mod made of SQL that edits the game's own database. This tool runs those edits
on a copy of the database, in the order the mod's own manifest gives, projects
the game before and after through ``civ6_fidelity``, and writes each number the
mod changed into ``mods/better-balanced-game/``.

Only a change the mod made is written, so a place where CIVVIS already differs
from the game stays as it is. Afterwards every projection is read again with the
overlay merged in: a number that still differs must be on ``NOT_CARRIED`` with
its reason, or the run fails.

What an ability, a policy card or a belief does is a row of ``Modifiers``. The
amounts paired with a number of ours in ``civ6_ability_values.py`` are written
like any other. An ability the mod also gives other conditions or another owner
needs a check of the active rows or an explicit entry in ``STILL_DIFFERENT``. A note
that states the old number has to be on ``NOTES`` with the new one. The report
counts the modifiers that are not carried. A policy card is carried whole: the
run fails on any part of one that no number of ours says.

Usage::

    git clone --branch 7.5.1 \\
        https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame.git
    python3 tools/civ6_bbg_overlay.py --mod BetterBalancedGame          # write
    python3 tools/civ6_bbg_overlay.py --mod BetterBalancedGame --check  # compare

It needs the compiled database the game leaves in its Cache directory, so no
hosted runner can run it.
"""

from __future__ import annotations

import argparse
import copy
import json
import re
import shutil
import sqlite3
import sys
import tempfile
import xml.etree.ElementTree as ET
import zlib
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_ability_values as ability_values  # noqa: E402
import civ6_bbg_buildings as structures  # noqa: E402
import civ6_bbg_cities as cities  # noqa: E402
import civ6_bbg_conditions as conditions  # noqa: E402
import civ6_bbg_commanders as commanders  # noqa: E402
import civ6_bbg_dedications as dedications  # noqa: E402
import civ6_bbg_governors as governors  # noqa: E402
import civ6_bbg_liang as liang  # noqa: E402
import civ6_bbg_plaza as plaza  # noqa: E402
import civ6_bbg_preachers as preachers  # noqa: E402
import civ6_bbg_production as production  # noqa: E402
import civ6_bbg_retirements as retirements  # noqa: E402
import civ6_bbg_specialists as specialists  # noqa: E402
import civ6_bbg_supplies as supplies  # noqa: E402
import civ6_bbg_wonders as wonders  # noqa: E402
import civ6_congress as congress  # noqa: E402
import civ6_cpl_units as military  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402

OUT = fidelity.REPO / "mods" / "better-balanced-game"
MANIFEST = "BetterBalancedGame.modinfo"

# The manifest's steps that wait for a lobby option or another mod. The league
# leaves each of these options at the mod's default, and the victory options'
# defaults name a setting the mod's own lobby page never writes. Every other
# condition asks for the expansion or for a leader the full game has.
OPTIONAL_CRITERIA = frozenset(
    """BBS core_bbcc bbcc_cap standard_bbcc no_rng_bbcc legacy_bbcc CVSetting_1
    CVSetting_2 SVSetting_1 SVSetting_2 DVSetting_1 DVSetting_2 RVSetting_1
    RVSetting_2 TerritorialSetting_1 GlobalSetting_1 GlobalSetting_2
    GlobalSetting_BBG_Legacy Settlers_Sent_Back BBGExpanded_WIP
    BBGExpanded_Release ModManager""".split()
)

# A change CIVVIS has no field for, by table, entry and field (None is any).
UNKNOWN_BOOST = "the engine has no such trigger"
NOT_CARRIED: dict[tuple[str, str | None, str | None], str] = {
    # The Standard Rules generator also uses these exclusions. Its separate
    # Nationalism credit predates the BBG trigger and count.
    ("Boosts", "nationalism", "percent"): "the Standard Rules overlay retains its old credit",
}

# Abilities carried by their amount alone: the mod changed something else about
# them too, and this is what is left out.
STILL_DIFFERENT: dict[str, str] = {}

# What the site says an entry does, where that states a number the mod changed.
HALVES = (
    "+{0}% {1} from {2} buildings in a city of 13 Population or more, and another +{0}% "
    "where the {2} earns {3} {1} or more from its own adjacency."
)
NOTES = {
    "beliefs/pantheon/city_patron_goddess":
        "+40% Production toward districts in cities with no specialty district",
    "beliefs/pantheon/god_of_the_forge":
        "+30% Production toward Ancient and Classical era military units",
    "beliefs/pantheon/monument_to_the_gods": "+20% Production toward wonders",
    "beliefs/pantheon/dance_of_the_aurora":
        "Holy Sites get +1 Faith from adjacent flat Tundra tiles",
    "beliefs/pantheon/divine_spark":
        "+1 Great Scientist point from Campuses, +1 Great Prophet point from Holy Sites, "
        "+1 Great Writer point from Theater Squares with an Amphitheater, and +1 Great "
        "Engineer point from Industrial Zones with a Workshop",
    "beliefs/pantheon/earth_goddess":
        "+1 Faith from tiles with Charming or better Appeal, except the City Center",
    "beliefs/pantheon/fertility_rites":
        "+1 Food from Wheat, Cattle, Rice, and Maize; +2 Housing in cities whose City Center "
        "has no fresh water",
    "beliefs/pantheon/god_of_craftsmen":
        "+1 Production and +1 Faith from improved Strategic resources, and +1 of the resource "
        "each turn from every improved source",
    "beliefs/pantheon/god_of_healing": "+1 Culture from Fishing Boats",
    "beliefs/pantheon/god_of_war":
        "+1 Great General point from cities with a Barracks or Stable and +1 with a Military "
        "Academy; +1 Great Admiral point with a Lighthouse and +1 with a Seaport; +1 Great "
        "Merchant point with a Market and +1 with a Stock Exchange",
    "beliefs/pantheon/goddess_of_fire":
        "+3 Faith from Geothermal Fissures, +1 from Volcanic Soil, and +2 from every tile "
        "next to a volcano",
    "beliefs/pantheon/goddess_of_the_hunt": "+1 Food and +2 Gold from Camps",
    "beliefs/pantheon/initiation_rites":
        "A free Warrior in the Capital; training a military or support unit gives Faith worth "
        "25% of its Production cost",
    "beliefs/pantheon/lady_of_the_reeds_and_marshes":
        "+1 Production from Marsh, Oasis, and wetland Natural Wonder tiles, and from "
        "Floodplains that are improved or hold the City Center",
    "beliefs/pantheon/religious_idols":
        "+3 Faith and +3 Gold from Mines over Luxury and Bonus resources",
    "beliefs/pantheon/religious_settlements":
        "+20% Production toward Settlers; new cities start with 2 more tiles; border expansion "
        "is 50% faster",
    "beliefs/pantheon/river_goddess": "+1 Amenity and +1 Faith from Holy Sites beside a River",
    "beliefs/pantheon/sacred_path":
        "Holy Sites get +1 Faith from adjacent Rainforest, Woods, and Marsh tiles",
    "beliefs/pantheon/stone_circles": "+1 Faith and +1 Production from Quarries",
    "beliefs/founder/tithe":
        "+2 Gold for each city following this religion, and +1 more with Theology",
    "beliefs/founder/pilgrimage":
        "+2 Faith for each city following this religion, and +1 more with Theology",
    "beliefs/founder/world_church":
        "+1 Culture for every 3 followers of this religion in other civilizations' cities",
    "beliefs/founder/cross_cultural_dialogue":
        "+1 Science for every 3 followers of this religion in other civilizations' cities",
    "beliefs/founder/lay_ministry":
        "+2 Faith for each Holy Site and +2 Culture for each Theater Square in cities "
        "following this religion",
    "beliefs/founder/stewardship":
        "+2 Science per Campus and +2 Gold per Commercial Hub in cities following this religion",
    "beliefs/follower/divine_inspiration": "Wonders provide +6 Faith",
    "beliefs/worship/mosque":
        "Unlocks the Mosque, which gives +3 Faith and a free Missionary. Missionaries, Apostles "
        "and Inquisitors from this city get 2 extra charges.",
    "beliefs/follower/feed_the_world":
        "Shrines provide +2 Food and Temples +4, and each +1 Housing",
    "beliefs/enhancer/defender_of_the_faith":
        "+3 Combat Strength for your units that are attacked on the land of your own cities "
        "that follow this religion",
    "beliefs/enhancer/holy_waters":
        "+20 healing for the founder's units near any city following this religion",
    "beliefs/follower/jesuit_education":
        "Can purchase Campus and Theater Square buildings with Faith, and the ones every "
        "civilization has cost 15% less to buy",
    "beliefs/follower/religious_community": "Shrines provide +5 Gold and Temples +10",
    "beliefs/follower/warrior_monks":
        "Cities with a Shrine can purchase Warrior Monks with Faith, whoever owns the city; "
        "completing a Holy Site triggers a Culture Bomb",
    "beliefs/follower/work_ethic": "Shrines provide +2 Production and Temples +4",
    "beliefs/follower/zen_meditation": "+1 Amenity in cities with at least 1 specialty district",
    "beliefs/enhancer/holy_order": "Missionary and Apostle purchases cost 25% less",
    "beliefs/enhancer/just_war":
        "+5 Combat Strength for your units on the land of another player's city that follows "
        "this religion",
    "beliefs/worship/cathedral":
        "Unlocks the Cathedral: +3 Faith, and a slot for any Great Work",
    "beliefs/worship/dar_e_mehr":
        "Unlocks the Dar-e Mehr, which gives +3 Faith and +3 Culture",
    "beliefs/worship/pagoda":
        "Unlocks the Pagoda, which gives +3 Faith and +1 Influence Point a turn",
    "beliefs/worship/gurdwara":
        "Unlocks the Gurdwara: +3 Faith, +3 Food and +1 Housing",
    "beliefs/worship/meeting_house":
        "Unlocks the Meeting House: +3 Faith and +3 Production",
    "beliefs/worship/synagogue":
        "Unlocks the Synagogue: +9 Faith",
    "beliefs/worship/wat":
        "Unlocks the Wat: +3 Faith and +3 Science",
    "policies/agoge":
        "+50% Production toward Ancient and Classical melee, anti-cavalry, ranged and recon"
        " units.",
    "policies/arms_race": "+25% Production toward nuclear and thermonuclear devices.",
    "policies/battlefield_medicine":
        "Units heal 10 more each turn in enemy and neutral territory.",
    "policies/caravansaries":
        "+2 Gold from all Trade Routes, and +1 Production from international ones.",
    "policies/collectivization":
        "+4 Food and +4 Production from each Trade Route between your own cities, and +4 Gold"
        " from all Trade Routes.",
    "policies/colonial_offices":
        "+15% growth, +10% Production, and +3 Loyalty in cities 8 or more tiles from the Capital.",
    "policies/colonial_taxes":
        "+25% Gold and +10% Production in cities 8 or more tiles from the Capital.",
    "policies/communications_office":
        "In each city with a Governor, +2 Loyalty a turn for each title spent on them: the"
        " appointment and each promotion.",
    "policies/craftsmen":
        "+50% Industrial Zone adjacency bonuses, and +2 Production in cities with an "
        "Industrial Zone.",
    "policies/discipline": "+10 Combat Strength against Barbarians, and +1 Sight for Recon units.",
    "policies/drill_manuals":
        "+2 Niter and +2 Coal each turn once they are revealed, and one more from each "
        "improved source.",
    "policies/empirical_method": "+100% Campus adjacency bonuses.",
    "policies/equestrian_orders":
        "+2 Horses and +2 Iron each turn once they are revealed, and one more from each "
        "improved source.",
    "policies/feudal_contract":
        "+50% Production toward melee, anti-cavalry, ranged and recon units up to the"
        " Renaissance era.",
    "policies/force_modernization":
        "Upgrading a unit costs 50% less Gold and 50% fewer Strategic resources, and training"
        " one costs 50% fewer of them too.",
    "policies/grande_armee":
        "+50% Production toward melee, anti-cavalry, ranged and recon units up to the"
        " Industrial era.",
    "policies/gunboat_diplomacy":
        "+4 Influence points a turn, and +1 Gold for each Envoy you have at a city-state.",
    "policies/hard_shell_explosives":
        "+50% Production toward siege units up to the Renaissance era.",
    "policies/insulae": "+1 Housing in cities with at least 1 specialty district.",
    "policies/kolkhoz": "+2 Food and +2 Production for each Campus and Industrial Zone.",
    "policies/liberalism": "+1 Amenity in cities with at least 1 specialty district.",
    "policies/master_artisans": "+100% Industrial Zone adjacency bonuses.",
    "policies/medina_quarter": "+1 Housing for each specialty district.",
    "policies/military_command_center":
        "+30% Production toward Encampments, Harbors, Aerodromes, and their buildings.",
    "policies/military_first":
        "+50% Production toward melee, anti-cavalry, ranged and recon units of every era.",
    "policies/military_research":
        "+1 Science from Armories, Shipyards, and Medieval Walls, and +2 from Military "
        "Academies, Seaports, Hangars, and Renaissance Walls.",
    "policies/military_standardization": "Upgrading a unit costs 45% less Gold.",
    "policies/modern_drill":
        "+50% Production toward melee, anti-cavalry, ranged and recon units up to the Modern"
        " era.",
    "policies/natural_philosophy":
        "+50% Campus adjacency bonuses, and +1 Science in cities with a Campus.",
    "policies/naval_guilds": "+100% Production toward naval units up to the Medieval era.",
    "policies/naval_infrastructure":
        "+50% Harbor adjacency bonuses, and +2 Gold in cities with a Harbor.",
    "policies/praetorium":
        "+4 Loyalty a turn in each city with a Governor, and +20% Production in cities you"
        " conquered.",
    "policies/prosperity_pact": "+5 Alliance Points each turn with every ally.",
    "policies/raj":
        "Trade Routes to city-states earn +2 Gold, Science, Culture, and Faith, and +1 Food "
        "and Production.",
    "policies/religious_orders":
        "+5 Religious Strength for your religious units, and they spread 50% more in cities"
        " of other civilizations.",
    "policies/resource_management":
        "+2 Aluminum and +2 Oil each turn once they are revealed, and one more from each "
        "improved source. +2 Production on improved strategic resources.",
    "policies/retinues":
        "Upgrading a unit costs 50% fewer Strategic resources, and so does training one.",
    "policies/siege": "+50% Production toward siege units up to the Medieval era.",
    "policies/sovereign_state": "Your units can enter the territory of every city-state.",
    "policies/sports_media":
        "+100% Theater Square adjacency bonuses, and +1 Amenity in every city.",
    "policies/strategic_air_force":
        "+50% Production toward fighters from the Modern era, and bombers and Carriers from "
        "the Atomic era.",
    "policies/third_alternative":
        "+2 Culture and +4 Gold from Research Labs, Military Academies, Seaports, and power "
        "plants.",
    "policies/town_charters":
        "+50% Commercial Hub adjacency bonuses, and +2 Gold in cities with a Commercial Hub.",
    "policies/trench_warfare": "+50% Production toward siege units of every era.",
    "policies/triangular_trade":
        "+4 Gold and +1 Faith from Trade Routes, and +1 Production from international ones.",
    "policies/bastions": "+6 Defense Strength for your cities.",
    "policies/defense_of_motherland":
        "+50% Production toward support units of the Modern era and later.",
    "policies/free_market": HALVES.format(100, "Gold", "Commercial Hub", 4),
    "governments/autocracy":
        "+1 to every yield for a Government Plaza, a Diplomatic Quarter and each building in"
        " them. A Monument pays +1 Food and +1 Production in a city with a specialty"
        " district. +10% Production toward wonders.",
    "governments/oligarchy":
        "+1 Combat Strength for each promotion a unit has. +40% combat experience. Civilian"
        " and support units have +1 Movement if they start their turn in friendly territory.",
    "governments/monarchy":
        "+1 Housing for each level of Walls, and +2 Culture from Renaissance Walls. +50%"
        " Influence points.",
    "governments/merchant_republic":
        "+10% Gold in cities with a Governor. Ships and embarked units have +1 Movement."
        " +15% Production toward districts.",
    "governments/communism":
        "+1 Production for each Citizen in cities with a Governor. +10% Science in cities"
        " with a Campus. 30% less Tourism to and from other governments.",
    "governments/democracy":
        "+5 Food, +2 Production and +4 Gold for both cities from Trade Routes to an ally's"
        " city or to a city-state you are Suzerain of. Gold buys at 15% less. A city with 8"
        " Amenities to spare makes 4% more Gold, Culture and Faith.",
    "governments/fascism":
        "+5 Combat Strength for every unit, and +50% Production toward units. 30% less"
        " Tourism to and from other governments.",
    "governments/corporate_libertarianism":
        "+5 Combat Strength for every unit. +25% Gold in a city with a Commercial Hub, and"
        " +50% Production toward military units in one with a Harbor, an Encampment or an"
        " Aerodrome. +5 Oil, Aluminum and Uranium a turn, and 1 more of each Strategic"
        " resource from every improvement on one. 40% less Tourism to and from other"
        " governments.",
    "governments/digital_democracy":
        "+2 Amenities in every city, +2 Culture from each specialty district and +2 Tourism"
        " from each district. The Tourism of others is worth 50% less here.",
    "governments/synthetic_technocracy":
        "+10 Power in every city, +50% Production toward the projects of the space race, and"
        " +100% toward the Campus, Harbor, Industrial Zone and Spaceport and their buildings."
        " 40% less Tourism to and from other governments.",
    "policies/gov_autocracy":
        "+1 to every yield for a Government Plaza, a Diplomatic Quarter and each building in"
        " them, and +1 Food and +1 Production from a Monument in a city with a specialty"
        " district: from Autocracy, kept under another government.",
    "policies/gov_oligarchy":
        "+1 Combat Strength for each promotion a unit has, and +40% combat experience: from"
        " Oligarchy, kept under another government.",
    "policies/gov_monarchy":
        "+1 Housing for each level of Walls, and +2 Culture from Renaissance Walls: from"
        " Monarchy, kept under another government.",
    "policies/gov_merchant_republic":
        "+10% Gold in cities with a Governor, and +1 Movement for ships and embarked units:"
        " from Merchant Republic, kept under another government.",
    "policies/gov_fascism":
        "+5 Combat Strength outside your own territory: from Fascism, kept under another"
        " government.",
    "policies/gov_democracy":
        "+5 Food, +2 Production and +4 Gold for both cities from each Trade Route to an ally"
        " or to a city-state you are Suzerain of: from Democracy, kept under another"
        " government.",
    "promotions/ambush": "+15 Combat Strength.",
    "promotions/battlecry": (
        "+5 Combat Strength when attacking Melee, Anti-Cavalry, Ranged, Recon, Warrior Monk or Nihang units."
    ),
    "promotions/embolon": "+5 Combat Strength against naval units.",
    "promotions/garrison": "+7 Combat Strength while in a district or a Fort.",
    "policies/gov_communism":
        "+1 Production for each Citizen in cities with a Governor: from Communism, kept under"
        " another government.",
    "policies/grand_opera": HALVES.format(100, "Culture", "Theater Square", 3),
    "policies/limes": "+50% Production toward Walls of every level.",
    "policies/martial_law":
        "+10 Loyalty a turn in each city with a military unit in its City Center or"
        " Encampment, but 50% more war weariness.",
    "policies/professional_army": "Upgrading a unit costs 40% less Gold.",
    "policies/rationalism": HALVES.format(50, "Science", "Campus", 3),
    "policies/simultaneum": HALVES.format(100, "Faith", "Holy Site", 3),
    "promotions/cobra_strike": "+7 Combat Strength.",
    "promotions/exploding_palms": "+5 Combat Strength.",
    "promotions/line_of_battle": "+5 Ranged Strength against naval units.",
    "civs/America": [
        ("Emancipation Proclamation:", "Emancipation Proclamation: +100% Production toward Aqueducts and Industrial Zones."),
    ],
    "civs/Australia": [
        (
            "A coastal city has +3 Housing.",
            "A coastal city has +3 Housing. From Early Empire, a Charming City Center "
            "has +1 Amenity and a Breathtaking one has +2. From Political Philosophy, "
            "each Pasture pays +1 Production.",
        ),
        (
            "Twice the Production for 10 turns after another civilization declares war on "
            "Australia, and after Australia liberates a city",
            "Half as much Production again for 10 turns after Australia liberates a city",
        ),
    ],
    "civs/Indonesia": [
        ("Warships can be bought with Faith.", "Warships and Harbor buildings can be bought with Faith."),
        (
            "A City Center on the coast pays +2 Faith.",
            "From Sailing, City Centers beside Coast or Lake give +2 Faith. Specialty "
            "districts beside Coast or Lake give +1 Faith from Sailing and +2 from Shipbuilding.",
        ),
    ],
    "civs/Babylon": (
        "Enuma Anu Enlil: Each Library brings a random Eureka.\n"
        "Ninu Ilu Sirum: The first district of each specialty brings the cheapest "
        "building it can hold."
    ),
    "civs/Byzantium": [
        ("+3 Combat Strength and Religious", "+2 Combat Strength and Religious"),
    ],
    "civs/China": [
        (
            "pays 50% of the technology or civic, not 40%. A finished Wonder brings a random "
            "Eureka and a random Inspiration of its era.",
            "pays 45% of the technology or civic.",
        ),
        (
            "Canals need only Masonry.",
            "Canals need only Masonry. Each Wonder provides +1 Food. Finishing one grants "
            "a random Eureka and Inspiration of its era. A Great Wall segment beside at least "
            "one other segment earns +1 Gold and +1 Faith.",
        ),
    ],
    "civs/Canada": [
        (
            "and tiles cost half the Gold.",
            "and tiles cost half the Gold. On Tundra, Pastures and City Centers pay +1 Food.",
        ),
    ],
    "civs/Cree": [
        ("Pottery brings a Trader and one more", "Pottery brings one more"),
    ],
    "civs/Egypt": [
        (
            "Mediterranean's Bride:",
            "Mediterranean's Bride: Cities founded on rivers have +15% Production toward "
            "Commercial Hubs and Theater Squares.",
        ),
    ],
    "civs/England": [
        ("+20% Production toward Industrial Zone buildings. Military", "Military"),
        ("pays 4 more", "pays 3 more"),
    ],
    "civs/Ethiopia": [
        (
            "+4 Combat Strength in fights over Hills. A city on Hills also makes Science and "
            "Culture, each worth 15%",
            "A city on Hills or on a resource also makes Science and Culture, each worth 10%",
        ),
    ],
    "civs/Gaul": [
        (
            "as Culture. Melee, anti-cavalry and ranged units have +2",
            "as Culture, once Gaul has Bronze Working. Melee and anti-cavalry units have +1",
        ),
    ],
    "civs/Georgia": [
        ("counts as two.", "counts as two. Each Envoy at a city-state earns +1 Faith."),
        ("Faith worth 50%", "Faith worth 100%"),
    ],
    "civs/Germany": [
        ("against city-states", "against city-states and against unique units"),
    ],
    "civs/Hungary": [
        ("+2 Movement and +5 Combat Strength, and cost", "+1 Movement and cost"),
        ("brings 2 Envoys", "brings an Envoy"),
    ],
    "civs/Japan": [
        (
            "A district has +1 adjacency for each district beside it, twice the usual.",
            "Each adjacent district gives +1 adjacency. Under Tokugawa, Commercial Hubs and "
            "Harbors get +1 for every two instead. Rivers give no Gold to Japan's Commercial "
            "Hubs. Tokugawa's domestic Trade Routes gain +0.5 Science and +0.5 Culture per "
            "specialty district at the destination, rising to +1 Science at Education and "
            "+1 Culture at Humanism.",
        ),
        ("+5 Combat Strength", "+3 Combat Strength"),
    ],
    "civs/Khmer": [
        ("+1 Amenity and +1 Faith for each citizen", "+1 Amenity"),
    ],
    "civs/Kongo": [
        ("+4 Gold and +1 Faith", "+4 Gold and +2 Faith"),
        (
            "Great Artist, Merchant and Musician points come 50% faster.",
            "Great Artist, Writer and Musician points come 50% faster. "
            "Nzinga Mbande also earns Great Merchant points 50% faster. Her cities with "
            "an Mbanza earn 15% more Gold and Culture. Each adjacent Mbanza pays a "
            "Commercial Hub +2 Gold and a Theater Square +2 Culture.",
        ),
        (
            "When a religion that most of its cities follow takes on a belief, Kongo gets "
            "what the belief gives the founder.",
            "Each city following a religion earns +1 Gold and +0.2 Culture per citizen.",
        ),
    ],
    "civs/Korea": [
        (
            "A city with a Governor makes 3% more Science and Culture for each of the Governor's "
            "titles, the first included.",
            "A Governor gives the city +1 Amenity. Each title of an established Governor adds "
            "30% Science to Campus buildings. Feudalism grants a title. From then on, cities "
            "Seondeok founded make 10% less of each yield without a Governor.",
        ),
    ],
    "civs/Macedon": [
        (
            "one for its Theater Square.",
            "one for its Theater Square. Each conquest gives every city 20% more Production "
            "for ten turns, refreshing the duration.",
        ),
        (
            "with a World Wonder.",
            "with a World Wonder. Killing a unit pays Science worth 40% of its Combat Strength.",
        ),
    ],
    "civs/Mali": (
        "Songs of the Jeli: Desert pays +2 Food, but not under a City Center, an Oasis or "
        "Floodplains. Farms can stand on Desert, and on Desert Hills with Civil "
        "Engineering. A Mine on Desert pays +2 Gold. From Foreign Trade, the Capital and "
        "every City Center on Desert pay +2 Faith. Commercial Hub buildings can be bought "
        "with Faith.\n"
        "Sahel Merchants: +10% Production toward Holy Sites and their buildings. One more "
        "Trade Route at Banking."
    ),
    "civs/Maori": (
        "Mana: Unimproved Woods and Rainforest pay +1 Production at Early Empire, "
        "+1 more at Mercantilism and +2 more at Conservation. Fishing Boats pay +1 Food "
        "at Celestial Navigation. The Maori cannot harvest resources or have Great Writers.\n"
        "Kupe's Voyage: Premier practice starts on land. Settlers can embark at Sailing. "
        "Shipbuilding adds +2 Movement to embarked units. The Palace gives +3 Housing. "
        "Ordinary BBG keeps the Ocean opening, starting technologies and voyage gifts."
    ),
    "civs/Mapuche": [
        (
            "+10 Combat Strength against Free Cities and civilizations",
            "+3 Combat Strength against civilizations",
        ),
        (
            "takes 20 Loyalty from the city, or 40 if its owner is in such an age.",
            "takes 15 Loyalty from the city, or 30 if its owner is in such an age. "
            "A city with an active Encampment gets +1 Appeal.",
        ),
    ],
    "civs/Maya": [
        ("start with a Builder and make 10%", "make 5%"),
        ("make 15% less", "make 10% less"),
        ("+5 Combat Strength", "+3 Combat Strength"),
    ],
    "civs/Norway": [
        ("Knarr:", "Knarr: +50% Production toward Holy Sites."),
    ],
    "civs/Mongolia": [
        (
            "Light and heavy cavalry and Keshigs have +3 Combat Strength, and can",
            "Light cavalry and Keshigs have +3 Combat Strength. They and heavy cavalry can",
        ),
    ],
    "civs/Nubia": [
        ("toward ranged units", "toward land and naval ranged units"),
        (
            "a Nubian Pyramid beside its City Center.",
            "a working Nubian Pyramid. The Pyramid earns +1 Production per adjacent Encampment "
            "or Aerodrome and +2 Gold and +1 Culture per adjacent Government Plaza or Diplomatic Quarter.",
        ),
    ],
    "civs/Ottomans": [
        ("+5 Combat Strength against districts", "+3 Combat Strength against districts"),
    ],
    "civs/Persia": [
        (
            "Trade Routes between Persia's own cities earn +2 Gold and +1 Culture.",
            "Trade Routes between Persia's own cities earn +2 Gold, another +2 at Banking "
            "and another +2 at Economics. Cyrus also earns +1 Culture, another +2 at Medieval "
            "Faires and another +2 at Urbanization. Nader Shah earns +1 Science instead, another "
            "+2 at Education and another +2 at Scientific Theory.",
        ),
        (
            "+2 Movement for 10 turns after declaring a Surprise War. Declaring one causes",
            "+3 Combat Strength for units that attack. Declaring a Surprise War causes",
        ),
    ],
    "civs/Scythia": [
        (
            "+5 Combat Strength when attacking a wounded unit",
            "+3 Combat Strength when attacking a wounded unit, +5 from the Medieval Era",
        ),
    ],
    "civs/Spain": [
        (
            "Cities off the Capital's continent start with a Builder and have +25% Production toward districts.",
            "Cities 8 or more tiles from the Capital have +25% Production toward districts.",
        ),
        ("other religions completely.", "other religions completely. Missionaries cost 25% less."),
        ("+5 Combat Strength and Religious", "+3 Combat Strength and Religious"),
        ("Fleets and Armadas both come with Mercantilism.",
         "Fleets come with Mercenaries and Armadas with Nationalism."),
        (", and three times as much between continents.",
         ". An international route between continents doubles these bonuses."),
    ],
    "civs/Sumeria": [
        (
            "Against an enemy they share, Sumeria and its ally have +5 Combat Strength, both "
            "get what either pillages, and their units learn from each other's fights within 5 "
            "tiles.",
            "+1 Combat Strength and +2 Influence a turn for each level of its strongest "
            "alliance.",
        ),
    ],
    "civs/Sweden": [
        (
            "50 Diplomatic Favor for each Great Person, at Standard speed. +1 Great Scientist "
            "point from each University and +1 Great Engineer point from each Factory.",
            "20 Diplomatic Favor for each Great Person at Standard speed. +50% Production "
            "toward Campus, Industrial Zone and Government Plaza buildings. +1 Great Scientist "
            "point from each Campus building and +1 Great Engineer point from each Industrial Zone building.",
        ),
    ],
    "civs/Vietnam": [
        (
            "+10 Combat Strength on Vietnam's own land and +5 elsewhere",
            "+4 Combat Strength on Vietnam's own land and +2 elsewhere",
        ),
        (
            "+2 Movement on Vietnam's own land and +1 elsewhere",
            "+2 Movement on Vietnam's own land; elsewhere only a Voi Chiến has more, +1",
        ),
    ],
    "civs/Zulu": [
        ("Both have 5 more", "Both have 2 more"),
    ],
}


# ---------------------------------------------------------------- the mod's SQL


def steps(mod: Path) -> list[tuple[str, list[str]]]:
    """The manifest's database steps in the order the game runs them."""
    found = []
    actions = ET.parse(mod / MANIFEST).getroot().find("InGameActions")
    for place, action in enumerate(actions if actions is not None else ()):
        if action.tag != "UpdateDatabase":
            continue
        wants = {(entry.text or "").strip() for entry in action.findall("Criteria")}
        if wants & OPTIONAL_CRITERIA:
            continue
        order = int(action.findtext("Properties/LoadOrder") or 0)
        files = [(entry.text or "").strip() for entry in action.iter("File")]
        found.append((order, place, action.get("id") or "", files))
    return [(name, files) for _, _, name, files in sorted(found)]


def statements(sql: str):
    """Each statement of a script, whole, a trigger's own semicolons included."""
    held = ""
    for line in sql.splitlines(True):
        held += line
        if sqlite3.complete_statement(held):
            yield held
            held = ""
    if held.strip():
        yield held


def run_mod(mod: Path, stock: Path, out: Path) -> int:
    """Run the mod on a copy of ``stock``. Returns how many statements ran; one
    that fails stops the run, since the game would have stopped there too."""
    shutil.copyfile(stock, out)
    connection = sqlite3.connect(out, isolation_level=None)
    # The game's own function, called by a trigger for each new type's Hash.
    # Nothing here reads that column; it has to be unlike the others.
    connection.create_function("Make_Hash", 1, lambda name: zlib.crc32(str(name).encode()))
    ran = 0
    try:
        for _, files in steps(mod):
            for name in files:
                script = mod / name
                # The manifest lists three files the mod no longer ships.
                if not script.is_file():
                    print(f"not in the mod: {name}", file=sys.stderr)
                    continue
                for statement in statements(script.read_text(encoding="utf-8-sig")):
                    try:
                        connection.execute(statement)
                    except sqlite3.Error as error:
                        raise SystemExit(f"{name}: {error}\n{statement.strip()[:400]}")
                    ran += 1
    finally:
        connection.close()
    return ran


# --------------------------------------------------------------- what it changed


def whole(value):
    """A number without a needless fraction, sets as sorted lists."""
    if isinstance(value, float) and value.is_integer():
        return int(value)
    if isinstance(value, (set, frozenset, list, tuple)):
        return sorted(value) if isinstance(value, (set, frozenset)) else [whole(v) for v in value]
    if isinstance(value, dict):
        return {key: whole(entry) for key, entry in value.items()}
    return value


def leaders_called(connection: sqlite3.Connection, civ: str, name: str) -> list[str]:
    """The ids of a civilization's leaders that a name of ours can mean."""
    words = set(re.sub(r"[^a-z ]", "", name.lower().replace("-", " ")).split())
    leaders = {
        leader: set(leader.removeprefix("LEADER_").lower().split("_"))
        for (leader,) in connection.execute(
            "select LeaderType from CivilizationLeaders where CivilizationType = ?",
            (f"CIVILIZATION_{civ.upper().replace(' ', '_')}",),
        )
    }
    # Either spelling can be the longer one: Mvemba a Nzinga is LEADER_MVEMBA,
    # and Peter is LEADER_PETER_GREAT.
    found = [leader for leader, spelled in leaders.items() if spelled <= words]
    return found or [leader for leader, spelled in leaders.items() if words <= spelled]


def seated_leader(connection: sqlite3.Connection, civ: str, name: str) -> str:
    """The game's id for the leader CIVVIS seats for a civilization."""
    found = leaders_called(connection, civ, name)
    if len(found) != 1:
        raise SystemExit(f"{civ}: which leader is {name}? {found}")
    return found[0]


def drop_rules_for_others(database: fidelity.Database, path: Path, ours: Ours) -> None:
    """Keep the adjacency rules that hold for the players CIVVIS seats.

    The game writes a bonus of one leader as a rule for everybody with all the
    others excluded, and a bonus one leader lacks as a rule with that one
    excluded. A unique district is judged by its own leader, and a common one by
    most of them.
    """
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        holders: dict[str, set[str]] = {}
        for trait, leader in connection.execute(
            "select TraitType, LeaderType from LeaderTraits union "
            "select c.TraitType, l.LeaderType from CivilizationTraits c "
            "join CivilizationLeaders l using (CivilizationType)"
        ):
            holders.setdefault(trait, set()).add(leader)
        without: dict[str, set[str]] = {}
        for rule, trait in connection.execute(
            "select YieldChangeId, TraitType from ExcludedAdjacencies"
        ):
            without.setdefault(rule, set()).update(holders.get(trait, ()))
        leaders = connection.execute("select count(*) from CivilizationLeaders").fetchone()[0]
        rows = database.tables["District_Adjacencies"]
        for key, row in list(rows.items()):
            excluded = without.get(row["YieldChangeId"], set())
            district = fidelity.slug(row["DistrictType"], "DISTRICT_")
            civ = ours.file("districts").get(district, {}).get("unique_to")
            if excluded and civ:
                leader = seated_leader(connection, civ, ours.file("civs")[civ]["leader"])
                dropped = leader in excluded
            else:
                dropped = len(excluded) * 2 > leaders
            if dropped:
                del rows[key]
    finally:
        connection.close()


def drop_abilities_moved_to_others(
    database: fidelity.Database, stock: fidelity.Database, path: Path, ours: Ours
) -> None:
    """Take out what the mod gives to a leader CIVVIS does not seat.

    It makes some abilities of a civilization those of one leader: only the
    Victoria of the Age of Steam builds Industrial Zones faster in it. A
    civilization whose leader is not found by name keeps all of them.
    """
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        elsewhere: set[str] = set()
        for civ, entry in ours.file("civs").items():
            seated = leaders_called(connection, civ, entry["leader"])
            if len(seated) == 1:
                elsewhere |= {
                    leader
                    for (leader,) in connection.execute(
                        "select b.LeaderType from CivilizationLeaders a join CivilizationLeaders b "
                        "using (CivilizationType) where a.LeaderType = ?",
                        seated,
                    )
                } - set(seated)
        holders: dict[str, set[str]] = {}
        for trait, leader in connection.execute("select TraitType, LeaderType from LeaderTraits"):
            holders.setdefault(trait, set()).add(leader)
        civ_traits = {
            trait for (trait,) in connection.execute("select TraitType from CivilizationTraits")
        }
    finally:
        connection.close()
    rows = database.tables["TraitModifiers"]
    for key, row in list(rows.items()):
        trait = row["TraitType"]
        if key in stock.tables["TraitModifiers"] or trait in civ_traits:
            continue
        if holders.get(trait) and holders[trait] <= elsewhere:
            del rows[key]


def drop_modifiers_taken_away(database: fidelity.Database, ours: Ours) -> None:
    """Take off our cards and governments what ``modifiers.json`` attaches to
    them and the mod does not any more."""
    for file, (table, prefix) in ability_values.WHOLE.items():
        for name, entry in ours.file(file).items():
            attached = entry.get("modifiers", [])
            kept = [
                modifier for modifier in attached
                if (prefix + name.upper(), modifier.upper()) in database.tables[table]
            ]
            if kept != attached:
                put(entry, "modifiers", kept or None)


def drop_level_above_ecstatic(database: fidelity.Database) -> None:
    """Take out a happiness level the mod adds over the best one.

    BBG reuses the row of Unhappy for a level from 8 Amenities up, so that the
    game's own menu shows it, and lets Unrest and Displeased close the gap. Its
    rates are Ecstatic's: only two abilities ask whether a city is on it.
    """
    levels = database.tables["Happinesses"]
    best = next(row for row in levels.values() if row["HappinessType"] == "HAPPINESS_ECSTATIC")
    rates = ("GrowthModifier", "NonFoodYieldModifier")
    for key, row in list(levels.items()):
        if float(row.get("MinimumAmenityScore") or 0) <= float(best["MinimumAmenityScore"]):
            continue
        if any(float(row[rate]) != float(best[rate]) for rate in rates):
            raise SystemExit(f"{row['HappinessType']} has rates of its own over Ecstatic")
        del levels[key]


def name_new_cards(database: fidelity.Database) -> None:
    """Call the mod's own cards what the game calls a card. Three of its
    fourteen are BBG_MODERN_DRILL and BBG_POLICY_..."""
    for table, fields in (
        ("Policies", ("PolicyType",)),
        ("PolicyModifiers", ("PolicyType",)),
        ("ObsoletePolicies", ("PolicyType", "ObsoletePolicy")),
    ):
        for row in database.tables[table].values():
            for field in fields:
                if (name := row.get(field) or "").startswith("BBG_"):
                    row[field] = f"POLICY_{name.removeprefix('BBG_').removeprefix('POLICY_')}"


def changes(before: dict[str, dict], after: dict[str, dict], every_row: bool = False):
    """(entry, field, new value) for every field the mod changed, in the rows
    both have or in every row."""
    for entry in sorted(set(before) | set(after) if every_row else set(before) & set(after)):
        old, new = before.get(entry, {}), after.get(entry, {})
        for field in sorted(set(old) | set(new)):
            if old.get(field) != new.get(field):
                yield entry, field, whole(new.get(field))


# --------------------------------------------------------- writing it our way


def put(entry: dict, field: str, value) -> None:
    """Set a field, or drop it when the game has nothing there."""
    if value is None or value == "" or value == {} or value == []:
        entry.pop(field, None)
    elif value != entry.get(field, 0 if value == 0 else None) or field in entry:
        entry[field] = value


def put_plunder(entry: dict, value) -> None:
    put(entry, "plunder_type", value[0] if value else None)
    put(entry, "plunder_amount", value[1] if value else None)


def improvement_sites(database: fidelity.Database) -> dict[str, dict]:
    """BBG's changes to how Builders can place improvements and the Appeal they give."""
    return {
        fidelity.slug(row["ImprovementType"], "IMPROVEMENT_"): {
            "one_per_city": fidelity.truthy(row.get("OnePerCity")),
            "same_adjacent_valid": fidelity.truthy(row.get("SameAdjacentValid"), True),
            "adjacent_appeal": fidelity.number(row.get("Appeal")),
        }
        for row in database.rows("Improvements")
    }


def unit_prerequisites(ours: dict, theirs: dict, catalogue: dict) -> None:
    """Align the host spelling and preserve alternatives from Unit_BuildingPrereqs."""
    if "phoenicia_bireme" in theirs:
        if "bireme" in theirs:
            raise ValueError("ambiguous Bireme row")
        theirs["bireme"] = theirs.pop("phoenicia_bireme")
    # The stock audit joins equivalent building families with " or ".
    # Keep the single requirement distinct so losing the Armory removes it.
    for name, row in theirs.items():
        needed = row.get("requires_building") or ""
        if " or " in needed:
            row["requires_building"] = None
            row["requires_any_buildings"] = needed.split(" or ")
    for name, row in ours.items():
        if name in theirs and ("requires_any_buildings" in theirs[name]
                               or "requires_any_buildings" in catalogue[name]):
            row["requires_any_buildings"] = catalogue[name].get("requires_any_buildings", [])


def league_audits(database: fidelity.Database):
    """Compare placement and Appeal in both passes, including the generated overlay."""
    for table, ours, theirs in fidelity.audits(database):
        if table == "Units":
            unit_prerequisites(ours, theirs, fidelity.load_ours("units"))
        if table == "Improvements":
            for name, entry in fidelity.load_ours("improvements").items():
                ours[name].update({
                    "one_per_city": entry.get("one_per_city", False),
                    "same_adjacent_valid": entry.get("same_adjacent_valid", True),
                    "adjacent_appeal": entry.get("effects", {}).get("adjacent_appeal", 0),
                })
            for name, sites in improvement_sites(database).items():
                theirs[name].update(sites)
        yield table, ours, theirs


def put_land(entry: dict, value) -> None:
    """A lake is a coast tile to the game and a terrain of its own here."""
    land = set(value or ())
    if "coast" in land and "lake" in entry.get("terrain", ()):
        land.add("lake")
    put(entry, "terrain", sorted(land))


class Ours:
    """CIVVIS's rule files, with the mod's numbers written into them."""

    def __init__(self) -> None:
        self.shipped: dict[str, dict] = {}
        self.files: dict[str, dict] = {}

    def file(self, name: str) -> dict:
        if name not in self.files:
            path = fidelity.REPO / "data" / f"{name}.json"
            self.shipped[name] = json.loads(path.read_text(encoding="utf-8"))
            self.files[name] = copy.deepcopy(self.shipped[name])
        return self.files[name]

    def models(self, table: str, entry: str) -> bool:
        """Whether CIVVIS has this row at all."""
        if table == "RandomEvents":
            return True
        if table == "GoodyHuts":
            category, _, subtype = entry.partition("/")
            return subtype in self.file("goody_huts").get(category, {})
        if table in ("Boosts", "ImprovementUpgrades"):
            return self.tree(entry) is not None
        return table not in FILES or entry in self.file(FILES[table])

    def tree(self, node: str) -> str | None:
        return next((tree for tree in ("techs", "civics") if node in self.file(tree)), None)

    def write(self, table: str, entry: str, field: str, value) -> bool:
        """Write one change. False when CIVVIS has nowhere to put it."""
        writer = getattr(self, f"_{table.lower()}", None)
        if writer is not None:
            return writer(entry, field, value)
        if table not in FILES:
            return False
        put(self.file(FILES[table])[entry], field, value)
        return True

    def _globalparameters(self, name: str, _field: str, value) -> bool:
        parameters = self.file("parameters")
        if name.lower() not in parameters:
            return False
        parameters[name.lower()] = value
        return True

    def _abilities(self, path: str, _field: str, value) -> bool:
        name, *keys, last = path.split("/")
        entry = self.file(name)
        for key in keys:
            entry = entry.setdefault(key, {})
        # An effect that is worth nothing is one the entry does not have.
        if value == 0 and name != "abilities":
            entry.pop(last, None)
        else:
            entry[last] = value
        return True

    def _unitproductioncards(self, name: str, _field: str, value) -> bool:
        ability_values.write_unit_production(
            self.file("policies")[name], {kind: whole(row) for kind, row in value.items()}
        )
        return True

    def _happinesses(self, band: str, field: str, value) -> bool:
        put(self.file("parameters")["happiness"][band], field, value)
        return True

    def _worldcongress(self, name: str, field: str, value) -> bool:
        return congress.write(self.file("parameters")["world_congress"][name], field, value)

    def remove(self, table: str, entry: str) -> bool:
        """Drop a row the mod drops. False when CIVVIS has no such row."""
        if table == "Happinesses":
            rows = self.file("parameters")["happiness"]
        elif table == "WorldCongress":
            rows = self.file("parameters")["world_congress"]
        elif table in FILES:
            rows = self.file(FILES[table])
        else:
            return False
        return rows.pop(entry, None) is not None

    def _districts(self, name: str, field: str, value) -> bool:
        entry = self.file("districts")[name]
        put_plunder(entry, value) if field == "plunder" else put(entry, field, value)
        return True

    def _adjacency(self, name: str, field: str, value) -> bool:
        entry = self.file("districts")[name]
        source, _, yield_name = field.rpartition("_")
        if (source not in ADJACENCY_KINDS and source not in self.file("districts")
                and not self.file("features").get(source, {}).get("natural_wonder")):
            return False
        sources = entry.setdefault("adjacency", {})
        kept = {**sources.get(source, {}), yield_name: value or 0}
        put(sources, source, {key: amount for key, amount in kept.items() if amount})
        return True

    def _boosts(self, node: str, field: str, value) -> bool:
        if str(value).startswith("?"):
            return False
        # A trigger asked for once is written without a count.
        boost = self.file(self.tree(node))[node].setdefault("boost", {})
        put(boost, field, None if field == "count" and value in (0, 1) else value)
        return True

    def _goodyhuts(self, name: str, field: str, value) -> bool:
        category, _, subtype = name.partition("/")
        if field == "amount":
            return False
        put(self.file("goody_huts")[category][subtype], field, value)
        return True

    def _resources(self, name: str, field: str, value) -> bool:
        entry = self.file("resources")[name]
        put_land(entry, value) if field == "terrain" else put(entry, field, value)
        return True

    def _improvements(self, name: str, field: str, value) -> bool:
        entry = self.file("improvements")[name]
        if field == "plunder":
            put_plunder(entry, value)
        elif field == "housing":
            # The game counts an improvement's Housing in halves.
            put(entry, field, whole((value or 0) / 2))
        elif field == "terrain":
            put_land(entry, value)
        elif field == "feature":
            gated = set(entry.get("feature_after_civic", ()))
            put(entry, field, sorted(set(value or ()) - gated))
        elif field == "same_adjacent_valid":
            # False is meaningful here. Missing means the improvement can touch itself.
            if value:
                entry.pop(field, None)
            else:
                entry[field] = False
        elif field == "adjacent_appeal":
            put(entry.setdefault("effects", {}), field, value or None)
        elif field == "tourism_from":
            if value and value not in fidelity.TOURISM_EFFECTS:
                return False
            effects = entry.setdefault("effects", {})
            for source, effect in fidelity.TOURISM_EFFECTS.items():
                put(effects, effect, 1 if source == value else None)
        else:
            put(entry, field, value if value is not False else None)
        return True

    def _improvementupgrades(self, node: str, field: str, value) -> bool:
        grants = self.file("tree_effects")[self.tree(node)]
        if value or node in grants:
            put(grants.setdefault(node, {}), field, value or None)
        return True

    def _wonders(self, name: str, field: str, value) -> bool:
        entry = self.file("wonders")[name]
        effects = entry.get("effects", {})
        if field == "flat_only":
            put(entry, "hills", False if value else None)
        elif field in ("yields", "regional_range") and "regional_faith" in effects:
            # Jebel Barkal's Faith for the cities around it is an effect here.
            if value:
                return False
            effects.pop("regional_faith" if field == "yields" else "regional_faith_range", None)
        else:
            put(entry, field, value)
        return True

    def _policies(self, name: str, field: str, value) -> bool:
        cards = self.file("policies")
        if field == "replaces":
            value = value[0] if value and len(value) == 1 else value
        put(cards[name], field, value)
        return True

    def _randomevents(self, name: str, field: str, value) -> bool:
        kind, _, severity = name.partition(":")
        kind, _, wonder = kind.partition("@")
        at = int(severity) - 1
        if field.startswith("per_game_"):
            setting = fidelity.RANDOM_EVENT_SETTINGS.index(field.removeprefix("per_game_").upper())
            # The mod deletes the row of an event that no longer happens.
            rate = float(value or 0)
            if kind in fidelity.RANDOM_EVENT_PARAMETERS:
                # One list for every severity: the check fails if they part.
                self.file("parameters")[fidelity.RANDOM_EVENT_PARAMETERS[kind]][setting] = int(rate)
                return True
            event = self.file("disasters")[kind]
            tiers = event["natural_wonders"][wonder] if wonder else event["per_intensity_tiers"]
            tiers[setting][at] = rate
            return True
        if kind in fidelity.RANDOM_EVENTS_BY_RATE:
            return False
        event = self.file("disasters")[kind]
        rows = event["wonder_rows"][wonder] if wonder else event
        if field in fidelity.RANDOM_EVENT_DAMAGES.values() and at < len(rows.get("damage", ())):
            put(rows["damage"][at], field, float(value) if value else None)
            return True
        return False


# Which file holds a table's rows. The fields are the file's own unless
# ``Ours`` has a writer for the table.
FILES = {
    "Units": "units",
    "Technologies": "techs",
    "Civics": "civics",
    "Buildings": "buildings",
    "Districts": "districts",
    "Adjacency": "districts",
    "GreatPeople": "great_people",
    "Terrains": "terrains",
    "Features": "features",
    "Resources": "resources",
    "Improvements": "improvements",
    "Wonders": "wonders",
    "Policies": "policies",
    "Governments": "governments",
    "Projects": "projects",
    "Promotions": "promotions",
}

# What a district can be next to, besides another district or named Natural Wonder
# (``Kinds::of_key``).
ADJACENCY_KINDS = frozenset(
    """self river mountain forest rainforest natural_wonder reef
    great_barrier_reef geothermal_fissure pamukkale district city_center wonder
    coast_resource strategic_resource luxury_resource resource mine quarry
    lumber_mill plantation farm nubian_pyramid oasis""".split()
)

# Tables whose rows are fields of a technology or civic: one that appears or
# goes is a change to a node both rulesets have.
NODE_TABLES = frozenset(("Boosts", "ImprovementUpgrades"))


def overlay_of(shipped, changed):
    """The smallest overlay that turns one file into the other: objects merge,
    null removes, anything else replaces (``crates/civvis-rules/src/mods.rs``)."""
    out = {}
    for key in sorted(set(shipped) | set(changed)):
        if key not in changed:
            out[key] = None
        elif key not in shipped:
            out[key] = changed[key]
        elif isinstance(shipped[key], dict) and isinstance(changed[key], dict):
            if part := overlay_of(shipped[key], changed[key]):
                out[key] = part
        elif shipped[key] != changed[key]:
            out[key] = changed[key]
    return out


def rewrite_notes(ours: Ours, changed: set[str]) -> list[str]:
    """Put ``NOTES`` in, and name the notes that still state a number of the
    game's beside one of the abilities in ``changed``."""
    for path, words in NOTES.items():
        name, *keys = path.split("/")
        entry = ours.file(name)
        for key in keys:
            entry = entry[key]
        if isinstance(words, list):
            swaps, words = words, entry["note"]
            for old, new in swaps:
                if words.count(old) != 1:
                    raise SystemExit(f"{path}: its note does not say {old!r} once")
                words = words.replace(old, new)
        entry["note"] = words
    stale = set()
    for path in changed:
        name, *keys = path.split("/")
        entry, at = ours.file(name), name
        for key in keys[:-1]:
            entry, at = entry.get(key, {}), f"{at}/{key}"
            note = str(entry.get("note", ""))
            if at not in NOTES and (re.search(r"\d", note) or path.endswith("/new")):
                stale.add(at)
    return sorted(stale)


def reason(table: str, entry: str, field: str) -> str | None:
    for key in ((table, entry, field), (table, entry, None), (table, None, None)):
        if key in NOT_CARRIED:
            return NOT_CARRIED[key]
    return None


# --------------------------------------------------------------------- the run


MONKS_CITY = "BBG_PLAYER_ALLOW_MONKS_IN_CITY"


def first_emperor_matches(db: sqlite3.Connection) -> bool:
    """Validate wall adjacency and the leader-specific grants before applying them."""
    trait = "FIRST_EMPEROR_TRAIT"
    wall = "IMPROVEMENT_GREAT_WALL"
    if db.execute("SELECT LeaderType FROM LeaderTraits WHERE TraitType = ?", (trait,)).fetchall() != [
        ("LEADER_QIN",)
    ] or db.execute("SELECT 1 FROM CivilizationTraits WHERE TraitType = ?", (trait,)).fetchone():
        return False
    if set(db.execute("""
        SELECT ID, YieldType, YieldChange, TilesRequired, AdjacentImprovement, PrereqTech, PrereqCivic
        FROM Improvement_Adjacencies JOIN Adjacency_YieldChanges ON YieldChangeId = ID
        WHERE ImprovementType = ?""", (wall,))) != {
        ("GreatWall_Gold", "YIELD_GOLD", 1, 1, wall, "TECH_MASONRY", None),
        ("GreatWall_Culture", "YIELD_CULTURE", 1, 1, wall, "TECH_CASTLES", None),
    }:
        return False
    adjacent = "BBG_PLOT_IS_WALL_NEXT_TO_WALL_REQSET"
    if set(db.execute("""
        SELECT RequirementSetType, RequirementType, Inverse, Name, Value
        FROM RequirementSetRequirements JOIN RequirementSets USING (RequirementSetId)
        JOIN Requirements USING (RequirementId) LEFT JOIN RequirementArguments USING (RequirementId)
        WHERE RequirementSetId = ?""", (adjacent,))) != {
        ("REQUIREMENTSET_TEST_ALL", "REQUIREMENT_PLOT_" + qualifier + "IMPROVEMENT_TYPE_MATCHES",
         0, "ImprovementType", wall) for qualifier in ("", "ADJACENT_")
    }:
        return False
    food = "BBG_TRAIT_WONDER_FOOD"
    grants = {
        "TRAIT_CIVIC_BOOST_WONDER_ERA": (
            "PLAYER_ADJUST_FREE_CIVIC_BOOST_WONDER_ERA", None, {"Amount": "1"}),
        "TRAIT_TECHNOLOGY_BOOST_WONDER_ERA": (
            "PLAYER_ADJUST_FREE_TECH_BOOST_WONDER_ERA", None, {"Amount": "1"}),
        "BBG_TRAIT_ATTACH_WONDER_FOOD": (
            "PLAYER_CITIES_ATTACH_MODIFIER", None, {"ModifierId": food}),
        food: ("SINGLE_CITY_ADJUST_WONDER_YIELD_CHANGE", None, {"Amount": "1", "YieldType": "YIELD_FOOD"}),
        **{"BBG_QINSHI_WALL_" + kind + "_ADJACENT": (
            "PLAYER_ADJUST_PLOT_YIELD", adjacent, {"Amount": "1", "YieldType": "YIELD_" + kind})
           for kind in ("GOLD", "FAITH")},
    }
    for name, (kind, subject, arguments) in grants.items():
        owners = list(db.execute("SELECT TraitType FROM TraitModifiers WHERE ModifierId = ?", (name,)))
        if owners != ([] if name == food else [(trait,)]):
            return False
        modifier = db.execute("""
            SELECT ModifierType, OwnerRequirementSetId, SubjectRequirementSetId, RunOnce, Permanent
            FROM Modifiers WHERE ModifierId = ?""", (name,)).fetchone()
        if modifier != ("MODIFIER_" + kind, None, subject, 0, 0):
            return False
        if dict(db.execute(
            "SELECT Name, CAST(Value AS TEXT) FROM ModifierArguments WHERE ModifierId = ?", (name,)
        )) != arguments:
            return False
    # Unconditional wall modifiers exist in the database but are unattached.
    return not db.execute("""
        SELECT 1 FROM TraitModifiers WHERE TraitType = ?
        AND ModifierId IN ('BBG_QINSHI_WALL_GOLD', 'BBG_QINSHI_WALL_FAITH')""", (trait,)).fetchone()


def recon_promotions_match(tables: dict) -> bool:
    """BBG moves the sight modifier down one tier and adds movement at the old tier."""
    owners = ability_values.attachments(tables)
    for promotion, modifier, kind, amount in (
        ("PROMOTION_SENTRY", "SPYGLASS_BONUS_SIGHT", "SIGHT", "1"),
        ("PROMOTION_SPYGLASS", "BBG_PROMOTION_ENDURANCE", "MOVEMENT", "2"),
    ):
        if tables["UnitPromotions"].get((promotion,), {}).get("PromotionClass") != "PROMOTION_CLASS_RECON":
            return False
        if owners.get(modifier) != {("UnitPromotionModifiers", promotion)}:
            return False
        if ability_values.circumstances(tables, modifier, set()) != {
            "type": f"MODIFIER_PLAYER_UNIT_ADJUST_{kind}", "once": ("0", "0"),
            "for whom": None, "to what": None, "arguments": [("Amount", amount)],
        }:
            return False
    woods = "SENTRY_SEE_THROUGH_FEATURES"
    if owners.get(woods) != {("UnitPromotionModifiers", "PROMOTION_SENTRY")}:
        return False
    effect = ability_values.circumstances(tables, woods, set())
    return effect.pop("arguments") in ([("CanSee", "true")], [("CanSee", "1")]) and effect == {
        "type": "MODIFIER_PLAYER_UNIT_ADJUST_SEE_THROUGH_FEATURES", "once": ("0", "0"),
        "for whom": None, "to what": None,
    }


def monks_purchase_matches(tables: dict) -> bool:
    """BBG delegates the stock grant to cities following the religion."""
    grant = ability_values.circumstances(tables, "ALLOW_WARRIOR_MONKS", set())
    city = ability_values.circumstances(tables, MONKS_CITY, set())
    always = {"once": ("0", "0"), "for whom": None}
    return grant == {
        **always, "type": "MODIFIER_ALL_CITIES_ATTACH_MODIFIER",
        "to what": (None, (("REQUIREMENT_CITY_FOLLOWS_RELIGION", "0", (), None),)),
        "arguments": [("ModifierId", MONKS_CITY)],
    } and city == {
        **always, "type": "MODIFIER_CITY_ENABLE_UNIT_FAITH_PURCHASE", "to what": None,
        "arguments": [("Tag", "CLASS_WARRIOR_MONK")],
    }


def district_economy_matches(tables: dict, catalogue: dict) -> bool:
    """Compare the discounts on the actual district types, including their exceptions."""
    rows = tables["Districts"]
    expanded = {"DISTRICT_SUK_DZONG": "dzong", "DISTRICT_LIME_TEO_TOLLAN": "pochteca_enclave",
                "DISTRICT_CVS_TAINO_UI": "taino_batey"}
    discounts = {
        expanded.get(name, fidelity.slug(name, "DISTRICT_")): fidelity.number(row["CostProgressionParam1"])
        for (name,), row in rows.items()
        if row["CostProgressionModel"] == "COST_PROGRESSION_NUM_UNDER_AVG_PLUS_TECH"
    }
    expected = {name: 35 for name, spec in catalogue.items() if spec.get("specialty", True)}
    expected.update(government_plaza=20, diplomatic_quarter=20, thanh=35)
    if "pochteca_enclave" in catalogue:
        expected["pochteca_enclave"] = 25
    checks = (
        ("PRESERVE", "CityStrengthModifier", "2"),
        ("OBSERVATORY", "Housing", "1"),
        ("BATH", "Entertainment", "0"),
        ("ENTERTAINMENT_COMPLEX", "Entertainment", "2"),
        ("CANAL", "PrereqTech", "TECH_BUTTRESS"),
    )
    return discounts == expected and all(
        rows.get(("DISTRICT_" + kind,), {}).get(field) == value for kind, field, value in checks
    )


def mana_matches(tables: dict) -> bool:
    """The league land opening, plus the plot rules shared by both BBG profiles."""
    attached = tables["TraitModifiers"]
    voyage = {m for t, m in attached if t == "TRAIT_LEADER_KUPES_VOYAGE"}
    if voyage != {"CAPITAL_HOUSING"}:
        return False
    mana = {m for t, m in attached if t == "TRAIT_CIVILIZATION_MAORI_MANA"}
    if mana != {
        "BBG_MAORI_EARLY_SETTLER_NAVIGATION", "TRAIT_MAORI_EMBARKED_ABILITY",
        "TRAIT_MAORI_FISHING_BOAT_FOOD", "TRAIT_MAORI_PREVENT_HARVEST",
        *("TRAIT_MAORI_PRODUCTION_" + kind + civic
          for kind in ("RAINFOREST", "WOODS") for civic in ("", "_MERCANTILISM", "_CONSERVATION")),
    }:
        return False
    if {m for ability, m in tables["UnitAbilityModifiers"] if ability == "ABILITY_MANA"} != {
        "MANA_EMBARKED_EXTRA_MOVEMENT"
    }:
        return False

    def tech(name):
        return "REQUIREMENT_PLAYER_HAS_TECHNOLOGY", "0", (("TechnologyType", "TECH_" + name),), None

    def grants(name, effect, args, owner=None, subjects=(), permanent="0"):
        return ability_values.circumstances(tables, name, set()) == {
            "type": "MODIFIER_" + effect, "once": ("0", permanent), "arguments": args,
            "for whom": (None, (owner,)) if owner else None,
            "to what": ("REQUIREMENTSET_TEST_ALL", subjects) if subjects else None,
        }

    for source, feature in (("WOODS", "FOREST"), ("RAINFOREST", "JUNGLE")):
        if not grants("TRAIT_MAORI_PRODUCTION_" + source, "PLAYER_ADJUST_PLOT_YIELD",
                      [("Amount", "1"), ("YieldType", "YIELD_PRODUCTION")], subjects=(
                          ("REQUIREMENT_PLAYER_HAS_CIVIC", "0", (("CivicType", "CIVIC_EARLY_EMPIRE"),), None),
                          ("REQUIREMENT_PLOT_FEATURE_TYPE_MATCHES", "0", (("FeatureType", "FEATURE_" + feature),), None),
                          ("REQUIREMENT_PLOT_HAS_ANY_IMPROVEMENT", "1", (), None))):
            return False
    return all((
        grants("CAPITAL_HOUSING", "PLAYER_CAPITAL_CITY_ADJUST_BUILDING_HOUSING", [("Amount", "3")]),
        grants("BBG_MAORI_EARLY_SETTLER_NAVIGATION", "PLAYER_ADJUST_EMBARK_UNIT_PASS",
               [("UnitType", "UNIT_SETTLER")], owner=tech("SAILING")),
        grants("TRAIT_MAORI_EMBARKED_ABILITY", "PLAYER_UNITS_GRANT_ABILITY",
               [("AbilityType", "ABILITY_MANA")], owner=tech("SHIPBUILDING"), permanent="1"),
        grants("MANA_EMBARKED_EXTRA_MOVEMENT", "PLAYER_UNIT_ADJUST_MOVEMENT",
               [("Amount", "2")], owner=("REQUIREMENT_UNIT_EMBARKED", "0", (), None)),
        grants("TRAIT_MAORI_FISHING_BOAT_FOOD", "PLAYER_ADJUST_PLOT_YIELD",
               [("Amount", "1"), ("YieldType", "YIELD_FOOD")], subjects=(
                   tech("CELESTIAL_NAVIGATION"), ("REQUIREMENT_PLOT_IMPROVEMENT_TYPE_MATCHES", "0",
                   (("ImprovementType", "IMPROVEMENT_FISHING_BOATS"),), None))),
    ))


def coastal_economies_match(tables: dict) -> bool:
    """Check Gitarja's coastal districts and Australia's city and Pasture income."""
    traits = tables["TraitModifiers"]

    def pays(trait, name, effect, args, owner=None, subjects=(), mode="REQUIREMENTSET_TEST_ALL"):
        if trait and (trait, name) not in traits:
            return False
        return ability_values.circumstances(tables, name, set()) == {
            "type": "MODIFIER_" + effect, "once": ("0", "0"), "arguments": args,
            "for whom": (None, (owner,)) if owner else None,
            "to what": (mode, subjects) if subjects else None,
        }

    def require(kind, key, value, inverse="0"):
        return "REQUIREMENT_" + kind, inverse, ((key, value),), None

    center = require("DISTRICT_TYPE_MATCHES", "DistrictType", "DISTRICT_CITY_CENTER")
    shore = "REQUIREMENT_PLOT_ADJACENT_TO_COAST", "0", (), None
    sailing = require("PLAYER_HAS_TECHNOLOGY", "TechnologyType", "TECH_SAILING")
    shipbuilding = require("PLAYER_HAS_TECHNOLOGY", "TechnologyType", "TECH_SHIPBUILDING")
    districts = (shore, *(require("PLOT_DISTRICT_TYPE_MATCHES", "DistrictType", "DISTRICT_" + kind, "1")
                          for kind in ("AQUEDUCT", "CANAL", "CITY_CENTER", "DAM", "NEIGHBORHOOD", "SPACEPORT", "WONDER")))
    for name, amount, targets in (
        ("TRAIT_FAITH_CITY_CENTER", "2", (center, shore)),
        ("BBG_FAITH_DISTRICT_INDO_BASE", "1", districts),
        ("BBG_FAITH_DISTRICT_INDO_SHIPBUILDING", "1", (shipbuilding, *districts)),
    ):
        if not pays("TRAIT_LEADER_EXALTED_GODDESS", name, "PLAYER_DISTRICTS_ADJUST_YIELD_CHANGE",
                    [("Amount", amount), ("YieldType", "YIELD_FAITH")], sailing, targets):
            return False

    if not pays("TRAIT_LEADER_EXALTED_GODDESS", "BBG_INDONESIA_FAITH_HARBOR_BUILDING",
                "PLAYER_CITIES_ENABLE_BUILDING_FAITH_PURCHASE", [("DistrictType", "DISTRICT_HARBOR")]):
        return False

    land = "TRAIT_CIVILIZATION_LAND_DOWN_UNDER"
    early = require("PLAYER_HAS_CIVIC", "CivicType", "CIVIC_EARLY_EMPIRE")
    for grade, minimum in (("CHARMING", "2"), ("BREATHTAKING", "4")):
        appeal = require("PLOT_IS_APPEAL_BETWEEN", "MinimumAppeal", minimum)
        if not pays(land, f"BBG_AUSTRALIA_AMENITY_{grade}_EARLY_EMPIRE",
                    "PLAYER_DISTRICTS_ADJUST_EXTRA_ENTERTAINMENT", [("Amount", "1")],
                    subjects=(center, early, appeal)):
            return False
    pasture = "BBG_AUSTRALIA_PASTURE_PRODUCTION"
    political = require("PLAYER_HAS_CIVIC", "CivicType", "CIVIC_POLITICAL_PHILOSOPHY")
    plots = require("PLOT_IMPROVEMENT_TYPE_MATCHES", "ImprovementType", "IMPROVEMENT_PASTURE")
    return pays(land, pasture, "PLAYER_CITIES_ATTACH_MODIFIER",
                [("ModifierId", pasture + "_MODIFIER")], political) and pays(
                    None, pasture + "_MODIFIER", "CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD",
                    [("Amount", "1"), ("YieldType", "YIELD_PRODUCTION")], subjects=(plots,), mode=None)


def envoy_faith_matches(tables: dict) -> bool:
    """Tamar receives the same per-Envoy grant as Merchant Confederation in Faith."""
    grant = "BBG_GEORGIA_FAITH_PER_ENVOY"
    return (("TRAIT_LEADER_RELIGION_CITY_STATES", grant) in tables["TraitModifiers"]
            and ability_values.circumstances(tables, grant, set()) == {
                "type": "MODIFIER_PLAYER_ADJUST_YIELD_CHANGE_PER_USED_INFLUENCE_TOKEN",
                "once": ("0", "0"), "for whom": None, "to what": None,
                "arguments": [("Amount", "1"), ("YieldType", "YIELD_FAITH")],
            })


def improvement_grants_match(tables: dict, path: Path) -> bool:
    """Check the active Golf Course and Geothermal Plant grants outside the yield tables."""
    golf, plant = "IMPROVEMENT_GOLF_COURSE", "IMPROVEMENT_GEOTHERMAL_PLANT"
    city_gold = "BBG_GOLFCOURSE_CITYCENTERADJACENCY_GOLD"
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        attached = set(connection.execute(
            "SELECT ImprovementType, ModifierId FROM ImprovementModifiers "
            "WHERE ImprovementType IN (?, ?)", (golf, plant),
        ))
        adjacent = set(connection.execute(
            "SELECT YieldChangeId FROM Improvement_Adjacencies WHERE ImprovementType=?", (golf,),
        ))
    finally:
        connection.close()
    if adjacent != {
        (city_gold,), ("GolfCourse_CityCenterAdjacency",), ("GolfCourse_EntertainmentComplexAdjacency",),
    }:
        return False
    row = tables["Adjacency_YieldChanges"].get((city_gold,), {})
    if (row.get("YieldType"), row.get("YieldChange"), row.get("TilesRequired"),
            row.get("AdjacentDistrict")) != ("YIELD_GOLD", "1", "1", "DISTRICT_CITY_CENTER"):
        return False
    rows = {
        (golf, "GOLFCOURSE_AMENITIES"): ("IMPROVEMENT_AMENITY", None),
        (golf, "GOLF_COURSE_AMENTITY_AT_GUILDS"): (
            "IMPROVEMENT_AMENITY", ("PLAYER_HAS_CIVIC", "CivicType", "CIVIC_GUILDS"),
        ),
        (golf, "BBG_GOLF_COURSE_AMENITIES_ENTERTAINMENT_COMPLEX_MODIFIER"): (
            "IMPROVEMENT_AMENITY",
            ("PLOT_ADJACENT_DISTRICT_TYPE_MATCHES", "DistrictType", "DISTRICT_ENTERTAINMENT_COMPLEX"),
        ),
        (golf, "GOLFCOURSE_HOUSING_WITHGLOBLIZATION"): (
            "IMPROVEMENT_HOUSING", ("PLAYER_HAS_CIVIC", "CivicType", "CIVIC_URBANIZATION"),
        ),
        (plant, "GEOTHERMAL_GENERATE_POWER"): ("FREE_POWER", None),
        (plant, "BBG_GEOTHERMAL_GENERATE_POWER_SYNTHETIC"): (
            "FREE_POWER", ("PLAYER_HAS_TECHNOLOGY", "TechnologyType", "TECH_SYNTHETIC_MATERIALS"),
        ),
    }
    if attached != rows.keys() | {(plant, "MERCHANT_RENEWABLE_ENERGY_GEOTHERMAL_GENERATE_POWER")}:
        return False
    for (source, name), (effect, condition) in rows.items():
        requirement = None
        if condition:
            kind, field, key = condition
            requirement = (None, (("REQUIREMENT_" + kind, "0", ((field, key),), None),))
        args = [("Amount", "1")]
        if source == plant:
            args = [("Amount", "3"), ("SourceType", "FREE_POWER_SOURCE_GEOTHERMAL")]
        if ability_values.circumstances(tables, name, set()) != {
            "type": "MODIFIER_SINGLE_CITY_ADJUST_" + effect, "once": ("0", "0"),
            "for whom": None, "to what": requirement, "arguments": args,
        }:
            return False
    return True


def write_improvement_grants(ours: Ours) -> int:
    """Write the checked grants, retiring the stock timing on the player-facing cards."""
    changes = {
        "golf_course": {
            "amenity": 1, "amenity_after_guilds": 1, "adjacent_entertainment_complex_amenity": 1,
            "adjacent_city_center_gold": 1, "housing_after_urbanization": 1,
            "housing_after_globalization": None,
        },
        "geothermal_plant": {"power": 3, "power_after_synthetic_materials": 3},
        # The league's Improvement_BonusYieldChanges now pays these via tree_effects.
        "mission": {"science_after_cultural_heritage": None},
        "stepwell": {"food_after_professional_sports": None},
    }
    for name, effects in changes.items():
        for field, value in effects.items():
            put(ours.file("improvements")[name]["effects"], field, value)
    return sum(map(len, changes.values()))


def treasure_fleet_matches(tables: dict) -> bool:
    """Check both naval civics, all nine route bonuses and the removed domestic bonuses."""
    trait = "TRAIT_CIVILIZATION_TREASURE_FLEET"

    def active(name):
        return (trait, name) in tables["TraitModifiers"] and (name,) in tables["Modifiers"]

    def pays(name, effect, **args):
        if not active(name):
            return False
        row = ability_values.circumstances(tables, name, set())
        # The gameplay cache encodes SQLite booleans as 1 or 0.
        row["arguments"] = [
            (key, {"1": "true", "0": "false"}.get(value, value)
             if key in ("Corps", "Intercontinental") else value)
            for key, value in row["arguments"]
        ]
        return row == {
            "type": "MODIFIER_PLAYER_" + effect, "once": ("0", "0"),
            "for whom": None, "to what": None, "arguments": sorted(args.items()),
        }

    for kind, civic, corps in (("CORPS", "MERCENARIES", "true"), ("ARMIES", "NATIONALISM", "false")):
        if not pays(f"TRAIT_NAVAL_{kind}_EARLY", "CORPS_ARMY_PREREQ",
                    CivicType="CIVIC_" + civic, Domain="DOMAIN_SEA", Corps=corps):
            return False
    for kind, amount in (("GOLD", "3"), ("FAITH", "2"), ("PRODUCTION", "1")):
        if active("TRAIT_INTERCONTINENTAL_DOMESTIC_" + kind):
            return False
        for route in ("DOMESTIC", "INTERNATIONAL", "INTERCONTINENTAL_INTERNATIONAL"):
            gate = {"Intercontinental": "true"} if route.startswith("INTERCONTINENTAL") else {}
            effect = "ADJUST_TRADE_ROUTE_YIELD_FOR_" + route.removeprefix("INTERCONTINENTAL_")
            if not pays(f"TRAIT_{route}_{kind}", effect, Amount=amount, YieldType="YIELD_" + kind, **gate):
                return False
    return True


def district_routes_match(db) -> bool:
    """League Preserve and Aerodrome income belongs to the sending city."""
    rows = db.execute("""
        SELECT DistrictType, YieldType, YieldChangeAsOrigin,
               YieldChangeAsDomesticDestination, YieldChangeAsInternationalDestination
        FROM District_TradeRouteYields
        WHERE DistrictType IN ('DISTRICT_AERODROME', 'DISTRICT_PRESERVE')
    """)
    return set(map(tuple, rows)) == {
        ("DISTRICT_AERODROME", "YIELD_PRODUCTION", 0, 1, 1),
        ("DISTRICT_PRESERVE", "YIELD_FAITH", 0, 0, 1),
        ("DISTRICT_PRESERVE", "YIELD_FOOD", 0, 1, 0),
    }


def tokugawa_routes_match(tables: dict) -> bool:
    """Only Education and Humanism are attached. Chemistry and Radio are unused."""
    active = {
        name for trait, name in tables["TraitModifiers"]
        if trait == "TRAIT_LEADER_TOKUGAWA" and "DOMESTIC" in name
    }
    for resource, unlock, kind, argument, prefix in (
        ("SCIENCE", "EDUCATION", "TECHNOLOGY", "TechnologyType", "TECH"),
        ("CULTURE", "HUMANISM", "CIVIC", "CivicType", "CIVIC"),
    ):
        base = f"TOKUGAWA_POSITIVE_DOMESTIC_{resource}_DISTRICTS"
        bonus = f"BBG_{base}_{unlock}"
        requirement = (f"REQUIREMENT_PLAYER_HAS_{kind}", "0", ((argument, f"{prefix}_{unlock}"),), None)
        for name, when in ((base, None), (bonus, (None, (requirement,)))):
            if name not in active or ability_values.circumstances(tables, name, set()) != {
                "type": "MODIFIER_PLAYER_ADJUST_TRADE_ROUTE_YIELD_PER_SPECIALTY_DISTRICT_FOR_DOMESTIC",
                "once": ("0", "0"), "for whom": when, "to what": None,
                "arguments": [("Amount", "0.5"), ("YieldType", "YIELD_" + resource)],
            }:
                return False
            active.remove(name)
    return not active


def japanese_gold_matches(tables: dict, path: Path) -> bool:
    """Check the individual exceptions before the audit selects the common adjacency."""
    japan, hojo = "TRAIT_CIVILIZATION_ADJACENT_DISTRICTS", "TRAIT_LEADER_DIVINE_WIND"
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        exclusions = set(connection.execute(
            "SELECT TraitType, YieldChangeId FROM ExcludedAdjacencies "
            "WHERE YieldChangeId IN ('River_Gold', 'District_Gold') AND TraitType IN (?, ?, ?)",
            (japan, hojo, "TRAIT_LEADER_TOKUGAWA"),
        ))
    finally:
        connection.close()
    if exclusions != {(japan, "River_Gold"), (hojo, "District_Gold")}:
        return False
    for district in ("COMMERCIAL_HUB", "HARBOR"):
        name = "TRAIT_ADJACENT_DISTRICTS_" + district.replace("_", "") + "_ADJACENCYGOLD"
        owners = {trait for trait, grant in tables["TraitModifiers"] if grant == name}
        row = ability_values.circumstances(tables, name, set())
        if owners != {hojo} or row != {
            "type": "MODIFIER_PLAYER_CITIES_DISTRICT_ADJACENCY", "once": ("0", "0"),
            "for whom": None, "to what": None,
            "arguments": [("Amount", "1"), ("Description", "LOC_DISTRICT_DISTRICT_1_GOLD"),
                          ("DistrictType", "DISTRICT_" + district), ("YieldType", "YIELD_GOLD")],
        }:
            return False
    return True


def mother_russia_matches(tables: dict) -> bool:
    """Check both Tundra terrains and the league city-center exception."""
    plot = "MODIFIER_PLAYER_ADJUST_PLOT_YIELD"
    expected = {}
    for hills in ("", "_HILLS"):
        terrain = ("REQUIREMENT_PLOT_TERRAIN_TYPE_MATCHES", "0", (("TerrainType", "TERRAIN_TUNDRA" + hills),), None)
        center = (("DistrictType", "DISTRICT_CITY_CENTER"),)
        expected["TRAIT_INCREASED_TUNDRA" + hills + "_PRODUCTION"] = ("PRODUCTION", (
            ("REQUIREMENT_PLOT_DISTRICT_TYPE_MATCHES", "1", center, None),
            terrain,
        ))
        expected["BBG_TOUNDRA" + hills + "_CITY_LAVRA_FOOD"] = ("FOOD", (
            ("REQUIREMENT_CITY_HAS_BUILDING", "0", (("BuildingType", "BUILDING_TEMPLE"),), None),
            ("REQUIREMENT_CITY_HAS_DISTRICT", "0", (("DistrictType", "DISTRICT_LAVRA"),), None),
            ("REQUIREMENT_PLOT_DISTRICT_TYPE_MATCHES", "0", center, None),
            terrain,
        ))
    attached = {
        key for trait, key in tables["TraitModifiers"] if trait == "TRAIT_CIVILIZATION_MOTHER_RUSSIA"
        and tables["Modifiers"].get((key,), {}).get("ModifierType") == plot
    }
    return attached == expected.keys() and all(
        ability_values.circumstances(tables, key, set()) == {
            "type": plot, "once": ("0", "0"), "for whom": None,
            "to what": ("REQUIREMENTSET_TEST_ALL", tests),
            "arguments": [("Amount", "1"), ("YieldType", "YIELD_" + kind)],
        } for key, (kind, tests) in expected.items()
    )


def cossack_matches(db, tables: dict) -> bool:
    """Russia.sql moves the border test from the target to the unit's owner."""
    modifier = "COSSACK_LOCAL_COMBAT"
    if not db.execute("""
            SELECT 1 FROM UnitAbilityModifiers JOIN UnitAbilities USING(UnitAbilityType)
            JOIN TypeTags a ON a.Type=UnitAbilityType JOIN TypeTags u ON u.Tag=a.Tag
            WHERE UnitAbilityType='ABILITY_COSSACK' AND Inactive=0
              AND ModifierId=? AND u.Type='UNIT_RUSSIAN_COSSACK'
            """, (modifier,)).fetchone():
        return False
    territory = ("REQUIREMENTSET_TEST_ANY", (
        ("REQUIREMENT_UNIT_ADJACENT_TO_OWNER_TERRITORY", "0", (), None),
        ("REQUIREMENT_UNIT_IN_OWNER_TERRITORY", "0", (), None),
    ))
    return (modifier,) in tables["Modifiers"] and ability_values.circumstances(tables, modifier, set()) == {
        "type": "MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH", "once": ("0", "0"),
        "for whom": territory, "to what": None, "arguments": [("Amount", "5")],
    }


def lautaro_matches(tables: dict) -> bool:
    """Swift Hawk takes less Loyalty in the league and adds citywide Appeal."""
    trait = "TRAIT_LEADER_LAUTARO_ABILITY"
    kill = "TRAIT_DIMINISH_LOYALTY_IN_ENEMY_CITY"
    giver = "BBG_LAUTARO_ENCAMPMENT_APPEAL_GIVER"
    appeal = "BBG_LAUTARO_ENCAMPMENT_APPEAL_MODIFIER"
    if {name for owner, name in tables["TraitModifiers"] if owner == trait} != {kill, giver}:
        return False
    always = {"once": ("0", "0"), "for whom": None, "to what": None}
    # The compiled DB uses 0 for the boolean that the source XML calls false.
    local = tables["ModifierArguments"].get((kill, "AffectLocal"), {}).get("Value")
    requirement = ("REQUIREMENT_CITY_HAS_DISTRICT", "0", (("DistrictType", "DISTRICT_ENCAMPMENT"),), None)
    return local in {"0", "false"} and ability_values.circumstances(tables, kill, set()) == {
        **always, "type": "MODIFIER_PLAYER_ADJUST_POST_COMBAT_LOYALTY",
        "arguments": [("AdditionalGoldenAge", "-15"), ("AffectLocal", local), ("Amount", "-15")],
    } and ability_values.circumstances(tables, giver, set()) == {
        **always, "type": "MODIFIER_PLAYER_CITIES_ATTACH_MODIFIER",
        "arguments": [("ModifierId", appeal)],
    } and ability_values.circumstances(tables, appeal, set()) == {
        **always, "type": "MODIFIER_SINGLE_CITY_ADJUST_CITY_APPEAL",
        "to what": (None, (requirement,)), "arguments": [("Amount", "1")],
    }


def leader_beliefs_match(tables: dict) -> bool:
    """Check the two leader bonuses which cannot be given to every buyer or convert."""
    traits = tables["TraitModifiers"]
    price = "HOLY_ORDER_MISSIONARY_DISCOUNT_MODIFIER"
    if (("TRAIT_LEADER_EL_ESCORIAL", price) not in traits
            or ("TRAIT_LEADER_EL_ESCORIAL", "HOLY_ORDER_APOSTLE_DISCOUNT_MODIFIER") in traits
            or ("TRAIT_LEADER_RELIGIOUS_CONVERT", "TRAIT_GAINS_FOUNDER_BELIEF_MAJORITY_RELIGION") in traits):
        return False
    always = {"once": ("0", "0"), "for whom": None}
    if ability_values.circumstances(tables, price, set()) != {
        **always, "type": "MODIFIER_PLAYER_CITIES_ADJUST_UNIT_PURCHASE_COST", "to what": None,
        "arguments": [("Amount", "25"), ("UnitType", "UNIT_MISSIONARY")],
    } or tables["Modifiers"][price,].get("SubjectStackLimit"):
        return False

    followers = {
        row["BeliefType"] for row in tables["Beliefs"].values()
        if row["BeliefClassType"] == "BELIEF_CLASS_FOLLOWER"
    }
    grants = set()
    for resource, amount in (("GOLD", "1"), ("CULTURE", "0.2")):
        grant = f"BBG_KONGO_{resource}_PER_POPULATION_CONVERTED"
        grants.update((belief, grant) for belief in followers)
        child = grant + "_MODIFIER"
        if ability_values.circumstances(tables, grant, set()) != {
            **always, "type": "MODIFIER_ALL_CITIES_ATTACH_MODIFIER",
            "to what": (None, (("REQUIREMENT_CITY_FOLLOWS_RELIGION", "0", (), None),)),
            "arguments": [("ModifierId", child)],
        } or ability_values.circumstances(tables, child, set()) != {
            **always, "type": "MODIFIER_SINGLE_CITY_ADJUST_CITY_YIELD_PER_POPULATION",
            "to what": (None, (("REQUIREMENT_PLAYER_LEADER_TYPE_MATCHES", "0",
                                (("LeaderType", "LEADER_MVEMBA"),), None),)),
            "arguments": [("Amount", amount), ("YieldType", f"YIELD_{resource}")],
        }:
            return False
    return bool(grants) and grants == {
        (belief, modifier) for belief, modifier in tables["BeliefModifiers"]
        if modifier.startswith(ability_values.FOR_KONGO)
    }


def hetairoi_match(tables: dict, path: Path) -> bool:
    """The General grants an ability to nearby Hetairoi. Horsemen remain available."""
    unit = "UNIT_MACEDONIAN_HETAIROI"
    grant = "GREAT_GENERAL_HETAIROI_COMBAT_STRENGTH_BBG"
    ability = "ABILITY_HETAIROI_COMBAT_STRENGTH_BBG"
    bonus = "HETAIROI_GREAT_GENERAL_COMBAT_BONUS"
    generals = {name for (name,), row in tables["GreatPersonIndividuals"].items()
                if row.get("GreatPersonClassType") == "GREAT_PERSON_CLASS_GENERAL"}
    if not generals or generals != {name for name, modifier in tables["GreatPersonIndividualBirthModifiers"]
                                    if modifier == grant}:
        return False
    if {name for name, modifier in tables["UnitAbilityModifiers"] if modifier == bonus} != {ability}:
        return False
    if (ability, "CLASS_HETAIROI") not in tables["TypeTags"] or (unit, "CLASS_HETAIROI") not in tables["TypeTags"]:
        return False
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        if db.execute("SELECT 1 FROM UnitReplaces WHERE CivUniqueUnitType=?", (unit,)).fetchone():
            return False
        if db.execute("SELECT Inactive FROM UnitAbilities WHERE UnitAbilityType=?", (ability,)).fetchone() != (1,):
            return False
    return (ability_values.circumstances(tables, grant, set()) == {
        "type": "MODIFIER_PLAYER_UNITS_GRANT_ABILITY",
        "once": ("0", "0"), "for whom": None,
        "to what": ("REQUIREMENTSET_TEST_ALL", (
            ("REQUIREMENT_PLOT_ADJACENT_TO_OWNER", "0", (("MaxDistance", "1"), ("MinDistance", "0")), None),
            ("REQUIREMENT_UNIT_TAG_MATCHES", "0", (("Tag", "CLASS_HETAIROI"),), None),
        )),
        "arguments": [("AbilityType", ability)],
    } and ability_values.circumstances(tables, bonus, set()) == {
        "type": "MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH",
        "once": ("0", "0"), "to what": None, "for whom": None,
        "arguments": [("Amount", "5")],
    })


def throne_matches(tables: dict) -> bool:
    """Warlord's Throne trades a capture bonus for three ongoing empire effects."""
    building = "BUILDING_GOV_CONQUEST"
    attached = tables["BuildingModifiers"]
    grants = {
        "BUILDING_GOV_CONQUEST_RESOURCE_STOCKPILE": (
            "ADJUST_RESOURCE_STOCKPILE_CAP", [("Amount", "30")]),
        "GOV_CONQUEST_PRODUCTION_BONUS": (
            "CITIES_ADJUST_MILITARY_UNITS_PRODUCTION",
            [("Amount", "25"), ("EndEra", "ERA_INFORMATION"), ("StartEra", "ERA_ANCIENT")]),
        "GOV_CONQUEST_REDUCED_MAINTENANCE": (
            "ADJUST_UNIT_MAINTENANCE_DISCOUNT", [("Amount", "1")]),
    }
    return (building, "GOV_PRODUCTION_BOOST_FROM_CAPTURE") not in attached and all(
        (building, name) in attached and ability_values.circumstances(tables, name, set()) == {
            "type": "MODIFIER_PLAYER_" + kind, "once": ("0", "0"),
            "for whom": None, "to what": None, "arguments": arguments,
        }
        for name, (kind, arguments) in grants.items()
    )


def macedon_matches(tables: dict, path: Path) -> bool:
    """BBG uses a hidden token for a timed, empire-wide production modifier."""
    trait = "TRAIT_CIVILIZATION_HELLENISTIC_FUSION"
    modifier = trait + "_PRODUCTION_MODIFIER"
    token = "BBG_DUMMY_RESOURCE_MACEDON"
    owners = {owner for owner, key in tables["TraitModifiers"] if key == modifier}
    if owners != {trait}:
        return False
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        civs = list(db.execute("SELECT CivilizationType FROM CivilizationTraits WHERE TraitType=?", (trait,)))
        if civs != [("CIVILIZATION_MACEDON",)]:
            return False
        if db.execute("SELECT Frequency FROM Resources WHERE ResourceType=?", (token,)).fetchone() != (0,):
            return False
    return ability_values.circumstances(tables, modifier, set()) == {
        "type": "MODIFIER_PLAYER_CITIES_ADJUST_CITY_YIELD_MODIFIER",
        "once": ("0", "0"), "to what": None,
        "for whom": (None, (("REQUIREMENT_PLAYER_HAS_RESOURCE_OWNED", "0",
                             (("ResourceType", token),), None),)),
        "arguments": [("Amount", "20"), ("YieldType", "YIELD_PRODUCTION")],
    }


def political_philosophy_matches(tables: dict, path: Path) -> bool:
    """BBG already raised the printed strengths. Check the temporary combat adjustment."""
    modifier = "BBG_OLIGARCHY_UNIT_BASE_STRENGTH_REDUCER"
    ability = modifier + "_ABILITY"
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        active = connection.execute(
            "SELECT Inactive FROM UnitAbilities WHERE UnitAbilityType=?", (ability,)
        ).fetchone()
    finally:
        connection.close()
    if active != (0,) or (ability, modifier) not in tables["UnitAbilityModifiers"]:
        return False
    if {tag for unit, tag in tables["TypeTags"] if unit == ability} != {
        "CLASS_MELEE", "CLASS_ANTI_CAVALRY", "CLASS_NAVAL_MELEE", "CLASS_WARRIOR_MONK",
    }:
        return False
    check = ("REQUIREMENT_PLAYER_HAS_CIVIC", "1", (("CivicType", "CIVIC_POLITICAL_PHILOSOPHY"),), None)
    return (modifier,) in tables["Modifiers"] and ability_values.circumstances(tables, modifier, set()) == {
        "type": "MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH", "once": ("0", "0"),
        "for whom": (None, (check,)), "to what": None, "arguments": [("Amount", "-4")],
    }


def hwarang_matches(tables: dict) -> bool:
    """Assignment suffices for the Amenity. The Science grants require establishment."""
    civic = (None, (("REQUIREMENT_PLAYER_HAS_CIVIC", "0", (("CivicType", "CIVIC_FEUDALISM"),), None),))
    governed = "REQUIREMENT_CITY_HAS_GOVERNOR"
    rows = {
        "AMENITY_WITH_GOV": (
            "PLAYER_CITIES_ADJUST_AMENITIES_FROM_GOVERNORS", None,
            (None, ((governed, "0", (), None),)), [("Amount", "1")]),
        "GOV_TITLE_FEUDALISM": ("PLAYER_ADJUST_GOVERNOR_POINTS", None, civic, [("Delta", "1")]),
        "MINUS_AFTER_FEUDALISM_SEOWON_NO_GOV": (
            "PLAYER_CITIES_ADJUST_CITY_YIELD_MODIFIER_GRANCOLOMBIA_MAYA", civic,
            ("REQUIREMENTSET_TEST_ALL", ((governed, "1", (), None),
                                         ("REQUIREMENT_CITY_IS_ORIGINAL_OWNER", "0", (), None))),
            [("Amount", "-10, -10, -10, -10, -10, -10"),
             ("YieldType", "YIELD_PRODUCTION, YIELD_FOOD, YIELD_SCIENCE, YIELD_CULTURE, YIELD_GOLD, YIELD_FAITH")]),
    }
    for count in range(1, 7):
        title = (governed + "_WITH_X_TITLES", "0", (("Amount", str(count)), ("Established", "1")), None)
        rows[f"YIELD_SEOWON_BUILDING_FOR_{count}_GOV_TITLE"] = (
            "PLAYER_CITIES_ADJUST_BUILDING_YIELD_MODIFIERS_FOR_DISTRICT", None, (None, (title,)),
            [("Amount", "30"), ("DistrictType", "DISTRICT_CAMPUS"), ("YieldType", "YIELD_SCIENCE")])
    attached = {name for trait, name in tables["TraitModifiers"] if trait == "TRAIT_LEADER_HWARANG"}
    return attached == {"BBG_SEONDEOK_" + key for key in rows} and all(
        ability_values.circumstances(tables, "BBG_SEONDEOK_" + key, set()) == {
            "type": "MODIFIER_" + kind, "once": ("0", "0"), "for whom": owner,
            "to what": target, "arguments": args,
        } for key, (kind, owner, target, args) in rows.items()
    )


def nubia_matches(tables: dict, path: Path) -> bool:
    """The second district bonus comes from the Pyramid in its own city."""
    kandake = "TRAIT_LEADER_KANDAKE_OF_MEROE"
    ta_seti = "TRAIT_CIVILIZATION_TA_SETI"
    pyramid = "TRAIT_PYRAMID_DISTRICT_PRODUCTION_MODIFIER"
    experience = "NUBIA_RANGED_EXPERIENCE_MODIFIER"
    traits = tables["TraitModifiers"]

    def pays(trait, name, effect, args):
        if trait and (trait, name) not in traits:
            return False
        return ability_values.circumstances(tables, name, set()) == {
            "type": "MODIFIER_" + effect, "once": ("0", "0"), "arguments": args,
            "for whom": None, "to what": None,
        }

    if not all((
        pays(kandake, "TRAIT_BASE_DISTRICT_PRODUCTION_MODIFIER", "PLAYER_CITIES_ADJUST_ALL_DISTRICTS_PRODUCTION",
             [("Amount", "20")]),
        pays(None, pyramid, "SINGLE_CITY_ADJUST_DISTRICT_PRODUCTION_MODIFIER", [("Amount", "20")]),
        pays(ta_seti, "TRAIT_RANGED_EXPERIENCE_MODIFIER", "PLAYER_UNITS_GRANT_ABILITY",
             [("AbilityType", "ABILITY_" + experience)]),
        pays(None, experience, "PLAYER_UNIT_ADJUST_UNIT_EXPERIENCE_MODIFIER", [("Amount", "50")]),
        ("ABILITY_" + experience, experience) in tables["UnitAbilityModifiers"],
    )):
        return False
    eras = "ANCIENT CLASSICAL MEDIEVAL RENAISSANCE INDUSTRIAL MODERN ATOMIC INFORMATION".split()
    for era in eras:
        if not pays(ta_seti, f"BBG_TRAIT_{era}_RANGED_UNIT_PRODUCTION_NAVAL",
                    "PLAYER_CITIES_ADJUST_UNIT_TAG_ERA_PRODUCTION", [("Amount", "30"),
                    ("EraType", "ERA_" + era), ("UnitPromotionClass", "PROMOTION_CLASS_NAVAL_RANGED")]):
            return False
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        attachment = list(connection.execute(
            "SELECT ImprovementType FROM ImprovementModifiers WHERE ModifierId=?", (pyramid,)))
        tags = set(connection.execute("SELECT Tag FROM TypeTags WHERE Type=?", ("ABILITY_" + experience,)))
        income = sorted(connection.execute("""
            SELECT AdjacentDistrict, YieldType, YieldChange, TilesRequired
            FROM Improvement_Adjacencies JOIN Adjacency_YieldChanges ON YieldChangeId=ID
            WHERE ImprovementType='IMPROVEMENT_PYRAMID' AND ID LIKE 'BBG_%'
        """))
    finally:
        connection.close()
    expected = [
        ("DISTRICT_" + district, "YIELD_PRODUCTION", 1, 1)
        for district in ("ENCAMPMENT", "AERODROME")
    ] + [
        ("DISTRICT_" + district, "YIELD_" + kind, amount, 1)
        for district in ("GOVERNMENT", "DIPLOMATIC_QUARTER") for kind, amount in (("GOLD", 2), ("CULTURE", 1))
    ]
    return (attachment == [("IMPROVEMENT_PYRAMID",)] and tags == {("CLASS_RANGED",), ("CLASS_NAVAL_RANGED",)}
            and income == sorted(expected))


def mbande_matches(tables: dict, path: Path) -> bool:
    """Only Mbande gets the Mbanza grants. Her old continent bonuses are gone."""
    leader = "TRAIT_LEADER_NZINGA_MBANDE"
    grants = {name for trait, name in tables["TraitModifiers"] if trait == leader}
    if grants.intersection({"TRAIT_SAME_CONTINENT_YIELD", "TRAIT_FOREIGN_CONTINENT_YIELD"}):
        return False
    district = ("REQUIREMENT_CITY_HAS_DISTRICT", "0", (("DistrictType", "DISTRICT_MBANZA"),), None)
    for kind in ("GOLD", "CULTURE"):
        name = f"BBG_MODIFIER_MBANZA_ADD{kind}YIELD"
        if name not in grants or ability_values.circumstances(tables, name, set()) != {
            "type": "MODIFIER_PLAYER_CITIES_ADJUST_CITY_YIELD_MODIFIER", "once": ("0", "0"),
            "for whom": None, "to what": (None, (district,)),
            "arguments": [("Amount", "15"), ("YieldType", "YIELD_" + kind)],
        }:
            return False
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        for rule, district_name, kind in (
            ("COMMERCIAL_HUB", "COMMERCIAL_HUB", "GOLD"), ("THEATRE", "THEATER", "CULTURE"),
        ):
            row = f"BBG_MBANDE_{rule}_MBANZA"
            awards = list(connection.execute("""
                SELECT DistrictType, YieldType, YieldChange, TilesRequired, AdjacentDistrict
                FROM District_Adjacencies JOIN Adjacency_YieldChanges ON YieldChangeId=ID
                WHERE ID=?
            """, (row,)))
            if awards != [("DISTRICT_" + district_name, "YIELD_" + kind, 2, 1, "DISTRICT_MBANZA")]:
                return False
            allowed = set(connection.execute("""
                SELECT CivilizationType FROM CivilizationTraits EXCEPT
                SELECT CivilizationType FROM CivilizationTraits JOIN ExcludedAdjacencies USING (TraitType)
                WHERE YieldChangeId=?
            """, (row,)))
            excluded = set(connection.execute("""
                SELECT LeaderType FROM LeaderTraits JOIN ExcludedAdjacencies USING (TraitType)
                WHERE YieldChangeId=? AND LeaderType IN ('LEADER_NZINGA_MBANDE','LEADER_MVEMBA')
            """, (row,)))
            if allowed != {("CIVILIZATION_KONGO",)} or excluded != {("LEADER_MVEMBA",)}:
                return False
    finally:
        connection.close()
    return True


def nkisi_rewards_match(tables: dict) -> bool:
    """Check the Great Work and Great Person bonuses in game/leader_great_works.rs."""
    nkisi, mbande = "TRAIT_CIVILIZATION_NKISI", "TRAIT_LEADER_NZINGA_MBANDE"
    always = {"once": ("0", "0"), "for whom": None, "to what": None}
    for kind in ("RELIC", "ARTIFACT", "SCULPTURE"):
        name = "TRAIT_GREAT_WORK_FAITH_" + kind
        actual = ability_values.circumstances(tables, name, set())
        if (nkisi, name) not in tables["TraitModifiers"] or actual != {
            **always, "type": "MODIFIER_PLAYER_CITIES_ADJUST_GREATWORK_YIELD",
            "arguments": [("GreatWorkObjectType", "GREATWORKOBJECT_" + kind),
                          ("YieldChange", "2"), ("YieldType", "YIELD_FAITH")],
        }:
            return False
    for kind in ("WRITER", "MERCHANT", "ARTIST", "MUSICIAN"):
        name = f"TRAIT_DOUBLE_{kind}_POINTS"
        owners = {trait for trait, modifier in tables["TraitModifiers"] if modifier == name}
        actual = ability_values.circumstances(tables, name, set())
        if owners != {mbande if kind == "MERCHANT" else nkisi} or actual != {
            **always, "type": "MODIFIER_PLAYER_ADJUST_GREAT_PERSON_POINTS_PERCENT",
            "arguments": [("Amount", "50"), ("GreatPersonClassType", "GREAT_PERSON_CLASS_" + kind)],
        }:
            return False
    return True


def powered_building_income(db, buildings: dict) -> int:
    """Power supplements base yields. Powered Amenities use a separate table."""
    yields = {"powered_" + name for name in ("food", "production", "gold", "science", "culture", "faith")}
    printed = {
        (name, key): amount for name, spec in buildings.items()
        for key, amount in spec.get("effects", {}).items() if key in yields
    }
    active = {
        (fidelity.slug(host, "BUILDING_"), "powered_" + name.removeprefix("YIELD_").lower()): amount
        for host, name, amount in db.execute("""
            SELECT BuildingType, YieldType, YieldChange FROM Building_YieldChangesBonusWithPower
        """)
    }
    if active.keys() != printed.keys():
        raise ValueError(f"Powered building yields changed shape: {sorted(active.keys() ^ printed.keys())}")
    for (name, key), amount in active.items():
        buildings[name]["effects"][key] = amount
    return sum(amount != printed[key] for key, amount in active.items())


def plantation_and_railroad_match(tables: dict, path: Path) -> bool:
    """The league grants Production to non-hill Plantations and changes the Railroad unlock and cost."""
    bonus = "BBG_PLANTATION_PROD_FLAT_TILE"
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        route = connection.execute(
            "SELECT PrereqTech, BuildOnlyWithUnit, BuildWithUnitChargeCost FROM Routes_XP2 "
            "WHERE RouteType='ROUTE_RAILROAD'",
        ).fetchone()
        costs = list(connection.execute(
            "SELECT ResourceType, BuildWithUnitCost FROM Route_ResourceCosts "
            "WHERE RouteType='ROUTE_RAILROAD'",
        ))
        plots = list(connection.execute(
            "SELECT ImprovementType FROM ImprovementModifiers WHERE ModifierId=?", (bonus,),
        ))
    finally:
        connection.close()
    return (route == ("TECH_SCIENTIFIC_THEORY", 1, 0)
            and costs == [("RESOURCE_IRON", 1)] and plots == [("IMPROVEMENT_PLANTATION",)]
            and ability_values.circumstances(tables, bonus, set()) == {
                "type": "MODIFIER_SINGLE_PLOT_ADJUST_PLOT_YIELDS", "once": ("0", "0"),
                "for whom": None, "to what": (None, (("REQUIREMENT_PLOT_IS_HILLS", "1", (), None),)),
                "arguments": [("Amount", "1"), ("YieldType", "YIELD_PRODUCTION")],
            })


def unique_unit_traits_match(tables: dict, path: Path) -> bool:
    """Verify active ability links and their complete circumstances for four league units."""
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        active = {name for (name,) in connection.execute(
            "SELECT UnitAbilityType FROM UnitAbilities WHERE Inactive=0"
        )}
    finally:
        connection.close()
    tags = tables["TypeTags"]
    modifiers = tables["UnitAbilityModifiers"]

    def grants(unit: str, tag: str, ability: str, modifier: str,
               kind: str, condition: str | None, arguments: list) -> bool:
        if (modifier,) not in tables["Modifiers"]:
            return False
        data = ability_values.circumstances(tables, modifier, set())
        # Stock XML spells the shared EscortMobility flag "true". The
        # resolved gameplay cache normalizes that same boolean to "1".
        if data and data["arguments"] == [("EscortMobility", "true")]:
            data = dict(data, arguments=[("EscortMobility", "1")])
        return (ability in active and (unit, tag) in tags and (ability, tag) in tags
                and (ability, modifier) in modifiers
                and data == {
                    "type": kind, "once": ("0", "0"), "for whom": None,
                    "to what": (None, ((condition, "0", (), None),)) if condition else None,
                    "arguments": arguments,
                })

    oromo = ("UNIT_ETHIOPIAN_OROMO_CAVALRY", "CLASS_ETHIOPIAN_OROMO_CAVALRY",
             "ABILITY_ETHIOPIAN_OROMO_CAVALRY")
    cart = ("UNIT_SUMERIAN_WAR_CART", "CLASS_WAR_CART")
    hill = "REQUIREMENT_PLOT_IS_HILLS"
    combat = "MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH"
    return (
        # The SQL deletes the stock movement discount from Modifiers.
        # An unbound UnitAbilityModifiers link can survive a local replay.
        {name for ability, name in modifiers if ability == oromo[2] and (name,) in tables["Modifiers"]}
        == {"BBG_OROMO_MOVEMENT_ON_HILL", "OROMO_HILLS_COMBAT_BBG"}
        and grants(*oromo, "BBG_OROMO_MOVEMENT_ON_HILL", "MODIFIER_PLAYER_UNIT_ADJUST_MOVEMENT",
                   hill, [("Amount", "1")])
        and grants(*oromo, "OROMO_HILLS_COMBAT_BBG", combat, hill, [("Amount", "4")])
        and grants("UNIT_CREE_OKIHTCITAW", "CLASS_CREE_OKIHTCITAW",
                   "BBG_ABILITY_OKIHTCITAW_STRONG_AGAINST_STRONGER_UNITS",
                   "BBG_OKIHTCITAW_STRONG_AGAINST_STRONGER_UNITS", combat,
                   "REQUIREMENT_OPPONENT_IS_STRONGER", [("Amount", "5")])
        and grants(*cart, "ABILITY_WAR_CART_COMBAT_STRENGTH_VS_BARBS_BBG",
                   "WAR_CART_COMBAT_STRENGTH_VS_BARBS_BBG", combat,
                   "REQUIREMENT_OPPONENT_IS_BARBARIAN", [("Amount", "4")])
        and grants(*cart, "BBG_ABILITY_WAR_CART_ESCORT_CIVILIANS",
                   "ESCORT_MOBILITY_SHARED_MOVEMENT", "MODIFIER_UNIT_ADJUST_ESCORT_MOBILITY",
                   None, [("EscortMobility", "1")])
        and grants("UNIT_OTTOMAN_BARBARY_CORSAIR", "CLASS_CORSAIR", "ABILITY_CORSAIR",
                   "BBG_BARBARY_CORSAIR_OCEAN_NAVIGATION", "MODIFIER_PLAYER_UNIT_ADJUST_VALID_TERRAIN",
                   None, [("TerrainType", "TERRAIN_OCEAN"), ("Valid", "1")])
    )


def flood_barrier_matches(db) -> bool:
    rows = db.execute("""
        SELECT Cost, PrereqTech, CostMultiplierPerTile, CostMultiplierPerSeaLevel,
               UnitType, PercentProductionPerCharge
        FROM Buildings JOIN Buildings_XP2 USING(BuildingType)
        JOIN Building_BuildChargeProductions USING(BuildingType)
        WHERE BuildingType='BUILDING_FLOOD_BARRIER'
    """)
    return list(map(tuple, rows)) == [
        (120, "TECH_SCIENTIFIC_THEORY", 0, 0, "UNIT_MILITARY_ENGINEER", 50)
    ]


def malon_raider_matches(tables: dict, path: Path) -> bool:
    """Check the whole replacement kit before removing the two stock bonuses."""
    ability = "ABILITY_MAPUCHE_MALON_RAIDER"
    unit = "UNIT_MAPUCHE_MALON_RAIDER"
    tag = "CLASS_MAPUCHE_MALON_RAIDER"
    promotion = "BBG_MALON_RAIDER_FREE_PROMOTION"
    movement = "BBG_MALON_MOV_FLAT_TERRAIN"
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        replacement = connection.execute(
            "SELECT ReplacesUnitType FROM UnitReplaces WHERE CivUniqueUnitType = ?", (unit,)
        ).fetchone()
        active = connection.execute(
            "SELECT Inactive FROM UnitAbilities WHERE UnitAbilityType = ?", (ability,)
        ).fetchone()
    finally:
        connection.close()
    if replacement != ("UNIT_COURSER",) or active != (0,):
        return False
    if not {(unit, tag), (ability, tag)} <= tables["TypeTags"].keys():
        return False
    if {name for owner, name in tables["UnitAbilityModifiers"] if owner == ability} != {
        promotion, movement,
    }:
        return False
    always = {"once": ("0", "0"), "for whom": None}
    return ability_values.circumstances(tables, promotion, set()) == {
        **always, "type": "MODIFIER_PLAYER_UNIT_ADJUST_GRANT_EXPERIENCE",
        "to what": None, "arguments": [("Amount", "-1")],
    } and ability_values.circumstances(tables, movement, set()) == {
        **always, "type": "MODIFIER_PLAYER_UNIT_ADJUST_MOVEMENT",
        "to what": (None, (("REQUIREMENT_PLOT_IS_HILLS", "1", (), None),)),
        "arguments": [("Amount", "1")],
    }


def wall_defense_matches(db: sqlite3.Connection, tables: dict) -> bool:
    """Wall HP, the strength of a tier and the major leader's modifier are separate."""
    if set(db.execute("""
        SELECT BuildingType, OuterDefenseStrength FROM Buildings
        WHERE OuterDefenseHitPoints > 0 OR OuterDefenseStrength <> 0""")) != {
        ("BUILDING_WALLS", 1), ("BUILDING_CASTLE", 6),
        ("BUILDING_STAR_FORT", 3), ("BUILDING_TSIKHE", 3),
    }:
        return False
    if set(db.execute("""
        SELECT Building, PrereqBuilding FROM BuildingPrereqs WHERE Building IN
        ('BUILDING_WALLS', 'BUILDING_CASTLE', 'BUILDING_STAR_FORT', 'BUILDING_TSIKHE')""")) != {
        ("BUILDING_CASTLE", "BUILDING_WALLS"), ("BUILDING_STAR_FORT", "BUILDING_CASTLE"),
    }:
        return False
    if db.execute("""
        SELECT ReplacesBuildingType FROM BuildingReplaces
        WHERE CivUniqueBuildingType = 'BUILDING_TSIKHE'""").fetchall() != [("BUILDING_WALLS",)]:
        return False
    modifier = "ALL_CIV_WALL_BASTION_REFIX_MODIFIER_BBG"
    if ability_values.attachments(tables).get(modifier) != {("TraitModifiers", "TRAIT_LEADER_MAJOR_CIV")}:
        return False
    return ability_values.circumstances(tables, modifier, set()) == {
        "type": "MODIFIER_PLAYER_CITIES_ADJUST_OUTER_DEFENSE",
        "once": ("0", "0"), "for whom": None,
        "to what": (None, (("REQUIREMENT_CITY_HAS_BUILDING", "0",
                            (("BuildingType", "BUILDING_WALLS"),), None),)),
        "arguments": [("Amount", "-1")],
    }


def robot_air_defense_matches(tables: dict) -> bool:
    """The Advanced AI promotion adds 20 to the Robot's separate AntiAirCombat."""
    grant, bonus = "GDR_AA_DEFENSE_UPGRADE", "GDR_AA_DEFENSE"
    promotion, tag = "PROMOTION_GDR_AA_DEFENSE", "CLASS_GIANT_DEATH_ROBOT"
    held = ability_values.attachments(tables)
    if held.get(grant) != {("TechnologyModifiers", "TECH_ADVANCED_AI")}:
        return False
    if held.get(bonus) != {("UnitPromotionModifiers", promotion)}:
        return False
    robots = {unit for unit, kind in tables["TypeTags"] if kind == tag and unit.startswith("UNIT_")}
    if robots != {"UNIT_GIANT_DEATH_ROBOT"}:
        return False
    if ability_values.circumstances(tables, grant, set()) != {
        "type": "MODIFIER_PLAYER_UNITS_GRANT_PROMOTION", "once": ("0", "0"), "for whom": None,
        "to what": (None, (("REQUIREMENT_UNIT_TAG_MATCHES", "0", (("Tag", tag),), None),)),
        "arguments": [("PromotionType", promotion)],
    }:
        return False
    return ability_values.circumstances(tables, bonus, set()) == {
        "type": "MODIFIER_SINGLE_UNIT_ADJUST_ANTI_AIR_STRENGTH_MODIFIER",
        "once": ("0", "0"), "for whom": None, "to what": None,
        "arguments": [("Amount", "20")],
    }


def huszar_matches(tables: dict, path: Path) -> bool:
    """Every playable city-state has a grant. The host also has unused minor leaders."""
    ability, tag = "ABILITY_HUSZAR", "CLASS_HUSZAR"
    if {kind for owner, kind in tables["TypeTags"] if owner == ability} != {tag}:
        return False
    if {owner for owner, kind in tables["TypeTags"] if kind == tag} != {ability, "UNIT_HUNGARY_HUSZAR"}:
        return False
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        if db.execute("SELECT Inactive FROM UnitAbilities WHERE UnitAbilityType=?", (ability,)).fetchone() != (0,):
            return False
        seats = {leader for leader, in db.execute("""
            SELECT l.LeaderType FROM CivilizationLeaders l JOIN Civilizations c USING(CivilizationType)
            WHERE c.StartingCivilizationLevelType='CIVILIZATION_LEVEL_CITY_STATE'""")}
    prefix = "BBG_MODIFIER_HUSZAR_SUZ_"
    grants = {key for owner, key in tables["UnitAbilityModifiers"] if owner == ability}
    if not seats or any(prefix + seat not in grants for seat in seats):
        return False
    for key in grants:
        if not key.startswith(prefix + "LEADER_MINOR_CIV_"):
            return False
        leader = key.removeprefix(prefix)
        if ability_values.circumstances(tables, key, set()) != {
            "type": "MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH", "once": ("0", "0"), "for whom": None,
            "to what": (None, (("REQUIREMENT_PLAYER_IS_SUZERAIN_OF_X", "0",
                                (("LeaderType", leader),), None),)),
            "arguments": [("Amount", "2")],
        }:
            return False
    return True


def tiger_matches(tables: dict, path: Path) -> bool:
    """Only an attacking Crouching Tiger firing at an adjacent enemy unit."""
    unit = "UNIT_CHINESE_CROUCHING_TIGER"
    ability = "ABILITY_TIGER_ADJACENCY_DAMAGE_CPLMOD"
    tag = "CLASS_CROUCHING_TIGER"
    modifier = "TIGER_ADJACENCY_DAMAGE"
    db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        replacement = db.execute(
            "SELECT ReplacesUnitType FROM UnitReplaces WHERE CivUniqueUnitType = ?", (unit,)
        ).fetchall()
        active = db.execute(
            "SELECT Inactive FROM UnitAbilities WHERE UnitAbilityType = ?", (ability,)
        ).fetchone()
    finally:
        db.close()
    if replacement != [("UNIT_CROSSBOWMAN",)] or active != (0,):
        return False
    if {owner for owner, kind in tables["TypeTags"] if kind == tag} != {unit, ability}:
        return False
    if {key for owner, key in tables["UnitAbilityModifiers"] if owner == ability} != {modifier}:
        return False
    return ability_values.circumstances(tables, modifier, set()) == {
        "type": "MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH", "once": ("0", "0"), "for whom": None,
        "to what": ("REQUIREMENTSET_TEST_ALL", (
            ("REQUIREMENT_PLAYER_IS_ATTACKING", "0", (), None),
            ("REQUIREMENT_PLOT_ADJACENT_TO_OWNER", "0", (("MinDistance", "0"),), None),
        )),
        "arguments": [("Amount", "7")],
    }


def meteor_rewards_match(db: sqlite3.Connection) -> bool:
    """The two rewards in BBG apply to existing sites. No new showers at any intensity."""
    rows = db.execute("""
        SELECT SubTypeGoodyHut, Weight, Turn, ModifierID, UpgradeUnit, Experience, Heal, Relic,
               Trader, MinOneCity, RequiresUnit
        FROM GoodyHutSubTypes WHERE GoodyHut='METEOR_GOODIES' ORDER BY 1""").fetchall()
    if [tuple(row) for row in rows] != [
            ("METEOR_GRANT_GOODIES", 99, 30, "GOODY_METEOR_FREE_UNIT", 0, 0, 0, 0, 0, 0, 0),
            ("METEOR_GRANT_TWO_TECH_BOOSTS", 1, 0, "GOODY_SCIENCE_GRANT_TWO_TECH_BOOSTS", 0, 0, 0, 0, 0, 0, 0)]:
        return False
    if db.execute("""SELECT 1 FROM GoodyHutSubTypes_XP2
                     WHERE SubTypeGoodyHut IN (SELECT SubTypeGoodyHut FROM GoodyHutSubTypes
                         WHERE GoodyHut='METEOR_GOODIES')""").fetchone():
        return False
    rates = db.execute("""SELECT RealismSettingType, OccurrencesPerGame FROM RandomEvent_Frequencies
                          WHERE RandomEventType='RANDOM_EVENT_METEOR_SHOWER'""")
    if dict(rates) != {"REALISM_SETTING_" + kind: 0 for kind in ("LIGHT", "MODERATE", "HEAVY", "HYPERREAL")}:
        return False
    for grant, kind, values in (
        ("GOODY_SCIENCE_GRANT_TWO_TECH_BOOSTS", "GRANT_RANDOM_TECHNOLOGY_BOOST_GOODY_HUT", {"Amount": "2"}),
        ("GOODY_METEOR_FREE_UNIT", "GRANT_ADVANCED_UNIT_OF_CLASS_IN_NEAREST_OWNER_CITY_AND_APPLY_ABILITY",
         {"ModifierId": "GOODY_METEOR_UNIT_REFUND_COST", "UnitPromotionClassType": "PROMOTION_CLASS_HEAVY_CAVALRY"}),
        ("GOODY_METEOR_UNIT_REFUND_COST", "UNIT_ADJUST_IGNORE_RESOURCE_MAINTENANCE", {"Ignore": "1"}),
    ):
        policy = db.execute("""SELECT ModifierType, OwnerRequirementSetId, SubjectRequirementSetId
                               FROM Modifiers WHERE ModifierId=?""", (grant,)).fetchone()
        if not policy or tuple(policy) != ("MODIFIER_PLAYER_" + kind, None, None):
            return False
        args = dict(db.execute("SELECT Name, Value FROM ModifierArguments WHERE ModifierId=?", (grant,)))
        if args.get("Ignore") == "true":
            args["Ignore"] = "1"
        if args != values:
            return False
    return True


def marsh_wonders_match(tables: dict) -> bool:
    """The two conditions implemented in game/city/tile_yields.rs, including the
    unchanged Production amount. A different wonder or a new condition needs review."""
    expected = ("REQUIREMENTSET_TEST_ANY", tuple(
        ("REQUIREMENT_PLOT_FEATURE_TYPE_MATCHES", "0", (("FeatureType", feature),), None)
        for feature in ("FEATURE_MARSH", "FEATURE_PANTANAL", "FEATURE_UBSUNUR_HOLLOW")
    ))
    return all(
        ability_values.circumstances(tables, modifier, set())["to what"] == expected
        for modifier in ("ETEMENANKI_SCIENCE_MARSH", "ETEMENANKI_PRODUCTION_MARSH")
    )


def build(mod: Path, stock_path: Path, modded_path: Path):
    """(files, report lines, problems) for the mod on this database."""
    statements_run = run_mod(mod, stock_path, modded_path)
    stock = fidelity.load_cache_database(stock_path)
    modded = fidelity.load_cache_database(modded_path)
    ours, problems = Ours(), []
    if not treasure_fleet_matches(modded.tables):
        problems.append("Spain has different naval formation civics or trade bonuses")
    if not tokugawa_routes_match(modded.tables):
        problems.append("Tokugawa has different domestic trade modifiers")
    with closing(sqlite3.connect(modded_path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        if not district_routes_match(db):
            problems.append("League Preserve or Aerodrome trade yields differ")
    if not japanese_gold_matches(modded.tables, modded_path):
        problems.append("Japan has different Gold adjacency")
    if not lautaro_matches(modded.tables):
        problems.append("Lautaro has different Loyalty or Appeal modifiers")
    if not production.matches(modded.tables):
        problems.append("League construction, Treasure Fleet or Nobel Prize modifiers changed")
    if not mana_matches(modded.tables):
        problems.append("Kupe has different opening, navigation or plot bonuses")
    if not mother_russia_matches(modded.tables):
        problems.append("Russia's Tundra plots or city centers use different yields")
    if not coastal_economies_match(modded.tables):
        problems.append("Gitarja's coastal Faith or Australia's Appeal and Pasture bonuses changed")
    if not envoy_faith_matches(modded.tables):
        problems.append("Tamar has different envoy income")
    if not leader_beliefs_match(modded.tables):
        problems.append("Philip or Mvemba has different religion modifiers")
    if not macedon_matches(modded.tables, modded_path):
        problems.append("Macedonian conquest grants differ from the engine")
    if not nkisi_rewards_match(modded.tables):
        problems.append("Kongo has different Great Work or Great Person rewards")
    if not political_philosophy_matches(modded.tables, modded_path):
        problems.append("Combat adjustment before Political Philosophy changed")
    if not hwarang_matches(modded.tables):
        problems.append("Seondeok has different Governor rewards")
    if not cities.matches(modded.tables, modded_path):
        problems.append("Yongle or Victoria (Age of Steam) has different city income")
    if not mbande_matches(modded.tables, modded_path):
        problems.append("Nzinga Mbande has different Mbanza rewards")
    if not nubia_matches(modded.tables, modded_path):
        problems.append("Nubia has different Pyramid or naval ranged bonuses")
    drop_rules_for_others(stock, stock_path, ours)
    drop_rules_for_others(modded, modded_path, ours)
    drop_abilities_moved_to_others(modded, stock, modded_path, ours)
    name_new_cards(modded)
    if improvement_grants_match(modded.tables, modded_path):
        grants_written = write_improvement_grants(ours)
    else:
        grants_written = 0
        problems.append("Golf Course or Geothermal Plant grants differ from the engine")
    drop_level_above_ecstatic(modded)
    drop_modifiers_taken_away(modded, ours)
    preachers.apply(modded.tables, ours.file("buildings"), ours.file("wonders"))
    wonder_rows = wonders.apply(modded.tables, ours.file("wonders"))
    named = {
        row["BuildingType"].removeprefix("BUILDING_")
        for row in modded.rows("Buildings") if fidelity.truthy(row.get("IsWonder"))
    }
    problems += wonders.census(stock.tables, modded.tables, named, wonder_rows)
    structure_rows = structures.apply(
        modded.tables,
        *(ours.file(name) for name in ("buildings", "districts", "techs", "tree_effects")),
    )
    problems += structures.census(stock.tables, modded.tables, named, structure_rows)
    written: dict[str, int] = {"Religious buildings": 10, "Wonder grants": len(wonder_rows),
                               "Building and district grants": len(structure_rows)}
    districts = ours.file("districts")
    written["Stave Church"] = 2
    if district_economy_matches(modded.tables, districts):
        districts["observatory"]["housing"] = 1
        districts["entertainment_complex"]["amenity"] = 2
        del districts["bath"]["amenity"]
        districts["canal"]["tech"] = "buttress"
        written["District housing, amenities and technology"] = 4
    else:
        problems.append("District discounts, Preserve defense, housing, amenities or Canal unlock differ")
    with closing(sqlite3.connect(modded_path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        try:
            written["District specialists and Great Person points"] = specialists.apply(db, districts)
        except ValueError as error:
            problems.append(str(error))
    if throne_matches(modded.tables):
        effects = ours.file("buildings")["warlords_throne"]["effects"]
        del effects["capture_city_duration"], effects["capture_city_production_pct"]
        effects.update(strategic_stockpile=30, military_unit_production_pct=25, unit_maintenance_discount=1)
        written["Warlord's Throne"] = 3
    else:
        problems.append("Warlord's Throne capture, storage, training or maintenance changed")
    if plantation_and_railroad_match(modded.tables, modded_path):
        ours.file("improvements")["plantation"].setdefault("effects", {})["flat_production"] = 1
        ours.file("tree_effects")["techs"].setdefault("scientific_theory", {})["railroad_iron_only"] = 1
        written["Plantations and railroads"] = 2
    else:
        problems.append("Different Plantation Production, Railroad unlock or Railroad materials")
    if huszar_matches(modded.tables, modded_path):
        ours.file("units")["huszar"].setdefault("effects", {})["combat_per_suzerain"] = 2
        written["Huszár suzerainty"] = 1
    else:
        problems.append("Huszár combat grants differ from the city-state roster or suzerainty rules")
    try:
        written["Building resource grants"] = supplies.apply(modded.tables, ours.file("buildings"))
        written["Resources for every player"] = supplies.everybody(modded.tables)
    except ValueError as error:
        problems.append(str(error))
    try:
        written["Plaza buildings"] = plaza.apply(modded.tables, ours.file("buildings"))
    except ValueError as error:
        problems.append(str(error))
    if robot_air_defense_matches(modded.tables):
        ours.file("tree_effects")["techs"]["advanced_ai"]["gdr_anti_air_strength"] = 20
        written["Advanced AI"] = 1
    else:
        problems.append("Giant Death Robot has a different Advanced AI air defense upgrade")
    with closing(sqlite3.connect(modded_path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        if flood_barrier_matches(db):
            # The stock effect would override the printed price in the city queue.
            del ours.file("buildings")["flood_barrier"]["effects"]["cost_per_coastal_lowland"]
        else:
            problems.append("Flood Barrier construction or its Engineer charge differs")
    # UnitReplaces and a unit's own ability are outside the Units table.
    if malon_raider_matches(modded.tables, modded_path):
        raider = ours.file("units")["malon_raider"]
        raider["replaces"] = "courser"
        del raider["effects"]["pillage_cost"]
        raider["effects"]["free_promotion"] = 1
        written["Units"] = 3
    else:
        problems.append("Malón Raider has a different replacement or unit ability")
    if unique_unit_traits_match(modded.tables, modded_path):
        oromo = ours.file("units")["oromo_cavalry"]
        oromo["modifiers"].remove("ethiopian_oromo_cavalry_ignore_hills_movement_penalty")
        if not oromo["modifiers"]:
            del oromo["modifiers"]
        ours.file("units")["war_cart"].setdefault("effects", {})["escort_mobility"] = 1
        written["Units"] = written.get("Units", 0) + 2
    else:
        problems.append("Oromo Cavalry, Okihtcitaw, War-Cart or Barbary Corsair ability changed")
    if tiger_matches(modded.tables, modded_path):
        tiger = ours.file("units")["crouching_tiger"]
        tiger["replaces"] = "crossbowman"
        tiger.setdefault("effects", {})["adjacent_unit_shot"] = 7
        written["Units"] = written.get("Units", 0) + 2
    else:
        problems.append("Crouching Tiger has a different replacement or adjacent shot")
    if hetairoi_match(modded.tables, modded_path):
        del ours.file("units")["hetairoi"]["replaces"]
        written["Units"] = written.get("Units", 0) + 1
    else:
        problems.append("Hetairoi replacement or Great General ability changed")
    try:
        grants = commanders.changes(modded_path)
    except ValueError as error:
        problems.append(str(error))
    else:
        for person, fields in grants.items():
            ours.file("great_people")[person].update(fields)
        written["GreatPeople"] = len(grants)
    revalued: set[str] = set()
    left: dict[str, list[str]] = {}
    new_rows: dict[str, list[str]] = {}
    for (table, _, before), (_, _, after) in zip(league_audits(stock), league_audits(modded)):
        for entry, field, value in changes(before, after, table in NODE_TABLES):
            why = reason(table, entry, field)
            if why is None and not ours.models(table, entry):
                why = "CIVVIS does not have it"
            if why is None and ours.write(table, entry, field, value):
                written[table] = written.get(table, 0) + 1
                if table == "Abilities":
                    revalued.add(entry)
            elif why is None:
                problems.append(f"{table} {entry} {field}: nowhere to write {value!r}")
            else:
                left.setdefault(f"{table}: {why}", []).append(f"{entry} {field}")
        if table in NODE_TABLES:
            continue
        added = sorted(set(after) - set(before))
        if table == "GoodyHuts":
            meteor = "meteor_goodies/meteor_grant_two_tech_boosts"
            with closing(sqlite3.connect(modded_path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
                if meteor not in added or not meteor_rewards_match(db):
                    problems.append("BBG meteor site gates, grants or frequencies changed")
                else:
                    ours.file("goody_huts")["meteor_goodies"]["meteor_grant_two_tech_boosts"] = {
                        "weight": 1, "reward": {"tech_boosts": 2},
                    }
                    written[table] = written.get(table, 0) + 2
                    added.remove(meteor)
        if added:
            if table == "Policies":
                for entry in added:
                    ours.file("policies")[entry] = {"effects": {}}
                    for field, value in after[entry].items():
                        ours.write(table, entry, field, whole(value))
                written["new cards"] = len(added)
                revalued |= {f"policies/{entry}/new" for entry in added}
            elif table == "UnitProductionCards":
                for entry in added:
                    ours.write(table, entry, "classes", after[entry]["classes"])
            elif table == "Resources" and added == ["bbg_dummy_resource_macedon"]:
                # The timed grant checked above uses a player counter. The
                # token itself should never be placed on the map.
                pass
            else:
                new_rows[table] = added
        for entry in sorted(set(before) - set(after)):
            if ours.remove(table, entry):
                written[table] = written.get(table, 0) + 1

    try:
        added = retirements.project(modded_path, ours.file("great_people"))
    except ValueError as error:
        problems.append(str(error))
    else:
        written["GreatPeople"] = written.get("GreatPeople", 0) + added
    written["Improvement modifiers"] = grants_written
    problems += [
        f"{path}: its note is the game's" for path in rewrite_notes(ours, revalued)
    ]
    unlike = ability_values.told_apart(stock.tables, modded.tables, fidelity.load_ours)
    conditions.take_verified(modded.tables, unlike)
    with closing(sqlite3.connect(modded_path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        if not cossack_matches(db, modded.tables):
            problems.append("Cossack local combat has a different owner or territory test")
        try:
            military.advancement(db, ours.file("units"))
        except ValueError as error:
            problems.append(str(error))
        try:
            written["Powered building yields"] = powered_building_income(db, ours.file("buildings"))
        except ValueError as error:
            problems.append(str(error))
        if wall_defense_matches(db, modded.tables):
            buildings = ours.file("buildings")
            buildings["walls"]["effects"]["outer_defense_strength"] = 1
            buildings["medieval_walls"]["effects"]["outer_defense_strength"] = 6
            buildings["tsikhe"]["replaces"] = "walls"
            del buildings["tsikhe"]["requires"]
            for ancient in ("walls", "tsikhe"):
                buildings[ancient]["effects"]["major_wall_defense"] = -1
            written["Wall strengths and Tsikhe replacement"] = 6
        else:
            problems.append("Wall strength, major leader modifier or Tsikhe replacement differs")
        if first_emperor_matches(db):
            ours.file("improvements")["great_wall"]["effects"]["adjacent_great_wall_gold"] = 1
            ours.file("tree_effects")["techs"]["castles"]["great_wall_culture_adjacency"] = 1
            written["Great Wall adjacencies"] = 2
            for kind in ("CIVIC", "TECHNOLOGY"):
                modifier = f"TRAIT_{kind}_BOOST_WONDER_ERA"
                key = "abilities/" + modifier.lower()
                if unlike.get(key) == [modifier + ": owner"]:
                    del unlike[key]
                else:
                    problems.append(f"{modifier} no longer moves from China to Qin")
        else:
            problems.append("Great Wall or First Emperor bonuses differ from the engine")
    if recon_promotions_match(modded.tables):
        promotions = ours.file("promotions")
        promotions["sentry"]["modifiers"] = ["spyglass_bonus_sight"]
        promotions["sentry"]["note"] = "Sees 1 tile farther and through Woods and Rainforest."
        del promotions["spyglass"]["modifiers"]
        promotions["spyglass"]["effects"] = {"movement": 2}
        promotions["spyglass"]["note"] = "+2 Movement."
        written["Recon promotions"] = 2
    else:
        problems.append("Sentry sight or Spyglass movement has different recipients or effects")
    monks = "beliefs/follower/warrior_monks/effects/warrior_monks_in_city"
    if unlike.get(monks) == ["ALLOW_WARRIOR_MONKS: type, to what, arguments"] and monks_purchase_matches(
        modded.tables
    ):
        del unlike[monks]
    else:
        problems.append("Warrior Monks purchase differs from the engine")
    etemenanki = "wonders/etemenanki/effects/empire_marsh_science"
    if unlike.get(etemenanki) == ["ETEMENANKI_SCIENCE_MARSH: to what"] and marsh_wonders_match(
        modded.tables
    ):
        del unlike[etemenanki]
    else:
        problems.append("Etemenanki marsh requirements differ from the engine")
    problems += [
        f"{path} differs in more than its amount ({'; '.join(unlike[path])})"
        for path in sorted(unlike.keys() - STILL_DIFFERENT.keys())
    ]
    problems += [
        f"{path} differs in its amount alone" for path in STILL_DIFFERENT.keys() - unlike.keys()
    ]

    left_out = ability_values.card_parts_left_out(
        stock.tables, modded.tables, fidelity.load_ours
    )
    left_out.discard(("BELIEF_WARRIOR_MONKS", MONKS_CITY))  # Checked above.
    parts = ability_values.league_card_parts(modded.tables)
    problems += [
        f"{card} {modifier}: nothing of ours says it"
        for card, modifier in sorted(left_out - parts)
    ]
    problems += [
        f"{card} no longer has {modifier}" for card, modifier in sorted(parts - left_out)
    ]
    if ("POLICY_PUBLIC_TRANSPORT", "PUBLICTRANSPORT_FARMREPLACEGOLD") in parts & left_out:
        transport = ours.file("policies")["public_transport"]
        transport["effects"]["farm_replacement_gold_per_appeal"] = 50
        transport["note"] += (
            " A Neighborhood replacing a Farm earns 50 Gold per point of positive Appeal."
            " Premier League games prohibit this placement."
        )
        written["Public Transport"] = 1
    else:
        problems.append("Public Transport has a different Farm replacement rule")

    # Read the result again the way the audit reads the shipped files.
    shipped_reader = fidelity.load_ours
    fidelity.load_ours = lambda name: ours.files.get(name) or shipped_reader(name)
    try:
        for audit in league_audits(modded):
            result = fidelity.compare(*audit)
            for row in result["divergences"]:
                if reason(row["table"], row["entry"], row["field"]) is None:
                    problems.append(
                        "{table} {entry} {field}: {ours} is not {theirs}".format(**row)
                    )
    finally:
        fidelity.load_ours = shipped_reader

    governors.apply(modded_path, ours.file("governors"))
    liang.improvements(modded_path, ours.file("improvements"))
    dedications.apply(modded_path, ours.file("dedications"))
    files = {
        name: part
        for name in sorted(ours.files)
        if (part := overlay_of(ours.shipped[name], ours.files[name]))
    }
    report = [f"{statements_run} statements, {sum(written.values())} numbers written"]
    report += [f"  {table}: {count}" for table, count in written.items()]
    report += [f"not carried, {why}: {', '.join(rows)}" for why, rows in left.items()]
    report += [f"new in {table}: {', '.join(rows)}" for table, rows in new_rows.items()]
    report += [f"carried by its amount alone, {path}: {why}" for path, why in STILL_DIFFERENT.items()]
    report.append(modifier_report(stock.tables, modded.tables))
    return files, report, problems


def modifier_report(stock: dict, modded: dict) -> str:
    """How much of what things do is left out, counted in the modifiers that
    somebody has."""
    pairs = ability_values.abilities(fidelity.load_ours).values()
    carried = {name for pair in pairs for name in pair.modifiers} | {MONKS_CITY}
    had, held = ability_values.attachments(stock), ability_values.attachments(modded)
    changed = {
        key[0]
        for key, row in modded["ModifierArguments"].items()
        if row["Value"] != stock["ModifierArguments"].get(key, row)["Value"]
    } & had.keys() & held.keys()
    added, gone = held.keys() - had.keys(), had.keys() - held.keys()
    return "modifiers not carried: {} new, {} removed, {} with another value".format(
        *(len(names - carried) for names in (added, gone, changed))
    )


def text(value) -> str:
    return json.dumps(value, indent=2, sort_keys=True, ensure_ascii=False) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--mod", required=True, type=Path, help="a checkout of the mod")
    parser.add_argument("--cache", help="the game's compiled database; found when left out")
    parser.add_argument("--check", action="store_true", help="compare with the committed overlay")
    args = parser.parse_args()
    stock = fidelity.find_cache_database(args.cache)
    if stock is None:
        print("no compiled gameplay database found; pass --cache <path>", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory() as scratch:
        files, report, problems = build(args.mod, stock, Path(scratch) / "modded.sqlite")
    print("\n".join(report))
    for problem in problems:
        print(f"PROBLEM {problem}", file=sys.stderr)
    if problems:
        return 1
    stale = [
        name for name, part in files.items()
        if not (OUT / f"{name}.json").is_file()
        or (OUT / f"{name}.json").read_text(encoding="utf-8") != text(part)
    ]
    extra = sorted(
        path.stem for path in OUT.glob("*.json")
        if path.stem != "mod" and path.stem not in files
    )
    if args.check:
        if stale or extra:
            print(f"differs from the mod: {', '.join(stale + extra)}", file=sys.stderr)
        return 1 if stale or extra else 0
    OUT.mkdir(parents=True, exist_ok=True)
    for name in stale:
        (OUT / f"{name}.json").write_text(text(files[name]), encoding="utf-8")
    if extra:
        print(f"no longer needed: {', '.join(extra)}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
